//! Store y configuración de `--catch` (§10.14, §26.14).
//!
//! Sin `REDIS_URL` los eventos viven en las tablas de `rdd_catch_events` y
//! `rdd_catch_settings` del adaptador que ya usa la app: SQLite por defecto o el
//! motor de `DATABASE_URL`, sin recompilar `rdd-catch`. Con `REDIS_URL` el store
//! es el cliente RESP2 propio. La inicialización ocurre antes de abrir el
//! socket: una tabla ausente o una conexión rechazada fallan el arranque (RF-119).

use std::sync::Arc;

use rdd::catch::{CatchConfig, CatchStore, Dsn, RedisCatchStore, RedisClient, SqlCatchStore};
use rdd::db::DbAdapter;
use rdd::{Error, Result};

/// Configuración del hub y el store elegido en tiempo de ejecución.
pub async fn load(adapter: Arc<dyn DbAdapter>) -> Result<(CatchConfig, Arc<dyn CatchStore>)> {
    let config = CatchConfig::from_env().map_err(|err| Error::Internal(err.into()))?;

    if let Some(url) = super::env_opt("REDIS_URL") {
        let client = RedisClient::connect(&url).map_err(|err| Error::Internal(err.into()))?;
        let store = RedisCatchStore::new(client).map_err(|err| Error::Internal(err.into()))?;
        // Una instancia caída se descubre al arrancar, no en la primera captura.
        store
            .ping()
            .await
            .map_err(|err| Error::Internal(err.into()))?;
        return Ok((config, Arc::new(store)));
    }

    let max = super::env_or("CATCH_MAX_EVENTS", "10000")
        .parse()
        .unwrap_or(10_000);
    let store = SqlCatchStore::new(adapter).max_events(max);
    // Sin las tablas, el arranque falla aquí y no en la primera petición.
    store.settings().await.map_err(|err| {
        Error::internal(anyhow::anyhow!(
            "store SQL de rdd-catch no disponible ({err}): aplica migrations/0004_catch.sql"
        ))
    })?;
    Ok((config, Arc::new(store)))
}

/// Clave pública y proyecto que autentica la ingesta del dashboard (RF-288).
///
/// Con `RDD_CATCH_DSN` se usan los de su URL, que es lo que llevan los clientes
/// remotos; sin DSN la demo acepta una clave pública propia, igual que un DSN de
/// Sentry (la clave pública identifica, no autoriza a leer).
pub fn ingest_key() -> (String, String) {
    if let Some(raw) = super::env_opt("RDD_CATCH_DSN")
        && let Ok(dsn) = Dsn::parse(&raw)
    {
        return (dsn.public_key().to_owned(), dsn.project_id().to_owned());
    }
    (
        super::env_or("RDD_CATCH_PUBLIC_KEY", "todo-app-public"),
        super::env_or("RDD_CATCH_PROJECT", "todo-app"),
    )
}
