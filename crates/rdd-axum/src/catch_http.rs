//! Montaje de `/rdd-catch` sobre el `HttpApp` (§10.14, RP-034).
//!
//! La plataforma no interpreta el evento ni las métricas: lee el cuerpo con el
//! límite de la app (RP-006), ejecuta la cadena global con `HttpApp::prepare`
//! (RP-028), llama a [`CatchHttp::handle`] y traduce la respuesta (RP-004).

use std::sync::Arc;

use axum::body::Body;
use axum::extract::Request;
use axum::http::header::CONTENT_LENGTH;
use axum::response::Response;
use rdd_catch::CatchHttp;
use rdd_core::http::{HttpApp, Prepared, normalize_path};

use crate::shim::{ReadBody, internal, normalize_uri, payload_too_large, read_capped};

/// Atiende una petición dirigida al subárbol del dashboard.
pub(crate) async fn serve_catch(
    app: Arc<HttpApp>,
    catch: Arc<CatchHttp>,
    req: Request,
) -> Response {
    let limit = app.limits.body_limit_bytes;
    let path = normalize_path(req.uri().path());
    let declared_too_big = req
        .headers()
        .get(CONTENT_LENGTH)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.parse::<usize>().ok())
        .is_some_and(|len| len > limit);

    let (mut parts, body) = req.into_parts();
    if declared_too_big {
        return payload_too_large(limit, &path);
    }
    let bytes = match read_capped(body, limit).await {
        Ok(bytes) => bytes,
        Err(ReadBody::TooLarge) => return payload_too_large(limit, &path),
        Err(ReadBody::Failed(err)) => return internal(&err),
    };
    parts.uri = match normalize_uri(&parts.uri) {
        Ok(uri) => uri,
        Err(err) => return internal(&err),
    };

    let prepared = app.prepare(http::Request::from_parts(parts, bytes)).await;
    let req = match prepared {
        Prepared::Reject(resp) => return into_axum(resp),
        Prepared::Continue(req) => req,
    };

    into_axum(catch.handle(req).await)
}

/// Respuesta del núcleo al tipo de Axum.
fn into_axum(resp: rdd_core::http::Response) -> Response {
    let (parts, body) = resp.into_parts();
    Response::from_parts(parts, Body::from(body))
}
