//! Módulo `catch_demo` (§26.14).
//!
//! No tiene dominio ni infraestructura: solo un controller que falla para que el
//! dashboard de `--catch` tenga algo que mostrar. Se monta únicamente con
//! `--catch`, y su ruta se documenta en OpenAPI solo si también hay `--openapi`.

pub mod presentation;

use rdd::module;

use self::presentation::catch_demo_controller::CatchDemoController;

/// El módulo listo para montar.
pub fn module() -> rdd::Module {
    module! {
        providers: [],
        controllers: [CatchDemoController],
        middlewares: [],
    }
}
