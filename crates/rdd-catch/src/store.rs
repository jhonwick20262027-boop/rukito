//! Puerto de almacenamiento y ajustes del dashboard (§10.14, RF-279, RF-287).

use std::fmt;

use rdd_core::http::BoxFuture;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::event::{Event, EventFilter, EventId, Level};
use crate::secret::Secret;

/// Almacén de eventos y ajustes. El dashboard y la captura usan este puerto.
pub trait CatchStore: Send + Sync + 'static {
    /// Guarda un evento, aplicando el tope del store.
    fn append(&self, event: Event) -> BoxFuture<'_, rdd_core::Result<()>>;

    /// Eventos que pasan el filtro, ordenados de más reciente a más antiguo.
    fn query(&self, filter: EventFilter) -> BoxFuture<'_, rdd_core::Result<Vec<Event>>>;

    /// Un evento por identificador.
    fn get(&self, id: EventId) -> BoxFuture<'_, rdd_core::Result<Option<Event>>>;

    /// Borra los eventos anteriores a `before_ms` y devuelve cuántos quitó.
    fn prune(&self, before_ms: i64) -> BoxFuture<'_, rdd_core::Result<u64>>;

    /// Ajustes del dashboard; `default` si aún no se guardaron.
    fn settings(&self) -> BoxFuture<'_, rdd_core::Result<CatchSettings>>;

    /// Sustituye los ajustes.
    fn set_settings(&self, settings: CatchSettings) -> BoxFuture<'_, rdd_core::Result<()>>;
}

/// Destino de un webhook firmado.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct Webhook {
    /// Identificador estable.
    pub id: String,
    /// URL `http` o `https`.
    pub url: String,
    /// Secreto de la firma HMAC.
    pub secret: Secret,
    /// Cierto si debe recibir eventos.
    pub enabled: bool,
    /// Nivel mínimo que dispara el webhook.
    pub min_level: Level,
    /// Entornos aceptados; vacío significa todos.
    pub environments: Vec<String>,
}

impl Webhook {
    /// Webhook habilitado para errores y fatales, sin secreto.
    pub fn new(url: impl Into<String>) -> Self {
        Self {
            id: Uuid::new_v4().to_string(),
            url: url.into(),
            secret: Secret::default(),
            enabled: true,
            min_level: Level::Error,
            environments: Vec::new(),
        }
    }

    /// Identificador propio.
    pub fn with_id(mut self, id: impl Into<String>) -> Self {
        self.id = id.into();
        self
    }

    /// Secreto de firma.
    pub fn with_secret(mut self, secret: impl Into<Secret>) -> Self {
        self.secret = secret.into();
        self
    }

    /// Habilita o deshabilita el destino.
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// Nivel mínimo.
    pub fn min_level(mut self, level: Level) -> Self {
        self.min_level = level;
        self
    }

    /// Entornos aceptados.
    pub fn environments<I, S>(mut self, environments: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.environments = environments.into_iter().map(Into::into).collect();
        self
    }

    /// Cierto si este webhook debe recibir el evento.
    pub fn accepts(&self, event: &Event) -> bool {
        if !self.enabled || event.level.severity() < self.min_level.severity() {
            return false;
        }
        if self.environments.is_empty() {
            return true;
        }
        event
            .environment
            .as_deref()
            .is_some_and(|environment| self.environments.iter().any(|item| item == environment))
    }

    /// Cierto si tiene secreto de firma.
    pub fn has_secret(&self) -> bool {
        !self.secret.is_empty()
    }
}

impl fmt::Debug for Webhook {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Webhook")
            .field("id", &self.id)
            .field("url", &self.url)
            .field("secret", &self.secret)
            .field("enabled", &self.enabled)
            .field("min_level", &self.min_level)
            .field("environments", &self.environments)
            .finish()
    }
}

/// Ajustes persistidos junto a los eventos.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CatchSettings {
    /// Webhooks de salida.
    pub webhooks: Vec<Webhook>,
    /// Retención que usa el dashboard al podar.
    pub retention_hours: u32,
}

impl Default for CatchSettings {
    fn default() -> Self {
        Self {
            webhooks: Vec::new(),
            retention_hours: 720,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn el_webhook_filtra_por_nivel_y_entorno() {
        let webhook = Webhook::new("https://example.com/hook")
            .min_level(Level::Error)
            .environments(["production"]);
        let mut event = Event::new(Level::Error, "boom");
        event.environment = Some("production".to_owned());
        assert!(webhook.accepts(&event));

        event.level = Level::Warning;
        assert!(!webhook.accepts(&event));

        event.level = Level::Fatal;
        event.environment = Some("staging".to_owned());
        assert!(!webhook.accepts(&event));

        event.environment = None;
        assert!(!webhook.accepts(&event));
    }

    #[test]
    fn sin_entornos_acepta_cualquiera() {
        let webhook = Webhook::new("https://example.com/hook");
        let mut event = Event::new(Level::Fatal, "boom");
        event.environment = Some("staging".to_owned());
        assert!(webhook.accepts(&event));
    }

    #[test]
    fn el_secreto_no_aparece_en_el_debug() {
        let webhook = Webhook::new("https://example.com/hook").with_secret("s3cr3t");
        assert!(!format!("{webhook:?}").contains("s3cr3t"));
        let json = serde_json::to_string(&webhook).unwrap();
        assert!(json.contains("s3cr3t"));
    }
}
