//! `AxumPlatform`: sirve el `HttpApp` del núcleo sobre Axum (§4.4, RP-003).
//!
//! Registra las rutas de forma **nativa** en el router de Axum —no pasa por
//! `HttpApp::dispatch`— para aprovechar su enrutado y el soporte de capas Tower
//! (RP-011). Todo lo semántico (middlewares, errores, 404/405/413, pánicos) lo
//! hace el núcleo; aquí solo se traduce entre los dos mundos.

use std::collections::HashMap;
use std::convert::Infallible;
use std::sync::Arc;

use axum::extract::{Path, Request};
use axum::response::Response;
use axum::routing::{Route, any};
use axum::{Router, routing::MethodRouter};
use rdd_core::error::{PlatformError, PlatformResult};
#[cfg(any(
    feature = "catch",
    feature = "graphql",
    feature = "openapi",
    feature = "mcp-http",
    feature = "static-files"
))]
use rdd_core::http::normalize_path;
use rdd_core::http::{
    BoxHandler, HttpApp, Method, Platform, PlatformFuture, RouteDef, ShutdownSignal,
    to_route_syntax,
};
use tokio::net::TcpListener;
use tower::util::BoxCloneSyncService;
use tower::{Layer, Service};

use crate::shim::{RouteEntry, serve_fallback, serve_route};

/// El servicio ya borrado que produce una capa Tower sobre una ruta de `rdd`.
///
/// `BoxCloneSyncService` es lo que Axum usa internamente (`axum::routing::Route`
/// es un alias suyo), así que borrar aquí no añade un segundo nivel de caja.
type ErasedService = BoxCloneSyncService<Request, Response, Infallible>;

/// Capa Tower con el tipo concreto borrado.
///
/// `AxumPlatform` guarda un `Vec` de capas, y un `Vec` exige un único tipo; por
/// eso se borra el servicio en `ErasedService`, que es exactamente lo que
/// `MethodRouter::layer` admite.
#[derive(Clone)]
struct ErasedLayer(Arc<dyn Fn(Route) -> ErasedService + Send + Sync>);

impl Layer<Route> for ErasedLayer {
    type Service = ErasedService;

    fn layer(&self, inner: Route) -> Self::Service {
        (self.0)(inner)
    }
}

/// Plataforma por defecto de `rdd` (RP-012).
#[derive(Clone)]
pub struct AxumPlatform {
    layers: Vec<ErasedLayer>,
    #[cfg(feature = "catch")]
    catch: Vec<Arc<rdd_catch::CatchHttp>>,
    #[cfg(feature = "graphql")]
    graphql: Vec<Arc<rdd_graphql::GraphqlHttp>>,
    #[cfg(feature = "mcp-http")]
    mcp: Vec<Arc<rdd_mcp::McpHttp>>,
    #[cfg(feature = "openapi")]
    openapi: Vec<Arc<rdd_openapi::OpenApiHttp>>,
    #[cfg(feature = "static-files")]
    static_files: Vec<Arc<rdd_static::StaticFiles>>,
}

impl Default for AxumPlatform {
    fn default() -> Self {
        Self::new()
    }
}

impl AxumPlatform {
    /// Plataforma sin capas Tower adicionales.
    pub fn new() -> Self {
        Self {
            layers: Vec::new(),
            #[cfg(feature = "catch")]
            catch: Vec::new(),
            #[cfg(feature = "graphql")]
            graphql: Vec::new(),
            #[cfg(feature = "mcp-http")]
            mcp: Vec::new(),
            #[cfg(feature = "openapi")]
            openapi: Vec::new(),
            #[cfg(feature = "static-files")]
            static_files: Vec::new(),
        }
    }

    /// Monta un `GraphqlHttp` en su ruta (RF-233, RP-030).
    ///
    /// La ruta se sirve con `any(...)` para que la cadena global (CORS, JWT,
    /// RateLimit) decida antes que el protocolo. Un choque con una ruta HTTP, un
    /// canal, `/mcp` u otro `/graphql`, o una configuración inválida, impide
    /// arrancar.
    #[cfg(feature = "graphql")]
    pub fn graphql(mut self, graphql: rdd_graphql::GraphqlHttp) -> Self {
        self.graphql.push(Arc::new(graphql));
        self
    }

    /// Monta un `McpHttp` en su ruta (RF-222, RP-029).
    ///
    /// La ruta se sirve con `any(...)` para que la cadena global (CORS, JWT,
    /// RateLimit) decida antes que el protocolo. Un choque con una ruta HTTP o
    /// un canal, o una ruta inválida o repetida, impide arrancar.
    #[cfg(feature = "mcp-http")]
    pub fn mcp(mut self, mcp: rdd_mcp::McpHttp) -> Self {
        self.mcp.push(Arc::new(mcp));
        self
    }

    /// Monta la documentación OpenAPI en `/api-docs`, sus alias y su JSON
    /// (RF-245, RP-032).
    ///
    /// Las rutas se sirven con `any(...)` para que la cadena global (CORS, JWT,
    /// RateLimit) decida antes que la documentación. Un choque con una ruta HTTP,
    /// un canal, `/mcp`, `/graphql` u otro montaje de documentación, un documento
    /// que no cubra las rutas montadas o una configuración inválida impiden
    /// arrancar.
    #[cfg(feature = "openapi")]
    pub fn openapi(mut self, openapi: rdd_openapi::OpenApiHttp) -> Self {
        self.openapi.push(Arc::new(openapi));
        self
    }

    /// Monta un directorio de archivos estáticos en su prefijo (RF-255, RP-033).
    ///
    /// La ruta se sirve con `any(...)` para que la cadena global (CORS, JWT,
    /// RateLimit) decida antes que el disco. Un choque exacto con una ruta HTTP,
    /// un canal, `/mcp`, `/graphql`, la documentación OpenAPI u otro montaje
    /// estático, o una configuración inválida, impiden arrancar.
    #[cfg(feature = "static-files")]
    pub fn static_files(mut self, files: rdd_static::StaticFiles) -> Self {
        self.static_files.push(Arc::new(files));
        self
    }

    /// Monta el dashboard de captura de errores en su subárbol (RF-288, RP-034).
    ///
    /// El subárbol se sirve con `any(...)` para que la cadena global (CORS, JWT,
    /// RateLimit) decida antes que el dashboard; las rutas literales del núcleo
    /// conservan la prioridad del enrutado. Un choque con una ruta HTTP, un
    /// canal u otro montaje, o una ruta inválida, impide arrancar.
    #[cfg(feature = "catch")]
    pub fn catch(mut self, catch: rdd_catch::CatchHttp) -> Self {
        self.catch.push(Arc::new(catch));
        self
    }

    /// Añade una capa Tower al servidor (RP-011).
    ///
    /// Las capacidades del servidor se configuran aquí, nunca en `App`. La capa
    /// queda **por fuera** de la cadena de `rdd` (RP-005): no se inserta entre
    /// sus middlewares ni altera el orden de §11.3.
    pub fn layer<L>(mut self, layer: L) -> Self
    where
        L: Layer<Route> + Clone + Send + Sync + 'static,
        L::Service: Service<Request, Response = Response, Error = Infallible>
            + Clone
            + Send
            + Sync
            + 'static,
        <L::Service as Service<Request>>::Future: Send + 'static,
    {
        self.layers.push(ErasedLayer(Arc::new(move |inner| {
            BoxCloneSyncService::new(layer.clone().layer(inner))
        })));
        self
    }

    /// Construye el router de Axum con las rutas del núcleo (RP-003, RP-008).
    fn router(&self, app: Arc<HttpApp>, shutdown: ShutdownSignal) -> PlatformResult<Router> {
        #[cfg(feature = "mcp-http")]
        validate_mcp(&self.mcp, &app)?;
        #[cfg(any(
            feature = "catch",
            feature = "graphql",
            feature = "openapi",
            feature = "static-files"
        ))]
        let mcp_paths: Vec<String> = {
            #[cfg(feature = "mcp-http")]
            {
                self.mcp
                    .iter()
                    .map(|mcp| normalize_path(mcp.path()))
                    .collect()
            }
            #[cfg(not(feature = "mcp-http"))]
            {
                Vec::new()
            }
        };
        #[cfg(feature = "graphql")]
        validate_graphql(&self.graphql, &mcp_paths, &app)?;
        #[cfg(any(feature = "catch", feature = "openapi", feature = "static-files"))]
        let graphql_paths: Vec<String> = {
            #[cfg(feature = "graphql")]
            {
                self.graphql
                    .iter()
                    .map(|graphql| normalize_path(graphql.path()))
                    .collect()
            }
            #[cfg(not(feature = "graphql"))]
            {
                Vec::new()
            }
        };
        #[cfg(feature = "openapi")]
        validate_openapi(&self.openapi, &mcp_paths, &graphql_paths, &app)?;
        #[cfg(all(feature = "openapi", any(feature = "catch", feature = "static-files")))]
        let openapi_paths: Vec<String> = self
            .openapi
            .iter()
            .flat_map(|openapi| {
                let settings = openapi.settings();
                std::iter::once(normalize_path(settings.mount_path()))
                    .chain(
                        settings
                            .alias_paths()
                            .iter()
                            .map(|alias| normalize_path(alias)),
                    )
                    .chain([normalize_path(&settings.json_path())])
            })
            .collect();
        #[cfg(all(
            any(feature = "catch", feature = "static-files"),
            not(feature = "openapi")
        ))]
        let openapi_paths: Vec<String> = Vec::new();
        #[cfg(feature = "static-files")]
        let catch_paths: Vec<String> = {
            #[cfg(feature = "catch")]
            {
                self.catch
                    .iter()
                    .map(|catch| normalize_path(catch.config().path_value()))
                    .collect()
            }
            #[cfg(not(feature = "catch"))]
            {
                Vec::new()
            }
        };
        #[cfg(feature = "static-files")]
        validate_static(
            &self.static_files,
            &app,
            &mcp_paths,
            &graphql_paths,
            &openapi_paths,
            &catch_paths,
        )?;
        #[cfg(feature = "catch")]
        {
            let static_mounts: Vec<String> = {
                #[cfg(feature = "static-files")]
                {
                    self.static_files
                        .iter()
                        .map(|files| normalize_path(files.settings().mount_path()))
                        .collect()
                }
                #[cfg(not(feature = "static-files"))]
                {
                    Vec::new()
                }
            };
            validate_catch(
                &self.catch,
                &app,
                &mcp_paths,
                &graphql_paths,
                &openapi_paths,
                &static_mounts,
            )?;
        }
        let limits = app.limits;
        #[cfg(not(feature = "ws"))]
        let _ = shutdown;
        let fallback = Arc::clone(&app.fallback);
        let fallback_service = Arc::clone(&fallback);
        let fallback_handler = move |req: Request| {
            let fallback = Arc::clone(&fallback_service);
            async move { serve_fallback(fallback, limits, req).await }
        };

        let mut router = Router::new().fallback(fallback_handler);
        for (declared, methods) in group_by_path(&app.routes) {
            let entry = Arc::new(RouteEntry::new(methods, Arc::clone(&fallback), limits));
            let handler_entry = Arc::clone(&entry);
            let handler = move |params: Path<HashMap<String, String>>, req: Request| {
                let entry = Arc::clone(&handler_entry);
                async move { serve_route(entry, params.0, req).await }
            };

            let pattern = to_route_syntax(&declared);
            // RP-008: Axum no fusiona `/tasks/` con `/tasks`; se registran las
            // dos grafías y el shim normaliza antes de entregar al núcleo.
            for spelling in spellings(&pattern) {
                router = router.route(&spelling, apply_layers(any(handler.clone()), &self.layers));
            }
        }

        #[cfg(feature = "mcp-http")]
        for mcp in &self.mcp {
            let path = normalize_path(mcp.path());
            let handler = {
                let app = Arc::clone(&app);
                let mcp = Arc::clone(mcp);
                move |req: Request| {
                    let app = Arc::clone(&app);
                    let mcp = Arc::clone(&mcp);
                    async move { crate::mcp_http::serve_mcp(app, mcp, req).await }
                }
            };
            for spelling in spellings(&path) {
                router = router.route(&spelling, apply_layers(any(handler.clone()), &self.layers));
            }
        }

        #[cfg(feature = "graphql")]
        for graphql in &self.graphql {
            let path = normalize_path(graphql.path());
            let handler = {
                let app = Arc::clone(&app);
                let graphql = Arc::clone(graphql);
                move |req: Request| {
                    let app = Arc::clone(&app);
                    let graphql = Arc::clone(&graphql);
                    async move { crate::graphql_http::serve_graphql(app, graphql, req).await }
                }
            };
            for spelling in spellings(&path) {
                router = router.route(&spelling, apply_layers(any(handler.clone()), &self.layers));
            }
        }

        #[cfg(feature = "openapi")]
        for openapi in &self.openapi {
            let settings = openapi.settings();
            let canonical = normalize_path(settings.mount_path());
            let alias_paths = settings
                .alias_paths()
                .iter()
                .map(|alias| normalize_path(alias));
            let json_path = normalize_path(&settings.json_path());
            let handler = {
                let app = Arc::clone(&app);
                let openapi = Arc::clone(openapi);
                move |req: Request| {
                    let app = Arc::clone(&app);
                    let openapi = Arc::clone(&openapi);
                    async move { crate::openapi_http::serve_openapi(app, openapi, req).await }
                }
            };
            for path in std::iter::once(canonical)
                .chain(alias_paths)
                .chain([json_path])
            {
                for spelling in spellings(&path) {
                    router =
                        router.route(&spelling, apply_layers(any(handler.clone()), &self.layers));
                }
            }
        }

        #[cfg(feature = "static-files")]
        for files in &self.static_files {
            let mount = normalize_path(files.settings().mount_path());
            let handler = {
                let app = Arc::clone(&app);
                let files = Arc::clone(files);
                move |req: Request| {
                    let app = Arc::clone(&app);
                    let files = Arc::clone(&files);
                    async move { crate::static_files::serve_static(app, files, req).await }
                }
            };
            // El comodín cubre el subárbol; las rutas literales del núcleo siguen
            // teniendo prioridad en Axum (RP-033).
            let patterns: Vec<String> = if mount == "/" {
                vec!["/".to_owned(), "/{*path}".to_owned()]
            } else {
                vec![
                    mount.clone(),
                    format!("{mount}/"),
                    format!("{mount}/{{*path}}"),
                ]
            };
            for pattern in patterns {
                router = router.route(&pattern, apply_layers(any(handler.clone()), &self.layers));
            }
        }

        #[cfg(feature = "catch")]
        for catch in &self.catch {
            let mount = normalize_path(catch.config().path_value());
            let handler = {
                let app = Arc::clone(&app);
                let catch = Arc::clone(catch);
                move |req: Request| {
                    let app = Arc::clone(&app);
                    let catch = Arc::clone(&catch);
                    async move { crate::catch_http::serve_catch(app, catch, req).await }
                }
            };
            // El subárbol cubre el dashboard y su API; las rutas literales del
            // núcleo siguen teniendo prioridad en Axum (RP-034).
            for pattern in [
                mount.clone(),
                format!("{mount}/"),
                format!("{mount}/{{*path}}"),
            ] {
                router = router.route(&pattern, apply_layers(any(handler.clone()), &self.layers));
            }
        }

        for upgrade in &app.upgrades {
            let pattern = to_route_syntax(&upgrade.path);
            #[cfg(feature = "ws")]
            let handler = {
                let app = Arc::clone(&app);
                let shutdown = shutdown.clone();
                move |params: Path<HashMap<String, String>>, req: Request| {
                    let app = Arc::clone(&app);
                    let shutdown = shutdown.clone();
                    async move { crate::ws::serve_upgrade(app, shutdown, params.0, req).await }
                }
            };
            #[cfg(not(feature = "ws"))]
            let handler = {
                let app = Arc::clone(&app);
                move |req: Request| {
                    let app = Arc::clone(&app);
                    async move {
                        let resp = app.upgrade_not_implemented(req.uri().path());
                        core_response(resp)
                    }
                }
            };

            for spelling in spellings(&pattern) {
                router = router.route(&spelling, apply_layers(any(handler.clone()), &self.layers));
            }
        }
        Ok(router)
    }
}

impl Platform for AxumPlatform {
    fn name(&self) -> &'static str {
        "axum"
    }

    fn supports_upgrades(&self) -> bool {
        cfg!(feature = "ws")
    }

    fn serve(
        self: Arc<Self>,
        app: HttpApp,
        listener: TcpListener,
        shutdown: ShutdownSignal,
    ) -> PlatformResult<PlatformFuture<Result<(), PlatformError>>> {
        let grace = app.limits.shutdown_grace;
        let app = Arc::new(app);
        let router = self.router(Arc::clone(&app), shutdown.clone())?;

        // RF-229: al apagar, `/mcp` cancela lo que esté en vuelo y cierra los
        // flujos SSE para que el drenaje de Axum pueda terminar.
        #[cfg(feature = "mcp-http")]
        for mcp in &self.mcp {
            let mcp = Arc::clone(mcp);
            let shutdown = shutdown.clone();
            tokio::spawn(async move {
                shutdown.wait().await;
                mcp.shutdown().await;
            });
        }

        // RF-238: al apagar, `/graphql` cancela las suscripciones en vuelo para
        // que el drenaje de Axum pueda terminar.
        #[cfg(feature = "graphql")]
        for graphql in &self.graphql {
            let graphql = Arc::clone(graphql);
            let shutdown = shutdown.clone();
            tokio::spawn(async move {
                shutdown.wait().await;
                graphql.shutdown().await;
            });
        }

        // RP-009: al activarse la señal se dejan de aceptar conexiones nuevas y
        // se drenan las en curso. El plazo `shutdown_grace` se impone por fuera:
        // si vence, se aborta la tarea del servidor.
        let shutdown_for_server = shutdown.clone();
        let server = async move {
            axum::serve(listener, router)
                .with_graceful_shutdown(async move { shutdown_for_server.wait().await })
                .await
        };
        let running = tokio::spawn(server);
        let deadline = async move {
            shutdown.wait().await;
            tokio::time::sleep(grace).await;
        };

        Ok(Box::pin(async move {
            tokio::select! {
                joined = running => match joined {
                    Ok(Ok(())) => Ok(()),
                    Ok(Err(err)) => Err(PlatformError::Server {
                        platform: "axum",
                        message: err.to_string(),
                    }),
                    Err(err) => Err(PlatformError::Server {
                        platform: "axum",
                        message: err.to_string(),
                    }),
                },
                _ = deadline => {
                    tracing::warn!(
                        grace_ms = grace.as_millis(),
                        "el drenaje de axum superó el plazo de apagado: se cierra el servidor"
                    );
                    Ok(())
                }
            }
        }))
    }
}

/// Aplica las capas Tower por fuera de la cadena de `rdd` (RP-005).
fn apply_layers(mut router: MethodRouter, layers: &[ErasedLayer]) -> MethodRouter {
    for layer in layers {
        router = router.layer(layer.clone());
    }
    router
}

/// Respuesta del núcleo al tipo de Axum, sin transportar canales (RP-027).
#[cfg(not(feature = "ws"))]
fn core_response(resp: rdd_core::http::Response) -> Response {
    let (parts, body) = resp.into_parts();
    Response::from_parts(parts, axum::body::Body::from(body))
}

/// Rutas del núcleo agrupadas por ruta declarada, conservando el orden de montaje.
fn group_by_path(routes: &[RouteDef]) -> Vec<(String, HashMap<Method, BoxHandler>)> {
    let mut grouped: Vec<(String, HashMap<Method, BoxHandler>)> = Vec::new();
    for def in routes {
        if let Some((_, methods)) = grouped.iter_mut().find(|(path, _)| path == &def.path) {
            methods.insert(def.method.clone(), Arc::clone(&def.handler));
            continue;
        }
        let mut methods = HashMap::new();
        methods.insert(def.method.clone(), Arc::clone(&def.handler));
        grouped.push((def.path.clone(), methods));
    }
    grouped
}

/// Las dos grafías de una ruta, para cubrir la barra final (RP-008).
fn spellings(pattern: &str) -> Vec<String> {
    if pattern == "/" || pattern.ends_with('/') {
        return vec![pattern.to_owned()];
    }
    vec![pattern.to_owned(), format!("{pattern}/")]
}

/// Comprueba el montaje GraphQL antes de arrancar (RF-233, RF-242).
#[cfg(feature = "graphql")]
fn validate_graphql(
    graphqls: &[Arc<rdd_graphql::GraphqlHttp>],
    mcp_paths: &[String],
    app: &HttpApp,
) -> PlatformResult<()> {
    let mut seen: Vec<String> = Vec::new();
    for graphql in graphqls {
        let settings = graphql.settings();
        settings.validate().map_err(|err| {
            PlatformError::other(anyhow::anyhow!("configuración GraphQL inválida: {err}"))
        })?;

        let raw = settings.mount_path();
        let path = normalize_path(raw);
        let literal = raw.starts_with('/')
            && raw != "/"
            && raw == path
            && !raw.contains([':', '*', '{', '}', '?', ' ', '\t', '\n']);
        if !literal {
            return Err(PlatformError::other(anyhow::anyhow!(
                "ruta GraphQL inválida `{raw}`: se espera una ruta literal como `/graphql`"
            )));
        }
        if seen.contains(&path) {
            return Err(PlatformError::other(anyhow::anyhow!(
                "ruta GraphQL duplicada `{path}`: ya hay un montaje en esa ruta"
            )));
        }
        if app
            .routes
            .iter()
            .any(|def| normalize_path(&def.path) == path)
        {
            return Err(PlatformError::other(anyhow::anyhow!(
                "la ruta GraphQL `{path}` colisiona con una ruta HTTP"
            )));
        }
        if app
            .upgrades
            .iter()
            .any(|upgrade| normalize_path(&upgrade.path) == path)
        {
            return Err(PlatformError::other(anyhow::anyhow!(
                "la ruta GraphQL `{path}` colisiona con un canal de actualización"
            )));
        }
        if mcp_paths.contains(&path) {
            return Err(PlatformError::other(anyhow::anyhow!(
                "la ruta GraphQL `{path}` colisiona con el montaje `/mcp`"
            )));
        }
        seen.push(path);
    }
    Ok(())
}

/// Comprueba la documentación OpenAPI antes de arrancar (RF-245, RF-248).
#[cfg(feature = "openapi")]
fn validate_openapi(
    openapis: &[Arc<rdd_openapi::OpenApiHttp>],
    mcp_paths: &[String],
    graphql_paths: &[String],
    app: &HttpApp,
) -> PlatformResult<()> {
    let mut seen: Vec<String> = Vec::new();
    for openapi in openapis {
        let settings = openapi.settings();
        settings.validate().map_err(|err| {
            PlatformError::other(anyhow::anyhow!("configuración OpenAPI inválida: {err}"))
        })?;

        let doc = openapi.document();
        doc.validate().map_err(|err| {
            PlatformError::other(anyhow::anyhow!("documento OpenAPI inválido: {err}"))
        })?;
        doc.check_routes(
            app.routes.iter().map(|def| {
                (
                    def.method.as_str().to_uppercase(),
                    normalize_path(&def.path),
                )
            }),
            settings.strict_routes_enabled(),
        )
        .map_err(|err| {
            PlatformError::other(anyhow::anyhow!(
                "el documento OpenAPI no coincide con las rutas montadas: {err}"
            ))
        })?;

        let canonical = normalize_path(settings.mount_path());
        let alias_paths = settings
            .alias_paths()
            .iter()
            .map(|alias| normalize_path(alias));
        let json_path = normalize_path(&settings.json_path());
        for path in std::iter::once(canonical)
            .chain(alias_paths)
            .chain([json_path])
        {
            if app
                .routes
                .iter()
                .any(|def| normalize_path(&def.path) == path)
            {
                return Err(PlatformError::other(anyhow::anyhow!(
                    "la ruta OpenAPI `{path}` colisiona con una ruta HTTP"
                )));
            }
            if app
                .upgrades
                .iter()
                .any(|upgrade| normalize_path(&upgrade.path) == path)
            {
                return Err(PlatformError::other(anyhow::anyhow!(
                    "la ruta OpenAPI `{path}` colisiona con un canal de actualización"
                )));
            }
            if mcp_paths.contains(&path) {
                return Err(PlatformError::other(anyhow::anyhow!(
                    "la ruta OpenAPI `{path}` colisiona con el montaje `/mcp`"
                )));
            }
            if graphql_paths.contains(&path) {
                return Err(PlatformError::other(anyhow::anyhow!(
                    "la ruta OpenAPI `{path}` colisiona con el montaje `/graphql`"
                )));
            }
            if seen.contains(&path) {
                return Err(PlatformError::other(anyhow::anyhow!(
                    "ruta OpenAPI duplicada `{path}`: ya hay un montaje en esa ruta"
                )));
            }
            seen.push(path);
        }
    }
    Ok(())
}

/// Comprueba el montaje del dashboard de captura antes de arrancar (RF-288).
#[cfg(feature = "catch")]
fn validate_catch(
    catches: &[Arc<rdd_catch::CatchHttp>],
    app: &HttpApp,
    mcp_paths: &[String],
    graphql_paths: &[String],
    openapi_paths: &[String],
    static_mounts: &[String],
) -> PlatformResult<()> {
    let mut seen: Vec<String> = Vec::new();
    for catch in catches {
        let raw = catch.config().path_value();
        let path = normalize_path(raw);
        let literal = raw.starts_with('/')
            && raw != "/"
            && raw == path
            && !raw.contains([':', '*', '{', '}', '?', ' ', '\t', '\n']);
        if !literal {
            return Err(PlatformError::other(anyhow::anyhow!(
                "ruta de captura inválida `{raw}`: se espera una ruta literal como `/rdd-catch`"
            )));
        }
        if seen.contains(&path) {
            return Err(PlatformError::other(anyhow::anyhow!(
                "ruta de captura duplicada `{path}`: ya hay un montaje en esa ruta"
            )));
        }
        if app
            .routes
            .iter()
            .any(|def| normalize_path(&def.path) == path)
        {
            return Err(PlatformError::other(anyhow::anyhow!(
                "la ruta de captura `{path}` colisiona con una ruta HTTP"
            )));
        }
        if app
            .upgrades
            .iter()
            .any(|upgrade| normalize_path(&upgrade.path) == path)
        {
            return Err(PlatformError::other(anyhow::anyhow!(
                "la ruta de captura `{path}` colisiona con un canal de actualización"
            )));
        }
        if mcp_paths.contains(&path) {
            return Err(PlatformError::other(anyhow::anyhow!(
                "la ruta de captura `{path}` colisiona con el montaje `/mcp`"
            )));
        }
        if graphql_paths.contains(&path) {
            return Err(PlatformError::other(anyhow::anyhow!(
                "la ruta de captura `{path}` colisiona con el montaje `/graphql`"
            )));
        }
        if openapi_paths.contains(&path) {
            return Err(PlatformError::other(anyhow::anyhow!(
                "la ruta de captura `{path}` colisiona con el montaje `/api-docs`"
            )));
        }
        if static_mounts.iter().any(|mount| overlaps(mount, &path)) {
            return Err(PlatformError::other(anyhow::anyhow!(
                "la ruta de captura `{path}` se solapa con un montaje estático"
            )));
        }
        seen.push(path);
    }
    Ok(())
}

/// Comprueba los montajes estáticos antes de arrancar (RF-255, RP-033).
#[cfg(feature = "static-files")]
fn validate_static(
    sites: &[Arc<rdd_static::StaticFiles>],
    app: &HttpApp,
    mcp_paths: &[String],
    graphql_paths: &[String],
    openapi_paths: &[String],
    catch_paths: &[String],
) -> PlatformResult<()> {
    let mut seen: Vec<String> = Vec::new();
    for site in sites {
        site.settings().validate().map_err(|err| {
            PlatformError::other(anyhow::anyhow!(
                "configuración de archivos estáticos inválida: {err}"
            ))
        })?;

        let mount = normalize_path(site.settings().mount_path());
        if seen.iter().any(|other| overlaps(other, &mount)) {
            return Err(PlatformError::other(anyhow::anyhow!(
                "el montaje estático `{mount}` se solapa con otro montaje"
            )));
        }
        let conflict = app
            .routes
            .iter()
            .any(|def| normalize_path(&def.path) == mount)
            || app
                .upgrades
                .iter()
                .any(|upgrade| normalize_path(&upgrade.path) == mount)
            || mcp_paths.contains(&mount)
            || graphql_paths.contains(&mount)
            || openapi_paths.contains(&mount)
            || catch_paths.iter().any(|other| overlaps(other, &mount));
        if conflict {
            return Err(PlatformError::other(anyhow::anyhow!(
                "el montaje estático `{mount}` colisiona con otra ruta montada"
            )));
        }
        seen.push(mount);
    }
    Ok(())
}

/// `true` si los dos prefijos se pisan: uno es el otro o cuelga de él.
#[cfg(any(feature = "catch", feature = "static-files"))]
fn overlaps(a: &str, b: &str) -> bool {
    a == b
        || a == "/"
        || b == "/"
        || b.strip_prefix(a).is_some_and(|rest| rest.starts_with('/'))
        || a.strip_prefix(b).is_some_and(|rest| rest.starts_with('/'))
}

/// Comprueba rutas de montaje antes de arrancar (RF-222).
#[cfg(feature = "mcp-http")]
fn validate_mcp(mcps: &[Arc<rdd_mcp::McpHttp>], app: &HttpApp) -> PlatformResult<()> {
    let mut seen: Vec<String> = Vec::new();
    for mcp in mcps {
        let raw = mcp.path();
        let path = normalize_path(raw);
        let literal = raw.starts_with('/')
            && raw != "/"
            && raw == path
            && !raw.contains([':', '*', '{', '}', '?', ' ', '\t', '\n']);
        if !literal {
            return Err(PlatformError::other(anyhow::anyhow!(
                "ruta MCP inválida `{raw}`: se espera una ruta literal como `/mcp`"
            )));
        }
        if seen.contains(&path) {
            return Err(PlatformError::other(anyhow::anyhow!(
                "ruta MCP duplicada `{path}`: ya hay un montaje en esa ruta"
            )));
        }
        if app
            .routes
            .iter()
            .any(|def| normalize_path(&def.path) == path)
        {
            return Err(PlatformError::other(anyhow::anyhow!(
                "la ruta MCP `{path}` colisiona con una ruta HTTP"
            )));
        }
        if app
            .upgrades
            .iter()
            .any(|upgrade| normalize_path(&upgrade.path) == path)
        {
            return Err(PlatformError::other(anyhow::anyhow!(
                "la ruta MCP `{path}` colisiona con un canal de actualización"
            )));
        }
        seen.push(path);
    }
    Ok(())
}
