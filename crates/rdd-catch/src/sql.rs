//! Store SQL sobre el puerto `DbAdapter` (§10.14, RF-292).
//!
//! No conoce ningún driver: usa el adaptador activo de §12, así que el mismo
//! código persiste en SQLite, PostgreSQL o cualquier motor registrado. El DDL
//! viaja como migración del proyecto (`SqlCatchStore::SCHEMA`), nunca se aplica
//! al arrancar el servidor (RF-117).

use std::sync::Arc;

use rdd_core::db::{DbAdapter, Row, Value};
use rdd_core::http::BoxFuture;

use crate::event::{Event, EventFilter, EventId};
use crate::store::{CatchSettings, CatchStore};

const EVENTS: &str = "rdd_catch_events";
const SETTINGS: &str = "rdd_catch_settings";
const SETTINGS_ROW: &str = "default";
const EVENT_COLUMNS: &[&str] = &[
    "id",
    "occurred_at",
    "level",
    "environment",
    "release",
    "fingerprint",
    "payload",
];

/// Eventos y ajustes en las tablas del adaptador activo.
pub struct SqlCatchStore {
    adapter: Arc<dyn DbAdapter>,
    max_events: usize,
}

impl SqlCatchStore {
    /// Store sobre un adaptador ya conectado.
    pub fn new(adapter: Arc<dyn DbAdapter>) -> Self {
        Self {
            adapter,
            max_events: 10_000,
        }
    }

    /// Tope de eventos que conserva `append`.
    pub fn max_events(mut self, max: usize) -> Self {
        self.max_events = max;
        self
    }

    /// DDL portable de las dos tablas; la migración del proyecto lo copia.
    pub const SCHEMA: &'static str = "\
CREATE TABLE IF NOT EXISTS rdd_catch_events (
    id          TEXT PRIMARY KEY NOT NULL,
    occurred_at BIGINT NOT NULL,
    level       TEXT NOT NULL,
    environment TEXT,
    release     TEXT,
    fingerprint TEXT NOT NULL,
    payload     TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS rdd_catch_settings (
    id      TEXT PRIMARY KEY NOT NULL,
    payload TEXT NOT NULL
);
";

    async fn enforce_cap(&self) -> rdd_core::Result<()> {
        let rows = self.adapter.all(EVENTS).await?;
        if rows.len() <= self.max_events {
            return Ok(());
        }
        let mut entries: Vec<(i64, String)> = rows
            .iter()
            .filter_map(|row| {
                let timestamp = row.get("occurred_at")?.as_i64().ok()?;
                let id = row.get("id")?.as_text().ok()?.to_owned();
                Some((timestamp, id))
            })
            .collect();
        entries.sort();
        let excess = rows.len() - self.max_events;
        for (_, id) in entries.into_iter().take(excess) {
            self.adapter.delete(EVENTS, "id", &Value::from(id)).await?;
        }
        Ok(())
    }
}

impl CatchStore for SqlCatchStore {
    fn append(&self, event: Event) -> BoxFuture<'_, rdd_core::Result<()>> {
        Box::pin(async move {
            let payload = serde_json::to_string(&event).map_err(|err| {
                rdd_core::Error::internal(anyhow::anyhow!("el evento no es serializable: {err}"))
            })?;
            let values = vec![
                Value::from(event.id.to_string()),
                Value::I64(event.timestamp),
                Value::from(event.level.as_str()),
                event.environment.clone().into(),
                event.release.clone().into(),
                Value::from(event.fingerprint.clone()),
                Value::from(payload),
            ];
            self.adapter.save(EVENTS, EVENT_COLUMNS, &values).await?;
            self.enforce_cap().await
        })
    }

    fn query(&self, filter: EventFilter) -> BoxFuture<'_, rdd_core::Result<Vec<Event>>> {
        Box::pin(async move {
            let rows = self.adapter.all(EVENTS).await?;
            let events = rows.iter().filter_map(event_from_row).collect();
            Ok(filter.apply(events))
        })
    }

    fn get(&self, id: EventId) -> BoxFuture<'_, rdd_core::Result<Option<Event>>> {
        Box::pin(async move {
            let row = self
                .adapter
                .get(EVENTS, "id", &Value::from(id.to_string()))
                .await?;
            Ok(row.as_ref().and_then(event_from_row))
        })
    }

    fn prune(&self, before_ms: i64) -> BoxFuture<'_, rdd_core::Result<u64>> {
        Box::pin(async move {
            let rows = self.adapter.all(EVENTS).await?;
            let mut removed = 0_u64;
            for row in rows {
                let old = row
                    .get("occurred_at")
                    .and_then(|value| value.as_i64().ok())
                    .is_some_and(|timestamp| timestamp < before_ms);
                if !old {
                    continue;
                }
                let Some(id) = row.get("id").and_then(|value| value.as_text().ok()) else {
                    continue;
                };
                if self.adapter.delete(EVENTS, "id", &Value::from(id)).await? {
                    removed += 1;
                }
            }
            Ok(removed)
        })
    }

    fn settings(&self) -> BoxFuture<'_, rdd_core::Result<CatchSettings>> {
        Box::pin(async move {
            let row = self
                .adapter
                .get(SETTINGS, "id", &Value::from(SETTINGS_ROW))
                .await?;
            let Some(row) = row else {
                return Ok(CatchSettings::default());
            };
            let payload = row
                .get("payload")
                .and_then(|value| value.as_text().ok())
                .ok_or_else(|| {
                    rdd_core::Error::internal(anyhow::anyhow!(
                        "la fila `default` de `{SETTINGS}` no trae `payload` de texto"
                    ))
                })?;
            serde_json::from_str(payload).map_err(|err| {
                rdd_core::Error::internal(anyhow::anyhow!(
                    "los ajustes de `{SETTINGS}` no son JSON válido: {err}"
                ))
            })
        })
    }

    fn set_settings(&self, settings: CatchSettings) -> BoxFuture<'_, rdd_core::Result<()>> {
        Box::pin(async move {
            let payload = serde_json::to_string(&settings).map_err(|err| {
                rdd_core::Error::internal(anyhow::anyhow!(
                    "los ajustes no son serializables: {err}"
                ))
            })?;
            self.adapter
                .save(
                    SETTINGS,
                    &["id", "payload"],
                    &[Value::from(SETTINGS_ROW), Value::from(payload)],
                )
                .await
        })
    }
}

/// RF-292: una fila ilegible se omite con `tracing` y no tumba la consulta.
fn event_from_row(row: &Row) -> Option<Event> {
    let payload = row.get("payload")?.as_text().ok()?;
    match serde_json::from_str(payload) {
        Ok(event) => Some(event),
        Err(err) => {
            let id = row
                .get("id")
                .and_then(|value| value.as_text().ok())
                .unwrap_or("<sin id>");
            tracing::warn!(id, "evento de rdd-catch ilegible en el store SQL: {err}");
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::event::Level;
    use crate::memory::MemoryCatchStore;
    use crate::store::Webhook;
    use rdd_core::db::MemoryBackend;

    fn store(max: usize) -> SqlCatchStore {
        SqlCatchStore::new(Arc::new(MemoryBackend::new())).max_events(max)
    }

    #[tokio::test]
    async fn append_query_y_get_sobre_el_puerto() {
        let store = store(10);
        let mut event = Event::new(Level::Error, "boom");
        event.tags.insert("team".to_owned(), "core".to_owned());
        let id = event.id;
        store.append(event).await.unwrap();
        store
            .append(Event::new(Level::Info, "ruido"))
            .await
            .unwrap();

        let filter = EventFilter {
            level: Some(Level::Error),
            tag: Some(("team".to_owned(), "core".to_owned())),
            ..EventFilter::default()
        };
        let events = store.query(filter).await.unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].id, id);
        assert_eq!(store.get(id).await.unwrap().unwrap().id, id);
        assert!(store.get(EventId::new()).await.unwrap().is_none());
    }

    #[tokio::test]
    async fn append_respeta_el_tope() {
        let store = store(2);
        for timestamp in 0..3 {
            let mut event = Event::new(Level::Info, "x");
            event.timestamp = timestamp;
            store.append(event).await.unwrap();
        }
        let events = store.query(EventFilter::default()).await.unwrap();
        assert_eq!(events.len(), 2);
        assert_eq!(events[0].timestamp, 2);
        assert_eq!(events[1].timestamp, 1);
    }

    #[tokio::test]
    async fn prune_borra_por_fecha_y_cuenta() {
        let store = store(10);
        for timestamp in [100, 200, 300] {
            let mut event = Event::new(Level::Info, "x");
            event.timestamp = timestamp;
            store.append(event).await.unwrap();
        }
        assert_eq!(store.prune(250).await.unwrap(), 2);
        assert_eq!(store.query(EventFilter::default()).await.unwrap().len(), 1);
    }

    #[tokio::test]
    async fn los_ajustes_usan_la_fila_default() {
        let store = store(10);
        assert_eq!(store.settings().await.unwrap(), CatchSettings::default());
        let settings = CatchSettings {
            webhooks: vec![Webhook::new("https://example.com/hook").with_secret("k")],
            retention_hours: 48,
        };
        store.set_settings(settings.clone()).await.unwrap();
        assert_eq!(store.settings().await.unwrap(), settings);
    }

    #[tokio::test]
    async fn una_fila_ilegible_se_omite() {
        let backend = Arc::new(MemoryBackend::new());
        let adapter = Arc::clone(&backend) as Arc<dyn DbAdapter>;
        let store = SqlCatchStore::new(adapter);
        backend
            .save(
                EVENTS,
                EVENT_COLUMNS,
                &[
                    Value::from("roto"),
                    Value::I64(1),
                    Value::from("error"),
                    Value::Null,
                    Value::Null,
                    Value::from("abc"),
                    Value::from("esto no es json"),
                ],
            )
            .await
            .unwrap();
        store
            .append(Event::new(Level::Error, "bien"))
            .await
            .unwrap();
        let events = store.query(EventFilter::default()).await.unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].message, "bien");
    }

    #[tokio::test]
    async fn comparte_semantica_con_el_store_en_memoria() {
        let sql = store(10);
        let memory = MemoryCatchStore::new(10);
        for timestamp in [3, 1, 2] {
            let mut event = Event::new(Level::Warning, format!("e{timestamp}"));
            event.timestamp = timestamp;
            sql.append(event.clone()).await.unwrap();
            memory.append(event).await.unwrap();
        }
        let filter = EventFilter {
            limit: Some(2),
            ..EventFilter::default()
        };
        let from_sql: Vec<i64> = sql
            .query(filter.clone())
            .await
            .unwrap()
            .iter()
            .map(|event| event.timestamp)
            .collect();
        let from_memory: Vec<i64> = memory
            .query(filter)
            .await
            .unwrap()
            .iter()
            .map(|event| event.timestamp)
            .collect();
        assert_eq!(from_sql, from_memory);
        assert_eq!(from_sql, vec![3, 2]);
    }
}
