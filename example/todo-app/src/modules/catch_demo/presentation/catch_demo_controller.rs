//! Controller de `catch_demo` (§26.14).
//!
//! Un único `POST /catch-demo/fail`: construye un error, lo captura con
//! `rdd::catch::catch_err` (el `anyhow::Error` no implementa `std::error::Error`)
//! y lo devuelve como 500 en Problem Details. No tiene tabla ni capa de dominio;
//! existe para ejercitar la captura de punta a punta.

use rdd::controller;
use rdd::prelude::*;

pub struct CatchDemoController;

#[controller("/catch-demo")]
impl CatchDemoController {
    /// `POST /catch-demo/fail` — 500 capturado por el hub de `--catch`.
    #[post("/fail", status = 500)]
    async fn fail() -> Result<()> {
        let err = anyhow::anyhow!("fallo de demostración de rdd-catch");
        rdd::catch::catch_err(&err);
        Err(Error::Internal(err))
    }
}
