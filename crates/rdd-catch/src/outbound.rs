//! Cliente HTTP saliente compartido por el transporte del DSN y los webhooks.
//!
//! Es un cliente, nunca un servidor: `hyper` + `hyper-rustls` con el proveedor
//! `ring`, igual que `rdd-upload` (RA-026). No hay reintentos.

use std::time::Duration;

use anyhow::anyhow;
use bytes::Bytes;
use http::{Request, StatusCode};
use http_body_util::{BodyExt, Full};
use rdd_core::http::{HeaderName, HeaderValue, Method};

/// Cliente HTTP/1.1 con TLS para `https` y conexión directa para `http`.
pub(crate) type Client = hyper_util::client::legacy::Client<
    hyper_rustls::HttpsConnector<hyper_util::client::legacy::connect::HttpConnector>,
    Full<Bytes>,
>;

/// Construye el cliente una vez por transporte.
pub(crate) fn client() -> rdd_core::Result<Client> {
    let tls = hyper_rustls::HttpsConnectorBuilder::new()
        .with_provider_and_webpki_roots(rustls::crypto::ring::default_provider())
        .map_err(|err| {
            rdd_core::Error::internal(anyhow!("no se pudo preparar el cliente TLS: {err}"))
        })?
        .https_or_http()
        .enable_http1()
        .build();
    Ok(
        hyper_util::client::legacy::Client::builder(hyper_util::rt::TokioExecutor::new())
            .build(tls),
    )
}

/// Respuesta completa de una petición saliente.
pub(crate) struct HttpResponse {
    pub(crate) status: StatusCode,
}

impl HttpResponse {
    pub(crate) fn is_success(&self) -> bool {
        self.status.is_success()
    }
}

/// `POST` con cuerpo JSON ya serializado y tiempo límite.
pub(crate) async fn post(
    client: &Client,
    url: &str,
    headers: &[(HeaderName, HeaderValue)],
    body: Bytes,
    timeout: Duration,
) -> rdd_core::Result<HttpResponse> {
    let mut builder = Request::builder().method(Method::POST).uri(url);
    for (name, value) in headers {
        builder = builder.header(name, value);
    }
    let request = builder
        .body(Full::new(body))
        .map_err(|err| rdd_core::Error::internal(anyhow!("petición HTTP inválida: {err}")))?;

    let response = tokio::time::timeout(timeout, client.request(request))
        .await
        .map_err(|_| {
            rdd_core::Error::internal(anyhow!(
                "la petición a {url} superó el límite de {} s",
                timeout.as_secs()
            ))
        })?
        .map_err(|err| rdd_core::Error::internal(anyhow!("el destino no respondió: {err}")))?;

    let status = response.status();
    let body = tokio::time::timeout(timeout, response.into_body().collect())
        .await
        .map_err(|_| rdd_core::Error::internal(anyhow!("respuesta incompleta de {url}")))?
        .map_err(|err| rdd_core::Error::internal(anyhow!("respuesta incompleta: {err}")))?
        .to_bytes();
    if body.len() > 64 * 1024 {
        return Err(rdd_core::Error::internal(anyhow!(
            "la respuesta de {url} supera los 64 KiB"
        )));
    }
    let _ = body;
    Ok(HttpResponse { status })
}

/// Cabecera validada desde texto, sin repetir el valor en el error.
#[cfg(feature = "http")]
pub(crate) fn header_pair(
    name: &'static str,
    value: &str,
) -> rdd_core::Result<(HeaderName, HeaderValue)> {
    let header_name = HeaderName::from_static(name);
    let header_value = HeaderValue::from_str(value).map_err(|_| {
        rdd_core::Error::internal(anyhow!("`{name}` contiene caracteres no válidos en HTTP"))
    })?;
    Ok((header_name, header_value))
}
