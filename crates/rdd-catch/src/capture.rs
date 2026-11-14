//! Hub de captura: construye el evento, lo entrega sin bloquear y ofrece las
//! funciones globales de `rdd::catch` (§10.14, RF-282, RF-284).

use std::error::Error;
use std::future::Future;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};

use rdd_core::Error as CoreError;

use crate::config::CatchConfig;
use crate::event::{Event, EventId, Exception, Level, now_ms};
#[cfg(any(feature = "http", test))]
use crate::memory::MemoryCatchStore;
use crate::scope as task_scope;
use crate::stack;
use crate::store::CatchStore;
use crate::transport::{CatchTransport, LocalTransport};

/// Hub de captura y transporte.
pub struct Catch {
    config: CatchConfig,
    store: Arc<dyn CatchStore>,
    transport: Arc<dyn CatchTransport>,
    panic_hook: AtomicBool,
}

impl Catch {
    /// Hub que escribe en un store local y despacha sus webhooks.
    pub fn with_store(config: CatchConfig, store: Arc<dyn CatchStore>) -> Arc<Self> {
        let transport = Arc::new(LocalTransport::new(Arc::clone(&store)));
        Self::with_transport(config, store, transport)
    }

    /// Hub con un transporte propio; lo usa `init` para un DSN.
    pub(crate) fn with_transport(
        config: CatchConfig,
        store: Arc<dyn CatchStore>,
        transport: Arc<dyn CatchTransport>,
    ) -> Arc<Self> {
        Arc::new(Self {
            config,
            store,
            transport,
            panic_hook: AtomicBool::new(false),
        })
    }

    /// Hub que envía por DSN; el store local solo sirve al dashboard.
    #[cfg(feature = "http")]
    pub fn with_dsn(config: CatchConfig) -> rdd_core::Result<Arc<Self>> {
        let dsn = config.dsn_value().ok_or_else(|| {
            CoreError::internal(anyhow::anyhow!(
                "`Catch::with_dsn` necesita un DSN en la configuración"
            ))
        })?;
        let transport = Arc::new(crate::transport::HttpTransport::new(dsn.clone())?);
        let store: Arc<dyn CatchStore> = Arc::new(MemoryCatchStore::default());
        Ok(Self::with_transport(config, store, transport))
    }

    /// Configuración efectiva.
    pub fn config(&self) -> &CatchConfig {
        &self.config
    }

    /// Store del dashboard.
    pub fn store(&self) -> &Arc<dyn CatchStore> {
        &self.store
    }

    /// Ejecuta el cierre sobre el scope de la tarea.
    pub fn scope<R>(&self, f: impl FnOnce(&mut task_scope::Scope) -> R) -> R {
        task_scope::with_current(self.config.max_breadcrumbs_value(), f)
    }

    /// Aísla el scope alrededor del futuro.
    pub fn in_scope<F>(&self, f: F) -> impl Future<Output = F::Output> + Send
    where
        F: Future + Send,
    {
        task_scope::run(self.config.max_breadcrumbs_value(), f)
    }

    /// Captura un error, con stack y su tipo concreto en la huella (RF-283).
    pub fn capture<E: Error + 'static>(&self, error: &E) -> EventId {
        let kind = stack::short_type_name(std::any::type_name::<E>());
        self.capture_error(error, &kind)
    }

    /// Captura un `anyhow::Error`; su tipo concreto ya viene borrado.
    pub fn capture_err(&self, error: &anyhow::Error) -> EventId {
        self.capture_error(error.as_ref(), "Error")
    }

    /// Captura un mensaje sin stack.
    pub fn capture_message(&self, level: Level, message: &str) -> EventId {
        let event = self.enrich(Event::new(level, message));
        self.finish(event)
    }

    /// Entrega un evento ya construido; completa entorno, release y huella.
    pub fn capture_event(&self, event: Event) -> EventId {
        let event = self.enrich(event);
        self.finish(event)
    }

    /// Encadena el gancho anterior y captura un `Fatal` por pánico.
    pub fn install_panic_hook(self: &Arc<Self>) {
        if !self.config.captures_panics() {
            return;
        }
        if self.panic_hook.swap(true, Ordering::SeqCst) {
            return;
        }
        let hub = Arc::clone(self);
        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            let hook = Arc::clone(&hub);
            let payload = info.payload();
            let message = payload
                .downcast_ref::<&str>()
                .map(|text| (*text).to_owned())
                .or_else(|| payload.downcast_ref::<String>().cloned())
                .unwrap_or_else(|| "pánico sin mensaje".to_owned());
            let location = info
                .location()
                .map(|location| format!("{}:{}", location.file(), location.line()));
            let value = match &location {
                Some(location) => format!("{message} ({location})"),
                None => message,
            };
            let frames = stack::frames_from_backtrace(
                &std::backtrace::Backtrace::force_capture().to_string(),
            );
            let exception = Exception {
                kind: "panic".to_owned(),
                value: value.clone(),
                frames,
            };
            let mut event = Event::new(Level::Fatal, value).with_exception(exception);
            event.handled = false;
            let event = hook.enrich(event);
            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                hook.deliver(event);
            }));
            previous(info);
        }));
    }

    fn capture_error(&self, error: &(dyn Error + 'static), kind: &str) -> EventId {
        let exception = stack::exception(error, kind);
        let event = Event::new(Level::Error, exception.value.clone()).with_exception(exception);
        let event = self.enrich(event);
        self.finish(event)
    }

    /// Combina la configuración, el scope y el evento: evento > scope > config.
    fn enrich(&self, mut event: Event) -> Event {
        let scoped = task_scope::snapshot().unwrap_or_default();
        let mut tags = self.config.tags().clone();
        tags.extend(scoped.tags);
        tags.extend(event.tags);
        event.tags = tags;

        let mut extra = scoped.extra;
        extra.extend(event.extra);
        event.extra = extra;

        if event.user.is_none() {
            event.user = scoped.user;
        }
        if event.request.is_none() {
            event.request = scoped.request;
        }
        if event.breadcrumbs.is_empty() {
            event.breadcrumbs = scoped.breadcrumbs;
        }
        event
            .breadcrumbs
            .truncate(self.config.max_breadcrumbs_value());

        if event.environment.is_none() {
            event.environment = self.config.environment_value();
        }
        if event.release.is_none() {
            event.release = self.config.release_value();
        }
        if event.server_name.is_none() {
            event.server_name = self.config.server_name_value();
        }
        if event.timestamp == 0 {
            event.timestamp = now_ms();
        }
        if event.fingerprint.is_empty() {
            event.fingerprint = match &event.exception {
                Some(exception) => stack::fingerprint_exception(exception),
                None => stack::fingerprint_message(&event.message),
            };
        }
        event
    }

    fn finish(&self, event: Event) -> EventId {
        let id = event.id;
        if sampled(self.config.sample_rate_value(), id) {
            self.deliver(event);
        }
        id
    }

    /// Entrega en una tarea propia; sin runtime usa un hilo con su runtime.
    fn deliver(&self, event: Event) {
        let transport = Arc::clone(&self.transport);
        if let Ok(handle) = tokio::runtime::Handle::try_current() {
            handle.spawn(async move {
                if let Err(err) = transport.send(event).await {
                    tracing::warn!("rdd-catch no pudo entregar el evento: {err}");
                }
            });
            return;
        }
        let spawned = std::thread::Builder::new()
            .name("rdd-catch".to_owned())
            .spawn(move || {
                let runtime = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build();
                match runtime {
                    Ok(runtime) => {
                        if let Err(err) = runtime.block_on(transport.send(event)) {
                            tracing::warn!("rdd-catch no pudo entregar el evento: {err}");
                        }
                    }
                    Err(err) => {
                        tracing::warn!("rdd-catch no pudo crear un runtime: {err}");
                    }
                }
            });
        if let Err(err) = spawned {
            tracing::warn!("rdd-catch no pudo lanzar el hilo de entrega: {err}");
        }
    }
}

/// RF-282: muestreo determinista por identificador de evento.
fn sampled(rate: f64, id: EventId) -> bool {
    if rate >= 1.0 {
        return true;
    }
    if rate <= 0.0 {
        return false;
    }
    let bucket = (id.as_uuid().as_u128() % 10_000) as f64 / 10_000.0;
    bucket < rate
}

static HUB: OnceLock<Arc<Catch>> = OnceLock::new();

/// Inicializa el hub global. Un DSN requiere la feature `http`.
pub fn init(config: CatchConfig, store: Arc<dyn CatchStore>) -> rdd_core::Result<()> {
    let hub = match config.dsn_value() {
        #[cfg(feature = "http")]
        Some(dsn) => {
            let transport = Arc::new(crate::transport::HttpTransport::new(dsn.clone())?);
            Catch::with_transport(config, store, transport)
        }
        #[cfg(not(feature = "http"))]
        Some(_) => {
            return Err(CoreError::internal(anyhow::anyhow!(
                "`RDD_CATCH_DSN` necesita la feature `http` de rdd-catch"
            )));
        }
        None => Catch::with_store(config, store),
    };
    HUB.set(hub).map_err(|_| {
        CoreError::internal(anyhow::anyhow!(
            "rdd-catch ya fue inicializado; `init` se llama una sola vez por proceso"
        ))
    })
}

/// Hub global, si `init` ya corrió.
pub fn hub() -> Option<&'static Arc<Catch>> {
    HUB.get()
}

/// Captura global; sin `init` es un no-op que devuelve `EventId::nil()`.
pub fn catch<E: Error + 'static>(error: &E) -> EventId {
    hub().map(|hub| hub.capture(error)).unwrap_or_default()
}

/// Captura global de un `anyhow::Error`.
pub fn catch_err(error: &anyhow::Error) -> EventId {
    hub().map(|hub| hub.capture_err(error)).unwrap_or_default()
}

/// Mensaje global.
pub fn capture_message(level: Level, message: &str) -> EventId {
    hub()
        .map(|hub| hub.capture_message(level, message))
        .unwrap_or_default()
}

/// Scope global del hub; sin `init`, uno temporal.
pub fn scope<R>(f: impl FnOnce(&mut task_scope::Scope) -> R) -> R {
    let max = hub()
        .map(|hub| hub.config.max_breadcrumbs_value())
        .unwrap_or(32);
    task_scope::with_current(max, f)
}

/// Aísla el scope alrededor del futuro.
pub fn in_scope<F>(f: F) -> impl Future<Output = F::Output> + Send
where
    F: Future + Send,
{
    let max = hub()
        .map(|hub| hub.config.max_breadcrumbs_value())
        .unwrap_or(32);
    task_scope::run(max, f)
}

/// Instala el gancho del hub global; sin `init` no hace nada.
pub fn install_panic_hook() {
    if let Some(hub) = hub() {
        hub.install_panic_hook();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::event::Breadcrumb;
    use crate::store::CatchStore;

    #[tokio::test]
    async fn captura_y_entrega_en_el_store() {
        let store = Arc::new(MemoryCatchStore::default());
        let hub = Catch::with_store(
            CatchConfig::new(),
            Arc::clone(&store) as Arc<dyn CatchStore>,
        );
        let error = std::io::Error::other("disco lleno");
        let id = hub.capture(&error);
        assert!(!id.is_nil());

        let mut events = Vec::new();
        for _ in 0..50 {
            events = store
                .query(crate::event::EventFilter::default())
                .await
                .unwrap();
            if !events.is_empty() {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].id, id);
        assert_eq!(events[0].level, Level::Error);
        assert!(events[0].message.contains("disco lleno"));
        assert!(events[0].handled);
    }

    #[tokio::test]
    async fn el_scope_suministra_usuario_tags_y_breadcrumbs() {
        let store = Arc::new(MemoryCatchStore::default());
        let hub = Catch::with_store(
            CatchConfig::new().tag("global", "uno"),
            Arc::clone(&store) as Arc<dyn CatchStore>,
        );
        hub.in_scope(async {
            hub.scope(|scope| {
                scope.set_user("u-1", None);
                scope.set_tag("global", "scope");
                scope.set_tag("equipo", "core");
                scope.add_breadcrumb(Breadcrumb::new("http", "GET /x"));
            });
            hub.capture_message(Level::Warning, "aviso");
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        })
        .await;

        let events = store
            .query(crate::event::EventFilter::default())
            .await
            .unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!(
            events[0].tags.get("global").map(String::as_str),
            Some("scope")
        );
        assert_eq!(
            events[0].tags.get("equipo").map(String::as_str),
            Some("core")
        );
        assert_eq!(
            events[0].user.as_ref().map(|user| user.id.as_str()),
            Some("u-1")
        );
        assert_eq!(events[0].breadcrumbs.len(), 1);
    }

    #[test]
    fn sin_hub_las_funciones_globales_son_un_no_op() {
        assert!(hub().is_none());
        let error = std::io::Error::other("x");
        assert!(catch(&error).is_nil());
        assert!(capture_message(Level::Error, "x").is_nil());
        install_panic_hook();
        let value = scope(|scope| {
            scope.set_tag("k", "v");
            5
        });
        assert_eq!(value, 5);
    }

    #[test]
    fn el_muestreo_es_determinista() {
        let id = EventId::new();
        assert!(sampled(1.0, id));
        assert!(!sampled(0.0, id));
        assert_eq!(sampled(0.5, id), sampled(0.5, id));
    }
}
