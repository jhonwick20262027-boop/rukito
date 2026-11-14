//! Modelo del evento de captura (§10.14): nivel, identificador, excepción,
//! trama, breadcrumb, petición y filtro.

use std::collections::BTreeMap;
use std::fmt;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Milisegundos desde la época Unix.
pub(crate) fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| i64::try_from(elapsed.as_millis()).unwrap_or(i64::MAX))
        .unwrap_or(0)
}

/// Gravedad del evento.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    /// Pánico o fallo irrecuperable.
    Fatal,
    /// Error capturado.
    Error,
    /// Advertencia.
    Warning,
    /// Mensaje informativo.
    #[default]
    Info,
    /// Detalle de depuración.
    Debug,
}

impl Level {
    /// Nombre estable en JSON y en los filtros.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Fatal => "fatal",
            Self::Error => "error",
            Self::Warning => "warning",
            Self::Info => "info",
            Self::Debug => "debug",
        }
    }

    /// Analiza un nivel sin distinguir mayúsculas.
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "fatal" => Some(Self::Fatal),
            "error" => Some(Self::Error),
            "warning" | "warn" => Some(Self::Warning),
            "info" => Some(Self::Info),
            "debug" => Some(Self::Debug),
            _ => None,
        }
    }

    /// Severidad de mayor a menor, para `min_level`.
    pub fn severity(self) -> u8 {
        match self {
            Self::Fatal => 4,
            Self::Error => 3,
            Self::Warning => 2,
            Self::Info => 1,
            Self::Debug => 0,
        }
    }
}

impl fmt::Display for Level {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Identificador de un evento.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct EventId(Uuid);

impl EventId {
    /// Identificador nuevo.
    pub fn new() -> Self {
        Self(Uuid::new_v4())
    }

    /// Identificador vacío: lo devuelven las funciones globales sin hub.
    pub fn nil() -> Self {
        Self(Uuid::nil())
    }

    /// Cierto si es el identificador vacío.
    pub fn is_nil(self) -> bool {
        self.0.is_nil()
    }

    /// UUID subyacente.
    pub fn as_uuid(self) -> Uuid {
        self.0
    }

    /// Analiza el texto de un identificador.
    pub fn parse(raw: &str) -> Option<Self> {
        Uuid::parse_str(raw.trim()).ok().map(Self)
    }
}

impl Default for EventId {
    fn default() -> Self {
        Self::nil()
    }
}

impl fmt::Display for EventId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// Usuario afectado, tomado del scope.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct User {
    /// Identificador estable del usuario.
    pub id: String,
    /// Correo, si la app lo conoce.
    pub email: Option<String>,
}

/// Una trama del stack.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StackFrame {
    /// Símbolo de la función.
    pub symbol: String,
    /// Archivo de origen.
    pub file: Option<String>,
    /// Línea.
    pub line: Option<u32>,
    /// Columna.
    pub column: Option<u32>,
    /// Cierto si la trama es de la aplicación y no de una dependencia.
    pub in_app: bool,
}

/// Excepción con su stack.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Exception {
    /// Tipo del error.
    pub kind: String,
    /// Mensaje.
    pub value: String,
    /// Tramas capturadas.
    pub frames: Vec<StackFrame>,
}

/// Pista de lo ocurrido antes del evento.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Breadcrumb {
    /// Milisegundos desde la época Unix.
    pub timestamp: i64,
    /// Categoría, por ejemplo `http`.
    pub category: String,
    /// Texto.
    pub message: String,
    /// Nivel.
    pub level: Level,
    /// Datos adicionales, todos de texto.
    pub data: BTreeMap<String, String>,
}

impl Breadcrumb {
    /// Breadcrumb con la marca de tiempo actual.
    pub fn new(category: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            timestamp: now_ms(),
            category: category.into(),
            message: message.into(),
            level: Level::Info,
            data: BTreeMap::new(),
        }
    }

    /// Nivel de la breadcrumb.
    pub fn level(mut self, level: Level) -> Self {
        self.level = level;
        self
    }

    /// Dato adicional.
    pub fn data(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.data.insert(key.into(), value.into());
        self
    }
}

/// Petición HTTP asociada al evento, con cabeceras ya redactadas.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RequestInfo {
    /// Método.
    pub method: String,
    /// Ruta, sin consulta.
    pub path: String,
    /// Cabeceras no sensibles.
    pub headers: BTreeMap<String, String>,
    /// Identificador de correlación, si la app lo tiene.
    pub request_id: Option<String>,
}

impl RequestInfo {
    /// Petición con método y ruta.
    pub fn new(method: impl Into<String>, path: impl Into<String>) -> Self {
        Self {
            method: method.into(),
            path: path.into(),
            headers: BTreeMap::new(),
            request_id: None,
        }
    }

    /// Añade una cabecera salvo que sea sensible (RF-283).
    pub fn with_header(mut self, name: impl AsRef<str>, value: impl Into<String>) -> Self {
        let name = name.as_ref().to_ascii_lowercase();
        if !is_sensitive_header(&name) {
            self.headers.insert(name, value.into());
        }
        self
    }

    /// Identificador de correlación.
    pub fn with_request_id(mut self, request_id: impl Into<String>) -> Self {
        self.request_id = Some(request_id.into());
        self
    }
}

/// Cabeceras que nunca viajan al evento (§10.14, RF-283).
fn is_sensitive_header(name: &str) -> bool {
    matches!(
        name,
        "authorization" | "cookie" | "set-cookie" | "x-api-key" | "proxy-authorization"
    )
}

/// Evento completo.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Event {
    /// Identificador.
    pub id: EventId,
    /// Milisegundos desde la época Unix.
    pub timestamp: i64,
    /// Nivel.
    pub level: Level,
    /// Mensaje resumido.
    pub message: String,
    /// Excepción, si la captura vino de un error.
    pub exception: Option<Exception>,
    /// Tags combinados.
    pub tags: BTreeMap<String, String>,
    /// Datos libres del scope.
    pub extra: BTreeMap<String, serde_json::Value>,
    /// Breadcrumbs del scope.
    pub breadcrumbs: Vec<Breadcrumb>,
    /// Usuario.
    pub user: Option<User>,
    /// Petición.
    pub request: Option<RequestInfo>,
    /// Entorno.
    pub environment: Option<String>,
    /// Release.
    pub release: Option<String>,
    /// Host.
    pub server_name: Option<String>,
    /// Cierto si la app lo capturó; los pánicos son `false` vía `handled`.
    pub handled: bool,
    /// Huella estable de agrupación.
    pub fingerprint: String,
}

impl Event {
    /// Evento de mensaje sin excepción ni stack.
    pub fn new(level: Level, message: impl Into<String>) -> Self {
        let message = message.into();
        Self {
            id: EventId::new(),
            timestamp: now_ms(),
            level,
            fingerprint: crate::stack::fingerprint_message(&message),
            message,
            exception: None,
            tags: BTreeMap::new(),
            extra: BTreeMap::new(),
            breadcrumbs: Vec::new(),
            user: None,
            request: None,
            environment: None,
            release: None,
            server_name: None,
            handled: true,
        }
    }

    /// Evento con excepción; recalcula la huella desde el stack.
    pub fn with_exception(mut self, exception: Exception) -> Self {
        self.fingerprint = crate::stack::fingerprint_exception(&exception);
        if self.message.is_empty() {
            self.message.clone_from(&exception.value);
        }
        self.exception = Some(exception);
        self
    }
}

/// Filtro de consulta del dashboard y de los stores.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EventFilter {
    /// Milisegundos desde (inclusive).
    pub from: Option<i64>,
    /// Milisegundos hasta (inclusive).
    pub to: Option<i64>,
    /// Nivel exacto.
    pub level: Option<Level>,
    /// Entorno exacto.
    pub environment: Option<String>,
    /// Release exacta.
    pub release: Option<String>,
    /// Tag `clave`/`valor`.
    pub tag: Option<(String, String)>,
    /// Texto libre en mensaje, excepción o tags.
    pub search: Option<String>,
    /// Máximo de eventos.
    pub limit: Option<usize>,
    /// Eventos a saltar tras ordenar.
    pub offset: Option<usize>,
}

impl EventFilter {
    /// Cierto si el evento pasa todos los criterios activos.
    pub fn matches(&self, event: &Event) -> bool {
        if let Some(from) = self.from
            && event.timestamp < from
        {
            return false;
        }
        if let Some(to) = self.to
            && event.timestamp > to
        {
            return false;
        }
        if let Some(level) = self.level
            && event.level != level
        {
            return false;
        }
        if let Some(environment) = &self.environment
            && event.environment.as_deref() != Some(environment.as_str())
        {
            return false;
        }
        if let Some(release) = &self.release
            && event.release.as_deref() != Some(release.as_str())
        {
            return false;
        }
        if let Some((key, value)) = &self.tag
            && event.tags.get(key) != Some(value)
        {
            return false;
        }
        if let Some(search) = &self.search {
            let needle = search.to_lowercase();
            if needle.is_empty() {
                return true;
            }
            let in_message = event.message.to_lowercase().contains(&needle);
            let in_exception = event
                .exception
                .as_ref()
                .is_some_and(|exception| exception.value.to_lowercase().contains(&needle));
            let in_tags = event.tags.iter().any(|(key, value)| {
                key.to_lowercase().contains(&needle) || value.to_lowercase().contains(&needle)
            });
            let in_fingerprint = event.fingerprint.contains(&needle);
            if !(in_message || in_exception || in_tags || in_fingerprint) {
                return false;
            }
        }
        true
    }

    /// Filtra, ordena de más reciente a más antiguo y pagina.
    pub fn apply(&self, mut events: Vec<Event>) -> Vec<Event> {
        events.retain(|event| self.matches(event));
        events.sort_by(|a, b| b.timestamp.cmp(&a.timestamp).then_with(|| b.id.cmp(&a.id)));
        let offset = self.offset.unwrap_or(0);
        let events = events.into_iter().skip(offset);
        match self.limit {
            Some(limit) => events.take(limit).collect(),
            None => events.collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(level: Level, message: &str, tags: &[(&str, &str)]) -> Event {
        let mut event = Event::new(level, message);
        for (key, value) in tags {
            event.tags.insert((*key).to_owned(), (*value).to_owned());
        }
        event
    }

    #[test]
    fn las_cabeceras_sensibles_no_entran() {
        let request = RequestInfo::new("GET", "/x")
            .with_header("Authorization", "Bearer x")
            .with_header("Cookie", "a=b")
            .with_header("X-Api-Key", "k")
            .with_header("Accept", "text/plain");
        assert_eq!(request.headers.len(), 1);
        assert_eq!(
            request.headers.get("accept").map(String::as_str),
            Some("text/plain")
        );
    }

    #[test]
    fn el_filtro_combina_criterios_y_pagina() {
        let mut older = event(Level::Error, "boom", &[("team", "core")]);
        older.timestamp = 1_000;
        let mut newer = event(Level::Warning, "aviso", &[("team", "web")]);
        newer.timestamp = 2_000;

        let filter = EventFilter {
            tag: Some(("team".to_owned(), "core".to_owned())),
            ..EventFilter::default()
        };
        let result = filter.apply(vec![older.clone(), newer.clone()]);
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].message, "boom");

        let filter = EventFilter {
            search: Some("AVISO".to_owned()),
            ..EventFilter::default()
        };
        let result = filter.apply(vec![older, newer]);
        assert_eq!(result[0].message, "aviso");
    }

    #[test]
    fn el_filtro_ordena_descendente_y_pagina() {
        let mut events = Vec::new();
        for index in 0..3 {
            let mut event = Event::new(Level::Info, format!("evento {index}"));
            event.timestamp = index;
            events.push(event);
        }
        let filter = EventFilter {
            offset: Some(1),
            limit: Some(1),
            ..EventFilter::default()
        };
        let result = filter.apply(events);
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].timestamp, 1);
    }

    #[test]
    fn el_id_nulo_es_estable() {
        assert!(EventId::nil().is_nil());
        assert!(!EventId::new().is_nil());
        assert_eq!(EventId::default(), EventId::nil());
    }
}
