//! Configuración del hub de captura (§10.14, RF-280).
//!
//! Precedencia **constructor > entorno > defecto no secreto**: `from_env` lee el
//! entorno y los constructores pisan esos valores.

use std::collections::BTreeMap;

use crate::Dsn;

/// Error al leer la configuración del entorno.
#[derive(Debug, thiserror::Error)]
pub enum CatchConfigError {
    /// DSN inválido; el mensaje nunca repite la clave.
    #[error("{0}")]
    Dsn(String),
    /// Una variable numérica no se puede interpretar.
    #[error("`{variable}` debe ser un número: {value}")]
    Number {
        /// Variable del entorno.
        variable: &'static str,
        /// Valor recibido.
        value: String,
    },
    /// Los tags globales no tienen el formato `clave=valor,clave=valor`.
    #[error("`RDD_CATCH_TAGS` espera pares clave=valor separados por comas")]
    Tags,
}

/// Política del hub: destino, entorno, release, tags y muestreo.
#[derive(Clone, Debug)]
pub struct CatchConfig {
    dsn: Option<Dsn>,
    environment: Option<String>,
    release: Option<String>,
    server_name: Option<String>,
    tags: BTreeMap<String, String>,
    sample_rate: f64,
    max_breadcrumbs: usize,
    capture_panics: bool,
}

impl Default for CatchConfig {
    fn default() -> Self {
        Self {
            dsn: None,
            environment: Some("development".to_owned()),
            release: Some(env!("CARGO_PKG_VERSION").to_owned()),
            server_name: None,
            tags: BTreeMap::new(),
            sample_rate: 1.0,
            max_breadcrumbs: 32,
            capture_panics: true,
        }
    }
}

impl CatchConfig {
    /// Configuración por defecto: sin DSN, entorno `development`, muestreo total.
    pub fn new() -> Self {
        Self::default()
    }

    /// Lee `RDD_CATCH_DSN`, `RDD_CATCH_ENVIRONMENT`, `RDD_CATCH_RELEASE`,
    /// `RDD_CATCH_TAGS` y `RDD_CATCH_SAMPLE_RATE`.
    pub fn from_env() -> Result<Self, CatchConfigError> {
        let mut config = Self::default();
        if let Some(raw) = env_nonempty("RDD_CATCH_DSN") {
            let dsn = Dsn::parse(&raw).map_err(|err| CatchConfigError::Dsn(err.to_string()))?;
            config.dsn = Some(dsn);
        }
        if let Some(value) = env_nonempty("RDD_CATCH_ENVIRONMENT") {
            config.environment = Some(value);
        }
        if let Some(value) = env_nonempty("RDD_CATCH_RELEASE") {
            config.release = Some(value);
        }
        if let Some(value) = env_nonempty("RDD_CATCH_TAGS") {
            config.tags = parse_tags(&value)?;
        }
        if let Some(value) = env_nonempty("RDD_CATCH_SAMPLE_RATE") {
            let rate = value.parse::<f64>().map_err(|_| CatchConfigError::Number {
                variable: "RDD_CATCH_SAMPLE_RATE",
                value,
            })?;
            config.sample_rate = clamp_rate(rate);
        }
        Ok(config)
    }

    /// Destino remoto de la ingesta.
    pub fn dsn(mut self, dsn: Dsn) -> Self {
        self.dsn = Some(dsn);
        self
    }

    /// Entorno de todos los eventos.
    pub fn environment(mut self, environment: impl Into<String>) -> Self {
        self.environment = Some(environment.into());
        self
    }

    /// Release de todos los eventos.
    pub fn release(mut self, release: impl Into<String>) -> Self {
        self.release = Some(release.into());
        self
    }

    /// Tag global.
    pub fn tag(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.tags.insert(key.into(), value.into());
        self
    }

    /// Host del proceso.
    pub fn server_name(mut self, server_name: impl Into<String>) -> Self {
        self.server_name = Some(server_name.into());
        self
    }

    /// Muestreo acotado a `[0, 1]`.
    pub fn sample_rate(mut self, rate: f64) -> Self {
        self.sample_rate = clamp_rate(rate);
        self
    }

    /// Tope del anillo de breadcrumbs.
    pub fn max_breadcrumbs(mut self, max: usize) -> Self {
        self.max_breadcrumbs = max;
        self
    }

    /// `false` no instala el gancho de pánicos.
    pub fn capture_panics(mut self, enabled: bool) -> Self {
        self.capture_panics = enabled;
        self
    }

    pub(crate) fn dsn_value(&self) -> Option<&Dsn> {
        self.dsn.as_ref()
    }

    pub(crate) fn environment_value(&self) -> Option<String> {
        self.environment.clone()
    }

    pub(crate) fn release_value(&self) -> Option<String> {
        self.release.clone()
    }

    pub(crate) fn server_name_value(&self) -> Option<String> {
        self.server_name.clone()
    }

    /// Tags globales, la capa de menor precedencia.
    pub fn tags(&self) -> &BTreeMap<String, String> {
        &self.tags
    }

    pub(crate) fn sample_rate_value(&self) -> f64 {
        self.sample_rate
    }

    pub(crate) fn max_breadcrumbs_value(&self) -> usize {
        self.max_breadcrumbs
    }

    pub(crate) fn captures_panics(&self) -> bool {
        self.capture_panics
    }
}

impl From<CatchConfigError> for rdd_core::Error {
    fn from(err: CatchConfigError) -> Self {
        rdd_core::Error::internal(anyhow::Error::new(err))
    }
}

fn clamp_rate(rate: f64) -> f64 {
    if rate.is_nan() {
        0.0
    } else {
        rate.clamp(0.0, 1.0)
    }
}

fn env_nonempty(name: &str) -> Option<String> {
    std::env::var(name)
        .ok()
        .filter(|value| !value.trim().is_empty())
}

fn parse_tags(raw: &str) -> Result<BTreeMap<String, String>, CatchConfigError> {
    let mut tags = BTreeMap::new();
    for pair in raw.split(',') {
        let pair = pair.trim();
        if pair.is_empty() {
            continue;
        }
        let (key, value) = pair.split_once('=').ok_or(CatchConfigError::Tags)?;
        let key = key.trim();
        if key.is_empty() {
            return Err(CatchConfigError::Tags);
        }
        tags.insert(key.to_owned(), value.trim().to_owned());
    }
    Ok(tags)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn el_constructor_pisa_el_entorno() {
        let config = CatchConfig::from_env()
            .unwrap()
            .environment("staging")
            .tag("equipo", "core")
            .sample_rate(2.0);
        assert_eq!(config.environment_value().as_deref(), Some("staging"));
        assert_eq!(
            config.tags().get("equipo").map(String::as_str),
            Some("core")
        );
        assert_eq!(config.sample_rate_value(), 1.0);
    }

    #[test]
    fn los_tags_globales_se_leen_y_se_validan() {
        let tags = parse_tags("equipo=core, region = co ").unwrap();
        assert_eq!(tags.get("equipo").map(String::as_str), Some("core"));
        assert_eq!(tags.get("region").map(String::as_str), Some("co"));
        assert!(parse_tags("sin-igual").is_err());
    }

    #[test]
    fn el_muestreo_se_acota() {
        assert_eq!(
            CatchConfig::new().sample_rate(-1.0).sample_rate_value(),
            0.0
        );
        assert_eq!(
            CatchConfig::new().sample_rate(0.25).sample_rate_value(),
            0.25
        );
        assert_eq!(
            CatchConfig::new().sample_rate(f64::NAN).sample_rate_value(),
            0.0
        );
    }
}
