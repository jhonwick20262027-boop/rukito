//! `CatchBreadcrumbs`: una breadcrumb por petición para el evento que falle
//! después (§10.14, §26.14).
//!
//! Se registra al final de la cadena global, después de `RateLimit`: una petición
//! rechazada por el limitador no llega a la ruta y no necesita breadcrumb. El
//! scope vive en un `tokio::task_local!`, así que se abre con `in_scope`
//! alrededor del resto de la cadena: si solo se abriera durante la inserción, el
//! handler ya no lo vería (RF-281).

use std::future::Future;
use std::pin::Pin;

use rdd::catch::{Breadcrumb, Level};
use rdd::http::NextArc;
use rdd::prelude::*;

pub struct CatchBreadcrumbs;

impl Middleware for CatchBreadcrumbs {
    fn handle<'a>(
        &'a self,
        req: Request,
        next: NextArc,
    ) -> Pin<Box<dyn Future<Output = Result<Response>> + Send + 'a>> {
        Box::pin(rdd::catch::in_scope(async move {
            let method = req.method().clone();
            let path = req.uri().path().to_owned();
            rdd::catch::scope(|scope| {
                scope.add_breadcrumb(
                    Breadcrumb::new("http", format!("{method} {path}")).level(Level::Info),
                );
            });
            next(req).await
        }))
    }
}
