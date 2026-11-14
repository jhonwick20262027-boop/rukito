//! Captura de errores estilo Sentry para rdd (§10.14, ADR-35).
//!
//! Modelo neutral de eventos, DSN, scope por tarea, stores SQL/Memory/Redis y
//! webhooks firmados. El dashboard HTTP (`CatchHttp`) se monta desde `rdd-axum`
//! con la feature `catch`; este crate no conoce ninguna plataforma (RA-026).

mod capture;
mod config;
mod dsn;
mod event;
mod http;
mod memory;
#[cfg(any(feature = "http", feature = "webhook"))]
mod outbound;
#[cfg(feature = "redis")]
mod redis;
mod scope;
mod secret;
mod sql;
mod stack;
mod store;
mod transport;
#[cfg(feature = "webhook")]
mod webhook;

pub use capture::{
    Catch, capture_message, catch, catch_err, hub, in_scope, init, install_panic_hook, scope,
};
pub use config::{CatchConfig, CatchConfigError};
pub use dsn::Dsn;
pub use event::{
    Breadcrumb, Event, EventFilter, EventId, Exception, Level, RequestInfo, StackFrame, User,
};
pub use http::{CatchHttp, CatchHttpConfig};
pub use memory::MemoryCatchStore;
pub use rdd_core::http::BoxFuture;
pub use secret::Secret;
pub use sql::SqlCatchStore;
pub use store::{CatchSettings, CatchStore, Webhook};
pub use transport::CatchTransport;

#[cfg(feature = "redis")]
pub use redis::{RedisCatchStore, RedisClient};
#[cfg(feature = "http")]
pub use transport::HttpTransport;

/// Comparación en tiempo constante de dos textos (clave del DSN en la ingesta).
pub(crate) fn constant_time_eq(left: &[u8], right: &[u8]) -> bool {
    if left.len() != right.len() {
        return false;
    }
    let mut difference = 0_u8;
    for (a, b) in left.iter().zip(right) {
        difference |= a ^ b;
    }
    difference == 0
}
