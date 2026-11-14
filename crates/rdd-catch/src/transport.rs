//! Transportes de captura (§10.14): store local o ingesta por DSN.

use std::sync::Arc;

use rdd_core::http::BoxFuture;

use crate::event::Event;
use crate::store::CatchStore;

/// Entrega de un evento ya construido.
pub trait CatchTransport: Send + Sync + 'static {
    /// Envía el evento; un fallo se registra y nunca cambia la respuesta.
    fn send(&self, event: Event) -> BoxFuture<'_, rdd_core::Result<()>>;
}

/// Guarda en el store local y despacha los webhooks configurados.
pub(crate) struct LocalTransport {
    store: Arc<dyn CatchStore>,
}

impl LocalTransport {
    pub(crate) fn new(store: Arc<dyn CatchStore>) -> Self {
        Self { store }
    }
}

impl CatchTransport for LocalTransport {
    fn send(&self, event: Event) -> BoxFuture<'_, rdd_core::Result<()>> {
        Box::pin(async move {
            self.store.append(event.clone()).await?;
            #[cfg(feature = "webhook")]
            crate::webhook::dispatch(&self.store, &event).await;
            Ok(())
        })
    }
}

/// `POST {base}/api/{proyecto}/store` con la clave del DSN.
#[cfg(feature = "http")]
pub struct HttpTransport {
    client: crate::outbound::Client,
    dsn: crate::Dsn,
    auth: rdd_core::http::HeaderValue,
}

#[cfg(feature = "http")]
impl HttpTransport {
    /// Transporte listo para un DSN válido.
    pub fn new(dsn: crate::Dsn) -> rdd_core::Result<Self> {
        let client = crate::outbound::client()?;
        let (_, auth) = crate::outbound::header_pair(
            "x-rdd-catch-auth",
            &format!("RddCatch key={}", dsn.public_key()),
        )?;
        Ok(Self { client, dsn, auth })
    }
}

#[cfg(feature = "http")]
impl CatchTransport for HttpTransport {
    fn send(&self, event: Event) -> BoxFuture<'_, rdd_core::Result<()>> {
        Box::pin(async move {
            let body = serde_json::to_vec(&event).map_err(|err| {
                rdd_core::Error::internal(anyhow::anyhow!("el evento no es serializable: {err}"))
            })?;
            let headers = [
                (
                    rdd_core::http::HeaderName::from_static("content-type"),
                    rdd_core::http::HeaderValue::from_static("application/json"),
                ),
                (
                    rdd_core::http::HeaderName::from_static("x-rdd-catch-auth"),
                    self.auth.clone(),
                ),
            ];
            let response = crate::outbound::post(
                &self.client,
                &self.dsn.ingest_url(),
                &headers,
                bytes::Bytes::from(body),
                std::time::Duration::from_secs(10),
            )
            .await?;
            if !response.is_success() {
                return Err(rdd_core::Error::internal(anyhow::anyhow!(
                    "la ingesta respondió {}",
                    response.status.as_u16()
                )));
            }
            Ok(())
        })
    }
}
