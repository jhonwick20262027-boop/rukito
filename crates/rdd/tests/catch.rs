//! K-01 a K-09 y K-11 (§20, §10.14): captura estilo Sentry sobre la fachada.
//!
//! Los casos corren en proceso y sin red; K-07 solo se ejecuta si existe
//! `REDIS_URL` y lo demás se salta, igual que la suite de adaptadores (RF-181).
//! K-09 monta `/rdd-catch` en la `AxumPlatform` real con hyper. K-10, el binario
//! del demo, vive en `example/todo-app/tests/catch.rs` (§26.14).

#![cfg(feature = "catch")]

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use bytes::Bytes;
use http_body_util::{BodyExt, Full};
use hyper_util::rt::TokioIo;
use rdd::catch::{
    Breadcrumb, Catch, CatchConfig, CatchHttp, CatchHttpConfig, CatchSettings, CatchStore, Dsn,
    Event, EventFilter, EventId, Level, MemoryCatchStore, RequestInfo, SqlCatchStore, Webhook,
};
use rdd::db::{DbAdapter, MemoryBackend, Value};
use rdd::http::{
    BoxFuture, HeaderMap, Middleware, NextFn, Platform, Request as HttpRequest, RequestExt,
    ShutdownSignal, StatusCode, fn_middleware, header,
};
use rdd::{App, AxumPlatform, Error};
use tokio::net::{TcpListener, TcpStream};
use tokio::time::timeout;

const WAIT: Duration = Duration::from_secs(10);
const POLL: Duration = Duration::from_millis(10);
const POLLS: usize = 500;
const MENSAJE_PANICO: &str = "pánico de prueba de rdd-catch";

// --- utilidades ----------------------------------------------------------

fn memory() -> Arc<MemoryCatchStore> {
    Arc::new(MemoryCatchStore::default())
}

fn store_ref(store: &Arc<MemoryCatchStore>) -> Arc<dyn CatchStore> {
    Arc::clone(store) as Arc<dyn CatchStore>
}

fn hub(store: &Arc<MemoryCatchStore>) -> Arc<Catch> {
    Catch::with_store(CatchConfig::new().environment("pruebas"), store_ref(store))
}

async fn wait_events(store: &Arc<MemoryCatchStore>, expected: usize) -> Vec<Event> {
    for _ in 0..POLLS {
        let events = CatchStore::query(store_ref(store).as_ref(), EventFilter::default())
            .await
            .expect("consulta al store");
        if events.len() >= expected {
            return events;
        }
        tokio::time::sleep(POLL).await;
    }
    panic!("el store no recibió {expected} evento(s)");
}

async fn matching_message(store: &Arc<MemoryCatchStore>, needle: &str) -> Vec<Event> {
    CatchStore::query(store_ref(store).as_ref(), EventFilter::default())
        .await
        .expect("consulta al store")
        .into_iter()
        .filter(|event| event.message.contains(needle))
        .collect()
}

async fn wait_message(store: &Arc<MemoryCatchStore>, needle: &str) -> Vec<Event> {
    for _ in 0..POLLS {
        let found = matching_message(store, needle).await;
        if !found.is_empty() {
            return found;
        }
        tokio::time::sleep(POLL).await;
    }
    Vec::new()
}

/// Error propio para que la huella de K-03 tenga otro tipo, no solo otro texto.
#[derive(Debug)]
struct OtroError;

impl std::fmt::Display for OtroError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("otro fallo")
    }
}

impl std::error::Error for OtroError {}

// --- K-01: DSN y configuración ------------------------------------------

#[test]
fn k01_el_dsn_se_analiza_y_no_revela_la_clave() {
    let dsn = Dsn::parse("https://clave@errores.example.com/rdd/42").expect("DSN válido");
    assert_eq!(dsn.host(), "errores.example.com");
    assert_eq!(dsn.port(), None);
    assert_eq!(dsn.path_prefix(), "rdd");
    assert_eq!(dsn.project_id(), "42");
    assert_eq!(dsn.base(), "https://errores.example.com/rdd");
    assert_eq!(
        dsn.ingest_url(),
        "https://errores.example.com/rdd/api/42/store"
    );

    for raw in [
        "clave@host/1",
        "https://host/1",
        "https://clave@/1",
        "http://clave@errores.example.com/1",
        "rediss://clave@host/1",
    ] {
        let err = Dsn::parse(raw).expect_err("el DSN debe ser rechazado");
        let text = err.to_string();
        assert!(!text.contains("clave@host"), "{raw}: {text}");
        assert!(!text.contains(raw), "{raw}: {text}");
    }

    assert!(!format!("{dsn:?}").contains("clave"));
    assert!(!format!("{dsn}").contains("clave"));
}

#[tokio::test]
async fn k01_la_configuracion_del_constructor_gana_y_el_muestreo_se_acota() {
    let store = memory();
    let hub = Catch::with_store(
        CatchConfig::new()
            .environment("staging")
            .release("1.2.3")
            .tag("equipo", "core")
            .sample_rate(2.0),
        store_ref(&store),
    );
    hub.capture_message(Level::Info, "hola");

    let events = wait_events(&store, 1).await;
    assert_eq!(events[0].environment.as_deref(), Some("staging"));
    assert_eq!(events[0].release.as_deref(), Some("1.2.3"));
    assert_eq!(
        events[0].tags.get("equipo").map(String::as_str),
        Some("core")
    );

    // `sample_rate` se acota: 2.0 vale 1.0 (guarda) y -1.0 vale 0.0 (descarta).
    let clipped = memory();
    let full = Catch::with_store(CatchConfig::new().sample_rate(2.0), store_ref(&clipped));
    assert!(!full.capture_message(Level::Info, "todos").is_nil());
    wait_events(&clipped, 1).await;

    let silent = memory();
    let none = Catch::with_store(CatchConfig::new().sample_rate(-1.0), store_ref(&silent));
    assert!(!none.capture_message(Level::Info, "ninguno").is_nil());
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert!(
        CatchStore::query(store_ref(&silent).as_ref(), EventFilter::default())
            .await
            .unwrap()
            .is_empty()
    );
}

// --- K-02: scope, precedencia y aislamiento -----------------------------

#[tokio::test]
async fn k02_el_scope_combina_evento_scope_y_configuracion() {
    let store = memory();
    let hub = Catch::with_store(
        CatchConfig::new()
            .environment("pruebas")
            .tag("equipo", "config"),
        store_ref(&store),
    );

    hub.in_scope(async {
        hub.scope(|scope| {
            scope.set_user("u-1", Some("ana@example.com".to_owned()));
            scope.set_tag("equipo", "scope");
            scope.set_extra("intento", serde_json::json!(3));
            scope.set_request(RequestInfo::new("POST", "/tasks"));
            for index in 0..3 {
                scope.add_breadcrumb(Breadcrumb::new("test", format!("{index}")));
            }
        });
        hub.capture_message(Level::Warning, "aviso");
    })
    .await;

    let events = wait_events(&store, 1).await;
    let event = &events[0];
    assert_eq!(event.tags.get("equipo").map(String::as_str), Some("scope"));
    assert_eq!(event.extra.get("intento"), Some(&serde_json::json!(3)));
    assert_eq!(
        event.user.as_ref().map(|user| user.id.as_str()),
        Some("u-1")
    );
    assert_eq!(
        event
            .request
            .as_ref()
            .map(|request| (request.method.as_str(), request.path.as_str())),
        Some(("POST", "/tasks"))
    );
    // El anillo por defecto es 32; aquí no se recorta.
    assert_eq!(event.breadcrumbs.len(), 3);
    assert_eq!(event.breadcrumbs[2].message, "2");
}

#[tokio::test]
async fn k02_el_anillo_respeta_el_tope_y_dos_tareas_no_se_mezclan() {
    let store = memory();
    let hub = Catch::with_store(CatchConfig::new().max_breadcrumbs(2), store_ref(&store));

    let one = hub.in_scope(async {
        hub.scope(|scope| {
            scope.set_tag("tarea", "uno");
            for index in 0..4 {
                scope.add_breadcrumb(Breadcrumb::new("test", format!("uno-{index}")));
            }
        });
        hub.capture_message(Level::Info, "uno");
        tokio::task::yield_now().await;
    });
    let two = hub.in_scope(async {
        hub.scope(|scope| scope.set_tag("tarea", "dos"));
        hub.capture_message(Level::Info, "dos");
        tokio::task::yield_now().await;
    });
    tokio::join!(one, two);

    let events = wait_events(&store, 2).await;
    let uno = events
        .iter()
        .find(|event| event.message == "uno")
        .expect("evento uno");
    assert_eq!(uno.tags.get("tarea").map(String::as_str), Some("uno"));
    assert_eq!(uno.breadcrumbs.len(), 2);
    assert_eq!(uno.breadcrumbs[0].message, "uno-2");
    assert_eq!(uno.breadcrumbs[1].message, "uno-3");

    let dos = events
        .iter()
        .find(|event| event.message == "dos")
        .expect("evento dos");
    assert_eq!(dos.tags.get("tarea").map(String::as_str), Some("dos"));
    assert!(dos.breadcrumbs.is_empty());
}

// --- K-03: stack, huella y redacción ------------------------------------

#[tokio::test]
async fn k03_la_captura_trae_stack_huella_estable_y_cabeceras_redactadas() {
    let store = memory();
    let hub = hub(&store);

    hub.in_scope(async {
        hub.scope(|scope| {
            scope.set_request(
                RequestInfo::new("GET", "/x")
                    .with_header("authorization", "Bearer secreto")
                    .with_header("cookie", "sesion=secreta")
                    .with_header("accept", "application/json"),
            );
        });
        let first = std::io::Error::other("disco lleno");
        hub.capture(&first);
        let second = std::io::Error::other("disco lleno");
        hub.capture(&second);
    })
    .await;

    let events = wait_events(&store, 2).await;
    let exception = events[0].exception.as_ref().expect("excepción con stack");
    assert_eq!(exception.kind, "Error");
    assert!(exception.value.contains("disco lleno"));
    assert!(!exception.frames.is_empty(), "el stack debe traer tramas");
    assert!(
        exception.frames.iter().any(|frame| frame.in_app),
        "alguna trama debe ser de la app"
    );
    assert_eq!(
        events[0].fingerprint, events[1].fingerprint,
        "el mismo error debe agruparse igual"
    );

    let request = events[0].request.as_ref().expect("petición del scope");
    assert_eq!(request.headers.len(), 1);
    assert_eq!(
        request.headers.get("accept").map(String::as_str),
        Some("application/json")
    );
    assert!(!request.headers.contains_key("authorization"));

    let other = hub.capture(&OtroError);
    assert!(!other.is_nil());
    let events = wait_events(&store, 3).await;
    let io = events
        .iter()
        .find(|event| event.message.contains("disco lleno"))
        .expect("evento del error de E/S");
    let otro = events
        .iter()
        .find(|event| event.message.contains("otro fallo"))
        .expect("evento del otro error");
    assert_ne!(io.fingerprint, otro.fingerprint);
    assert_ne!(
        io.exception.as_ref().map(|e| e.kind.as_str()),
        otro.exception.as_ref().map(|e| e.kind.as_str())
    );
}

// --- K-04: sin hub, muestreo y transporte que falla ---------------------

#[tokio::test]
async fn k04_sin_hub_las_funciones_globales_son_un_no_op() {
    assert!(rdd::catch::hub().is_none());
    let error = std::io::Error::other("x");
    assert!(rdd::catch::catch(&error).is_nil());
    assert!(rdd::catch::capture_message(Level::Error, "x").is_nil());
    rdd::catch::install_panic_hook();
    let value = rdd::catch::scope(|scope| {
        scope.set_tag("k", "v");
        5
    });
    assert_eq!(value, 5);
}

#[tokio::test]
async fn k04_un_transporte_que_falla_no_se_propaga_al_llamador() {
    struct StoreCaido;

    impl CatchStore for StoreCaido {
        fn append(&self, _event: Event) -> BoxFuture<'_, rdd::Result<()>> {
            Box::pin(async { Err(Error::not_found("store caído")) })
        }

        fn query(&self, _filter: EventFilter) -> BoxFuture<'_, rdd::Result<Vec<Event>>> {
            Box::pin(async { Err(Error::not_found("store caído")) })
        }

        fn get(&self, _id: EventId) -> BoxFuture<'_, rdd::Result<Option<Event>>> {
            Box::pin(async { Err(Error::not_found("store caído")) })
        }

        fn prune(&self, _before_ms: i64) -> BoxFuture<'_, rdd::Result<u64>> {
            Box::pin(async { Err(Error::not_found("store caído")) })
        }

        fn settings(&self) -> BoxFuture<'_, rdd::Result<CatchSettings>> {
            Box::pin(async { Err(Error::not_found("store caído")) })
        }

        fn set_settings(&self, _settings: CatchSettings) -> BoxFuture<'_, rdd::Result<()>> {
            Box::pin(async { Err(Error::not_found("store caído")) })
        }
    }

    let hub = Catch::with_store(
        CatchConfig::new(),
        Arc::new(StoreCaido) as Arc<dyn CatchStore>,
    );
    let id = hub.capture(&std::io::Error::other("sin store"));
    assert!(
        !id.is_nil(),
        "la captura devuelve un id aunque el store falle"
    );
    // La entrega ocurre en otra tarea y su error solo se registra con `tracing`.
    tokio::time::sleep(Duration::from_millis(50)).await;
}

// --- K-05: gancho de pánicos --------------------------------------------

#[tokio::test]
async fn k05_el_gancho_de_panicos_captura_un_fatal_una_sola_vez() {
    let store = memory();
    let hub = Catch::with_store(CatchConfig::new(), store_ref(&store));

    let original = std::panic::take_hook();
    let chained = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&chained);
    std::panic::set_hook(Box::new(move |info| {
        let payload = info.payload();
        let ours = payload
            .downcast_ref::<&str>()
            .is_some_and(|text| *text == MENSAJE_PANICO)
            || payload
                .downcast_ref::<String>()
                .is_some_and(|text| text == MENSAJE_PANICO);
        if ours {
            counter.fetch_add(1, Ordering::SeqCst);
        }
    }));
    hub.install_panic_hook();
    hub.install_panic_hook();

    let panicked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        panic!("{MENSAJE_PANICO}");
    }));
    assert!(panicked.is_err());

    let mut ours = wait_message(&store, MENSAJE_PANICO).await;
    assert!(!ours.is_empty(), "el pánico no llegó al store");
    tokio::time::sleep(Duration::from_millis(50)).await;
    ours = matching_message(&store, MENSAJE_PANICO).await;
    assert_eq!(ours.len(), 1, "instalar dos veces no duplica el evento");
    let event = &ours[0];
    assert_eq!(event.level, Level::Fatal);
    assert!(!event.handled, "un pánico no lo capturó la app");
    let exception = event.exception.as_ref().expect("pánico con stack");
    assert_eq!(exception.kind, "panic");
    assert!(!exception.frames.is_empty());
    assert_eq!(
        chained.load(Ordering::SeqCst),
        1,
        "el gancho anterior se encadena"
    );

    // Devuelve el gancho del binario de pruebas para no afectar al resto.
    std::panic::set_hook(original);
}

// --- K-06: store en memoria ---------------------------------------------

#[tokio::test]
async fn k06_el_store_en_memoria_respeta_tope_filtros_y_paginacion() {
    let store = Arc::new(MemoryCatchStore::new(3));
    for (timestamp, level, environment, release, tag) in [
        (1_000, Level::Error, "prod", "1.0.0", "core"),
        (2_000, Level::Warning, "prod", "1.0.1", "web"),
        (3_000, Level::Error, "staging", "1.0.0", "core"),
        (4_000, Level::Info, "prod", "1.0.0", "core"),
    ] {
        let mut event = Event::new(level, format!("evento {timestamp}"));
        event.timestamp = timestamp;
        event.environment = Some(environment.to_owned());
        event.release = Some(release.to_owned());
        event.tags.insert("equipo".to_owned(), tag.to_owned());
        store.append(event).await.unwrap();
    }

    let all = CatchStore::query(store.as_ref(), EventFilter::default())
        .await
        .unwrap();
    assert_eq!(all.len(), 3, "el tope deja fuera el más antiguo");
    assert_eq!(all[0].timestamp, 4_000);
    assert_eq!(all[2].timestamp, 2_000);

    let errors = CatchStore::query(
        store.as_ref(),
        EventFilter {
            level: Some(Level::Error),
            ..EventFilter::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(errors.len(), 1);
    assert_eq!(errors[0].timestamp, 3_000);

    let ranged = CatchStore::query(
        store.as_ref(),
        EventFilter {
            from: Some(2_000),
            to: Some(3_500),
            environment: Some("prod".to_owned()),
            release: Some("1.0.1".to_owned()),
            tag: Some(("equipo".to_owned(), "web".to_owned())),
            ..EventFilter::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(ranged.len(), 1);
    assert_eq!(ranged[0].timestamp, 2_000);

    let searched = CatchStore::query(
        store.as_ref(),
        EventFilter {
            search: Some("EVENTO 4".to_owned()),
            limit: Some(1),
            ..EventFilter::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(searched.len(), 1);

    let id = all[0].id;
    assert!(CatchStore::get(store.as_ref(), id).await.unwrap().is_some());
    assert!(
        CatchStore::get(store.as_ref(), EventId::new())
            .await
            .unwrap()
            .is_none()
    );

    assert_eq!(CatchStore::prune(store.as_ref(), 3_500).await.unwrap(), 2);
    let left = CatchStore::query(store.as_ref(), EventFilter::default())
        .await
        .unwrap();
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].timestamp, 4_000);
}

#[tokio::test]
async fn k06_dos_tareas_concurrentes_no_corrompen_el_store() {
    let store = Arc::new(MemoryCatchStore::new(80));
    let mut tasks = Vec::new();
    for task in 0..4 {
        let store = Arc::clone(&store);
        tasks.push(tokio::spawn(async move {
            for index in 0..25 {
                let mut event = Event::new(Level::Info, format!("{task}-{index}"));
                event.timestamp = i64::from(task * 100 + index);
                store.append(event).await.unwrap();
            }
        }));
    }
    for task in tasks {
        task.await.unwrap();
    }
    let events = CatchStore::query(store.as_ref(), EventFilter::default())
        .await
        .unwrap();
    assert_eq!(events.len(), 80);
    assert!(
        events
            .windows(2)
            .all(|pair| pair[0].timestamp >= pair[1].timestamp)
    );
}

// --- K-07: Redis ---------------------------------------------------------

#[cfg(feature = "catch-redis")]
#[tokio::test]
async fn k07_el_store_redis_guarda_consulta_y_poda() {
    use rdd::catch::{RedisCatchStore, RedisClient};

    let Some(url) = std::env::var("REDIS_URL")
        .ok()
        .filter(|value| !value.is_empty())
    else {
        eprintln!("K-07 omitido: no hay REDIS_URL");
        return;
    };
    let client = RedisClient::connect(&url).expect("URL de Redis");
    client.ping().await.expect("Redis responde");

    let store = RedisCatchStore::new(client.clone()).expect("store Redis");
    let other = RedisCatchStore::new(client).expect("segundo store con el mismo cliente");
    let before = EventFilter::default();
    assert!(CatchStore::query(&store, before.clone()).await.is_ok());

    let mut event = Event::new(Level::Error, "redis-rdd-catch");
    event.timestamp = 1_000;
    event.environment = Some("pruebas".to_owned());
    let id = event.id;
    store.append(event).await.unwrap();

    let found = CatchStore::query(
        &store,
        EventFilter {
            environment: Some("pruebas".to_owned()),
            ..EventFilter::default()
        },
    )
    .await
    .unwrap();
    assert!(found.iter().any(|event| event.id == id));
    assert!(CatchStore::get(&store, id).await.unwrap().is_some());

    let settings = CatchSettings {
        webhooks: vec![Webhook::new("https://example.com/hook").with_secret("k")],
        retention_hours: 24,
    };
    store.set_settings(settings.clone()).await.unwrap();
    assert_eq!(other.settings().await.unwrap(), settings);

    store.prune(2_000).await.unwrap();
    assert!(CatchStore::get(&store, id).await.unwrap().is_none());
}

// --- K-08: webhooks ------------------------------------------------------

#[cfg(feature = "catch-webhook")]
#[tokio::test]
async fn k08_el_webhook_firma_el_evento_y_el_secreto_vacio_se_conserva() {
    use hmac::{Hmac, Mac};
    use sha2::Sha256;

    let listener = TcpListener::bind("127.0.0.1:0").await.expect("listener");
    let addr = listener.local_addr().expect("dirección");
    let captured = tokio::spawn(async move {
        use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
        let (mut stream, _) = listener.accept().await.expect("conexión");
        let mut buffer = Vec::new();
        let mut chunk = [0_u8; 4096];
        let header_end = loop {
            let read = stream.read(&mut chunk).await.expect("lectura");
            assert!(read > 0, "el webhook cerró antes de las cabeceras");
            buffer.extend_from_slice(&chunk[..read]);
            if let Some(index) = buffer.windows(4).position(|window| window == b"\r\n\r\n") {
                break index + 4;
            }
        };
        let headers = String::from_utf8_lossy(&buffer[..header_end]).to_ascii_lowercase();
        let length: usize = headers
            .lines()
            .find_map(|line| line.strip_prefix("content-length:"))
            .and_then(|value| value.trim().parse().ok())
            .expect("content-length");
        let mut body = buffer[header_end..].to_vec();
        while body.len() < length {
            let read = stream.read(&mut chunk).await.expect("lectura del cuerpo");
            body.extend_from_slice(&chunk[..read]);
        }
        stream
            .write_all(b"HTTP/1.1 200 OK\r\ncontent-length: 0\r\nconnection: close\r\n\r\n")
            .await
            .expect("respuesta");
        (buffer[..header_end].to_vec(), body)
    });

    let store = memory();
    let hub = Catch::with_store(CatchConfig::new().environment("pruebas"), store_ref(&store));
    let webhook = Webhook::new(format!("http://{addr}/hook"))
        .with_secret("secreto-de-firma")
        .min_level(Level::Error);
    store
        .set_settings(CatchSettings {
            webhooks: vec![webhook.clone()],
            retention_hours: 12,
        })
        .await
        .unwrap();

    let id = hub.capture(&std::io::Error::other("webhook"));

    let (headers, body) = timeout(WAIT, captured).await.expect("sin webhook").unwrap();
    let headers = String::from_utf8_lossy(&headers).to_ascii_lowercase();
    assert!(headers.starts_with("post /hook"));
    assert!(headers.contains("x-rdd-catch-event: "));
    let signature = headers
        .lines()
        .find_map(|line| line.strip_prefix("x-rdd-catch-signature: "))
        .map(str::trim)
        .expect("firma");
    let mut mac = Hmac::<Sha256>::new_from_slice(b"secreto-de-firma").expect("HMAC");
    mac.update(&body);
    let expected = format!("sha256={}", hex::encode(mac.finalize().into_bytes()));
    assert_eq!(signature, expected);
    let event: serde_json::Value = serde_json::from_slice(&body).expect("evento JSON");
    assert_eq!(event["id"], id.to_string());
    assert!(store.get(id).await.unwrap().is_some());

    // `PUT` con secreto vacío conserva el anterior y `GET` no lo devuelve.
    let dashboard = CatchHttp::new(store_ref(&store), CatchHttpConfig::new().public(true));
    let saved = dashboard
        .handle(json_request(
            rdd::http::Method::PUT,
            "/rdd-catch/api/settings",
            r#"{"webhooks":[{"url":"https://example.com/hook","secret":"nuevo"}]}"#,
        ))
        .await;
    assert_eq!(saved.status(), StatusCode::OK);
    let saved: serde_json::Value = serde_json::from_slice(saved.body()).unwrap();
    let webhook_id = saved["webhooks"][0]["id"].as_str().unwrap().to_owned();
    assert_eq!(saved["webhooks"][0]["has_secret"], true);
    assert!(!saved.to_string().contains("nuevo"));

    let keep = format!(
        r#"{{"webhooks":[{{"id":"{webhook_id}","url":"https://example.com/hook","secret":""}}]}}"#
    );
    let kept = dashboard
        .handle(json_request(
            rdd::http::Method::PUT,
            "/rdd-catch/api/settings",
            &keep,
        ))
        .await;
    assert_eq!(kept.status(), StatusCode::OK);
    let settings = store.settings().await.unwrap();
    assert!(settings.webhooks[0].has_secret());
    assert_ne!(settings.webhooks[0].secret.expose(), "");
}

#[cfg(feature = "catch-webhook")]
fn json_request(method: rdd::http::Method, path: &str, body: &str) -> HttpRequest {
    http::Request::builder()
        .method(method)
        .uri(path)
        .header(header::CONTENT_TYPE, "application/json")
        .body(Bytes::from(body.to_owned()))
        .expect("petición de prueba")
}

// --- K-09: montaje con rdd-axum -----------------------------------------

#[derive(Clone)]
struct Identity;

fn seed_identity() -> impl Middleware {
    fn_middleware(|mut req: HttpRequest, next: NextFn| async move {
        if req
            .headers()
            .get(header::AUTHORIZATION)
            .and_then(|value| value.to_str().ok())
            == Some("Bearer ana")
        {
            req.extensions_mut().insert(Identity);
        }
        next.run(req).await
    })
}

fn require_identity(req: &HttpRequest) -> rdd::Result<()> {
    req.ext::<Identity>().map(|_| ()).ok_or(Error::Unauthorized)
}

struct Running {
    addr: std::net::SocketAddr,
    shutdown: ShutdownSignal,
    task: tokio::task::JoinHandle<rdd::error::PlatformResult<()>>,
}

impl Running {
    async fn stop(self) {
        self.shutdown.trigger();
        match timeout(WAIT, self.task).await {
            Err(_) => panic!("la plataforma no cerró dentro de {WAIT:?}"),
            Ok(Err(err)) => panic!("la tarea entró en pánico: {err}"),
            Ok(Ok(Err(err))) => panic!("la plataforma terminó con error: {err}"),
            Ok(Ok(Ok(()))) => {}
        }
    }
}

async fn start(dashboard: CatchHttp) -> Running {
    let app = App::new()
        .without_health()
        .middleware(seed_identity())
        .body_limit(1024)
        .build()
        .expect("la app de prueba debe construirse")
        .http;
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("puerto efímero");
    let addr = listener.local_addr().expect("dirección");
    let shutdown = ShutdownSignal::new();
    let serving = Arc::new(AxumPlatform::new().catch(dashboard))
        .serve(app, listener, shutdown.clone())
        .unwrap_or_else(|err| panic!("el montaje de catch no arrancó: {err}"));
    let task = tokio::spawn(serving);
    Running {
        addr,
        shutdown,
        task,
    }
}

struct Reply {
    status: StatusCode,
    headers: HeaderMap,
    body: Bytes,
}

async fn send(addr: std::net::SocketAddr, req: http::Request<Full<Bytes>>) -> Reply {
    let stream = TcpStream::connect(addr)
        .await
        .unwrap_or_else(|err| panic!("sin conexión a {addr}: {err}"));
    let (mut sender, conn) = hyper::client::conn::http1::handshake(TokioIo::new(stream))
        .await
        .expect("handshake HTTP/1.1");
    tokio::spawn(async move {
        let _ = conn.await;
    });
    let resp = sender
        .send_request(req)
        .await
        .unwrap_or_else(|err| panic!("la petición no obtuvo respuesta: {err}"));
    let (parts, body) = resp.into_parts();
    let body = timeout(WAIT, body.collect())
        .await
        .expect("la respuesta no terminó")
        .expect("cuerpo ilegible")
        .to_bytes();
    Reply {
        status: parts.status,
        headers: parts.headers,
        body,
    }
}

fn request(method: &str, uri: &str, extra: &[(&str, &str)]) -> http::Request<Full<Bytes>> {
    request_body(method, uri, extra, Bytes::new())
}

fn request_body(
    method: &str,
    uri: &str,
    extra: &[(&str, &str)],
    body: Bytes,
) -> http::Request<Full<Bytes>> {
    let mut builder = http::Request::builder().method(method).uri(uri);
    for (name, value) in extra {
        builder = builder.header(*name, *value);
    }
    builder.body(Full::new(body)).expect("petición de prueba")
}

#[tokio::test]
async fn k09_el_montaje_protege_el_dashboard_y_su_api() {
    let store = memory();
    let dashboard = CatchHttp::new(
        store_ref(&store),
        CatchHttpConfig::new()
            .ingest_key("clave-publica", "proyecto")
            .authorize(require_identity),
    );
    let running = start(dashboard).await;
    let auth = [("authorization", "Bearer ana")];

    // Sin `authorize` cumplido: 401 en Problem Details.
    let reply = send(running.addr, request("GET", "/rdd-catch", &[])).await;
    assert_eq!(reply.status, StatusCode::UNAUTHORIZED);
    assert_eq!(
        reply.headers[header::CONTENT_TYPE],
        "application/problem+json"
    );

    // Con identidad: el HTML embebido, sin recursos externos ni `eval`.
    let reply = send(running.addr, request("GET", "/rdd-catch", &auth)).await;
    assert_eq!(reply.status, StatusCode::OK);
    assert_eq!(
        reply.headers[header::CONTENT_TYPE],
        "text/html; charset=utf-8"
    );
    let html = String::from_utf8_lossy(&reply.body);
    assert!(html.contains("\"/rdd-catch\""));
    assert!(!html.contains("src=\"http"));
    assert!(!html.contains("href=\"http"));
    assert!(!html.contains("eval("));

    // API con las formas de §10.14.
    let reply = send(
        running.addr,
        request("GET", "/rdd-catch/api/overview", &auth),
    )
    .await;
    assert_eq!(reply.status, StatusCode::OK);
    let overview: serde_json::Value = serde_json::from_slice(&reply.body).unwrap();
    assert_eq!(overview["totals"]["events"], 0);
    assert!(overview["series"].is_array());

    // Ruta desconocida, método incorrecto y cuerpo mayor al límite.
    let reply = send(running.addr, request("GET", "/rdd-catch/api/nada", &auth)).await;
    assert_eq!(reply.status, StatusCode::NOT_FOUND);
    assert_eq!(
        reply.headers[header::CONTENT_TYPE],
        "application/problem+json"
    );

    let reply = send(
        running.addr,
        request("DELETE", "/rdd-catch/api/settings", &auth),
    )
    .await;
    assert_eq!(reply.status, StatusCode::METHOD_NOT_ALLOWED);
    assert_eq!(reply.headers[header::ALLOW], "GET, PUT");

    let reply = send(
        running.addr,
        request_body(
            "POST",
            "/rdd-catch/api/proyecto/store",
            &[
                ("authorization", "Bearer ana"),
                ("x-rdd-catch-auth", "RddCatch key=clave-publica"),
                ("content-type", "application/json"),
            ],
            Bytes::from(vec![b'x'; 2048]),
        ),
    )
    .await;
    assert_eq!(reply.status, StatusCode::PAYLOAD_TOO_LARGE);

    // Ingesta: clave y proyecto correctos entran; cualquier otro valor no.
    let event = Event::new(Level::Error, "ingesta");
    let body = serde_json::to_vec(&event).unwrap();
    for (project, key, expected) in [
        ("proyecto", "RddCatch key=otra", StatusCode::UNAUTHORIZED),
        (
            "otro",
            "RddCatch key=clave-publica",
            StatusCode::UNAUTHORIZED,
        ),
        ("proyecto", "RddCatch key=clave-publica", StatusCode::OK),
    ] {
        let reply = send(
            running.addr,
            request_body(
                "POST",
                &format!("/rdd-catch/api/{project}/store"),
                &[
                    ("x-rdd-catch-auth", key),
                    ("content-type", "application/json"),
                ],
                Bytes::from(body.clone()),
            ),
        )
        .await;
        assert_eq!(reply.status, expected, "proyecto {project} con {key}");
    }
    assert!(store.get(event.id).await.unwrap().is_some());

    let reply = send(
        running.addr,
        request("GET", "/rdd-catch/api/overview", &auth),
    )
    .await;
    let overview: serde_json::Value = serde_json::from_slice(&reply.body).unwrap();
    assert_eq!(overview["totals"]["events"], 1);

    running.stop().await;
}

// --- K-11: store SQL sobre MemoryBackend --------------------------------

fn sql_store(adapter: Arc<dyn DbAdapter>, max: usize) -> SqlCatchStore {
    SqlCatchStore::new(adapter).max_events(max)
}

#[tokio::test]
async fn k11_sql_sobre_memory_backend_cumple_la_semantica_del_store() {
    let backend = Arc::new(MemoryBackend::new());
    let adapter = Arc::clone(&backend) as Arc<dyn DbAdapter>;
    let store = sql_store(adapter, 2);

    for (timestamp, level) in [
        (1_000, Level::Error),
        (2_000, Level::Warning),
        (3_000, Level::Error),
    ] {
        let mut event = Event::new(level, format!("sql {timestamp}"));
        event.timestamp = timestamp;
        event.environment = Some("pruebas".to_owned());
        store.append(event).await.unwrap();
    }

    let events = store.query(EventFilter::default()).await.unwrap();
    assert_eq!(events.len(), 2, "el tope deja fuera el más antiguo");
    assert_eq!(events[0].timestamp, 3_000);
    assert_eq!(events[1].timestamp, 2_000);

    let errors = store
        .query(EventFilter {
            level: Some(Level::Error),
            ..EventFilter::default()
        })
        .await
        .unwrap();
    assert_eq!(errors.len(), 1);
    assert_eq!(errors[0].timestamp, 3_000);

    let id = events[0].id;
    assert!(store.get(id).await.unwrap().is_some());
    assert!(store.get(EventId::new()).await.unwrap().is_none());

    assert_eq!(store.prune(2_500).await.unwrap(), 1);
    assert_eq!(store.query(EventFilter::default()).await.unwrap().len(), 1);

    assert_eq!(store.settings().await.unwrap(), CatchSettings::default());
    let settings = CatchSettings {
        webhooks: vec![Webhook::new("https://example.com/hook").with_secret("k")],
        retention_hours: 48,
    };
    store.set_settings(settings.clone()).await.unwrap();
    assert_eq!(store.settings().await.unwrap(), settings);

    // Una fila con `payload` ilegible se omite sin tumbar la consulta.
    let broken = Arc::new(MemoryBackend::new());
    let adapter = Arc::clone(&broken) as Arc<dyn DbAdapter>;
    broken
        .save(
            "rdd_catch_events",
            &[
                "id",
                "occurred_at",
                "level",
                "environment",
                "release",
                "fingerprint",
                "payload",
            ],
            &[
                Value::from("roto"),
                Value::I64(1),
                Value::from("error"),
                Value::Null,
                Value::Null,
                Value::from("abc"),
                Value::from("esto no es json"),
            ],
        )
        .await
        .unwrap();
    let store = sql_store(adapter, 10);
    store
        .append(Event::new(Level::Error, "bien"))
        .await
        .unwrap();
    let events = store.query(EventFilter::default()).await.unwrap();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].message, "bien");
}

// --- paginación y orden consistentes ------------------------------------

#[tokio::test]
async fn k06_el_orden_es_descendente_y_la_pagina_no_repite() {
    let store = memory();
    for timestamp in 0..5 {
        let mut event = Event::new(Level::Info, format!("e{timestamp}"));
        event.timestamp = timestamp;
        store.append(event).await.unwrap();
    }
    let first = CatchStore::query(
        store.as_ref(),
        EventFilter {
            limit: Some(2),
            ..EventFilter::default()
        },
    )
    .await
    .unwrap();
    let second = CatchStore::query(
        store.as_ref(),
        EventFilter {
            offset: Some(2),
            limit: Some(2),
            ..EventFilter::default()
        },
    )
    .await
    .unwrap();
    let timestamps: Vec<i64> = first
        .iter()
        .chain(second.iter())
        .map(|event| event.timestamp)
        .collect();
    assert_eq!(timestamps, vec![4, 3, 2, 1]);
}
