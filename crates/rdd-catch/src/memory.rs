//! Store en memoria (§10.14, RF-285): semántica de referencia para los tests.

use std::sync::{Mutex, MutexGuard};

use rdd_core::http::BoxFuture;

use crate::event::{Event, EventFilter, EventId};
use crate::store::{CatchSettings, CatchStore};

/// Eventos en un `Vec` protegido, con tope y orden por fecha al consultar.
pub struct MemoryCatchStore {
    events: Mutex<Vec<Event>>,
    settings: Mutex<CatchSettings>,
    max_events: usize,
}

impl Default for MemoryCatchStore {
    fn default() -> Self {
        Self::new(10_000)
    }
}

impl MemoryCatchStore {
    /// Store vacío con el tope indicado.
    pub fn new(max_events: usize) -> Self {
        Self {
            events: Mutex::new(Vec::new()),
            settings: Mutex::new(CatchSettings::default()),
            max_events,
        }
    }

    fn events(&self) -> MutexGuard<'_, Vec<Event>> {
        self.events.lock().unwrap_or_else(|err| err.into_inner())
    }

    fn settings_lock(&self) -> MutexGuard<'_, CatchSettings> {
        self.settings.lock().unwrap_or_else(|err| err.into_inner())
    }
}

impl CatchStore for MemoryCatchStore {
    fn append(&self, event: Event) -> BoxFuture<'_, rdd_core::Result<()>> {
        Box::pin(async move {
            if self.max_events == 0 {
                return Ok(());
            }
            let mut events = self.events();
            events.push(event);
            while events.len() > self.max_events {
                let oldest = events
                    .iter()
                    .enumerate()
                    .min_by_key(|(_, event)| event.timestamp)
                    .map(|(index, _)| index);
                match oldest {
                    Some(index) => {
                        events.remove(index);
                    }
                    None => break,
                }
            }
            Ok(())
        })
    }

    fn query(&self, filter: EventFilter) -> BoxFuture<'_, rdd_core::Result<Vec<Event>>> {
        Box::pin(async move { Ok(filter.apply(self.events().clone())) })
    }

    fn get(&self, id: EventId) -> BoxFuture<'_, rdd_core::Result<Option<Event>>> {
        Box::pin(async move { Ok(self.events().iter().find(|event| event.id == id).cloned()) })
    }

    fn prune(&self, before_ms: i64) -> BoxFuture<'_, rdd_core::Result<u64>> {
        Box::pin(async move {
            let mut events = self.events();
            let before = events.len();
            events.retain(|event| event.timestamp >= before_ms);
            Ok(u64::try_from(before - events.len()).unwrap_or(u64::MAX))
        })
    }

    fn settings(&self) -> BoxFuture<'_, rdd_core::Result<CatchSettings>> {
        Box::pin(async move { Ok(self.settings_lock().clone()) })
    }

    fn set_settings(&self, settings: CatchSettings) -> BoxFuture<'_, rdd_core::Result<()>> {
        Box::pin(async move {
            *self.settings_lock() = settings;
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::event::Level;

    #[tokio::test]
    async fn append_respeta_el_tope_y_conserva_los_recientes() {
        let store = MemoryCatchStore::new(2);
        for index in 0..3 {
            let mut event = Event::new(Level::Info, format!("evento {index}"));
            event.timestamp = index;
            store.append(event).await.unwrap();
        }
        let events = store.query(EventFilter::default()).await.unwrap();
        assert_eq!(events.len(), 2);
        assert_eq!(events[0].timestamp, 2);
        assert_eq!(events[1].timestamp, 1);
    }

    #[tokio::test]
    async fn query_filtra_y_get_recupera() {
        let store = MemoryCatchStore::default();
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
            ..EventFilter::default()
        };
        let events = store.query(filter).await.unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].id, id);
        assert_eq!(store.get(id).await.unwrap().unwrap().id, id);
        assert!(store.get(EventId::new()).await.unwrap().is_none());
    }

    #[tokio::test]
    async fn prune_borra_por_fecha_y_cuenta() {
        let store = MemoryCatchStore::default();
        for timestamp in [100, 200, 300] {
            let mut event = Event::new(Level::Info, "x");
            event.timestamp = timestamp;
            store.append(event).await.unwrap();
        }
        assert_eq!(store.prune(250).await.unwrap(), 2);
        assert_eq!(store.query(EventFilter::default()).await.unwrap().len(), 1);
    }

    #[tokio::test]
    async fn los_ajustes_se_guardan_y_se_leen() {
        let store = MemoryCatchStore::default();
        assert_eq!(store.settings().await.unwrap(), CatchSettings::default());
        let settings = CatchSettings {
            webhooks: vec![crate::store::Webhook::new("https://example.com/hook")],
            retention_hours: 24,
        };
        store.set_settings(settings.clone()).await.unwrap();
        assert_eq!(store.settings().await.unwrap(), settings);
    }

    #[tokio::test]
    async fn dos_tareas_concurrentes_no_corrompen_el_store() {
        let store = std::sync::Arc::new(MemoryCatchStore::new(100));
        let mut tasks = Vec::new();
        for task in 0..4 {
            let store = std::sync::Arc::clone(&store);
            tasks.push(tokio::spawn(async move {
                for index in 0..25 {
                    store
                        .append(Event::new(Level::Info, format!("{task}-{index}")))
                        .await
                        .unwrap();
                }
            }));
        }
        for task in tasks {
            task.await.unwrap();
        }
        assert_eq!(
            store.query(EventFilter::default()).await.unwrap().len(),
            100
        );
    }
}
