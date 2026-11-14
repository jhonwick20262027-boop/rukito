//! Webhooks firmados (§10.14, RF-287).
//!
//! Tras guardar el evento, cada webhook habilitado recibe un `POST` JSON con
//! `x-rdd-catch-event` y `x-rdd-catch-signature: sha256=<HMAC-SHA256>`. Un solo
//! intento, 5 s de plazo y un fallo que solo se registra.

use std::sync::Arc;
use std::time::Duration;

use hmac::{Hmac, Mac};
use rdd_core::http::{HeaderName, HeaderValue};
use sha2::Sha256;

use crate::event::Event;
use crate::outbound;
use crate::store::{CatchStore, Webhook};

type HmacSha256 = Hmac<Sha256>;

/// Firma HMAC-SHA256 del cuerpo, en hexadecimal.
pub fn sign(secret: &str, body: &[u8]) -> String {
    let mut mac = HmacSha256::new_from_slice(secret.as_bytes())
        .expect("HMAC-SHA256 acepta claves de cualquier longitud");
    mac.update(body);
    hex::encode(mac.finalize().into_bytes())
}

/// Despacha a todos los webhooks que aceptan el evento; nunca propaga un fallo.
pub async fn dispatch(store: &Arc<dyn CatchStore>, event: &Event) {
    let settings = match store.settings().await {
        Ok(settings) => settings,
        Err(err) => {
            tracing::warn!("rdd-catch no pudo leer los webhooks: {err}");
            return;
        }
    };
    let targets: Vec<Webhook> = settings
        .webhooks
        .into_iter()
        .filter(|webhook| webhook.accepts(event))
        .collect();
    if targets.is_empty() {
        return;
    }
    let client = match outbound::client() {
        Ok(client) => client,
        Err(err) => {
            tracing::warn!("rdd-catch no pudo preparar el cliente de webhooks: {err}");
            return;
        }
    };
    for webhook in targets {
        if let Err(err) = deliver(&client, &webhook, event).await {
            tracing::warn!(url = %webhook.url, "webhook rechazado: {err}");
        }
    }
}

/// Un `POST` firmado a un webhook concreto.
pub async fn deliver(
    client: &outbound::Client,
    webhook: &Webhook,
    event: &Event,
) -> rdd_core::Result<()> {
    if !webhook.has_secret() {
        return Err(rdd_core::Error::internal(anyhow::anyhow!(
            "el webhook `{}` no tiene secreto de firma",
            webhook.id
        )));
    }
    if !(webhook.url.starts_with("https://") || webhook.url.starts_with("http://")) {
        return Err(rdd_core::Error::internal(anyhow::anyhow!(
            "el webhook `{}` necesita una URL http o https",
            webhook.id
        )));
    }
    let body = serde_json::to_vec(event).map_err(|err| {
        rdd_core::Error::internal(anyhow::anyhow!("el evento no es serializable: {err}"))
    })?;
    let signature = sign(webhook.secret.expose(), &body);
    let event_id = event.id.to_string();
    let headers = [
        (
            HeaderName::from_static("content-type"),
            HeaderValue::from_static("application/json"),
        ),
        (
            HeaderName::from_static("x-rdd-catch-event"),
            HeaderValue::from_str(&event_id).map_err(|_| {
                rdd_core::Error::internal(anyhow::anyhow!("el id del evento no es válido en HTTP"))
            })?,
        ),
        (
            HeaderName::from_static("x-rdd-catch-signature"),
            HeaderValue::from_str(&format!("sha256={signature}")).map_err(|_| {
                rdd_core::Error::internal(anyhow::anyhow!("la firma no es válida en HTTP"))
            })?,
        ),
    ];
    let response = outbound::post(
        client,
        &webhook.url,
        &headers,
        bytes::Bytes::from(body),
        Duration::from_secs(5),
    )
    .await?;
    if !response.is_success() {
        return Err(rdd_core::Error::internal(anyhow::anyhow!(
            "el webhook respondió {}",
            response.status.as_u16()
        )));
    }
    Ok(())
}

/// Evento sintético para la prueba del dashboard.
pub async fn test(webhook: &Webhook, event: Event) -> rdd_core::Result<()> {
    let client = outbound::client()?;
    deliver(&client, webhook, &event).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_firma_es_hmac_sha256_hexadecimal() {
        let signature = sign("clave", b"{\"a\":1}");
        assert_eq!(signature.len(), 64);
        assert!(signature.chars().all(|c| c.is_ascii_hexdigit()));
        assert_eq!(signature, sign("clave", b"{\"a\":1}"));
        assert_ne!(signature, sign("otra", b"{\"a\":1}"));
    }
}
