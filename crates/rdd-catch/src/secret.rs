//! Clave de un DSN o de un webhook, redactada en `Debug` y `Display` (§10.14).

use std::fmt;

use serde::de::{self, Visitor};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// Texto secreto que nunca aparece en un log ni en un `Display`.
///
/// Se serializa tal cual para que el store pueda guardar el secreto de un
/// webhook; leerlo exige [`Secret::expose`] de forma explícita (RF-279).
#[derive(Clone, Default)]
pub struct Secret(String);

impl Secret {
    /// Secreto a partir de un texto.
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    /// Cierto si está vacío.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// El valor en claro, solo para firmar o autenticar.
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret(<redactado>)")
    }
}

impl fmt::Display for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("<redactado>")
    }
}

impl PartialEq for Secret {
    fn eq(&self, other: &Self) -> bool {
        crate::constant_time_eq(self.0.as_bytes(), other.0.as_bytes())
    }
}

impl Eq for Secret {}

impl From<&str> for Secret {
    fn from(value: &str) -> Self {
        Self::new(value)
    }
}

impl From<String> for Secret {
    fn from(value: String) -> Self {
        Self::new(value)
    }
}

impl Serialize for Secret {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.0)
    }
}

impl<'de> Deserialize<'de> for Secret {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct SecretVisitor;

        impl Visitor<'_> for SecretVisitor {
            type Value = Secret;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("un secreto como texto")
            }

            fn visit_str<E: de::Error>(self, value: &str) -> Result<Self::Value, E> {
                Ok(Secret::new(value))
            }
        }

        deserializer.deserialize_str(SecretVisitor)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debug_y_display_redactan() {
        let secret = Secret::new("clave-super-secreta");
        assert!(!format!("{secret:?}").contains("clave-super"));
        assert!(!format!("{secret}").contains("clave-super"));
        assert_eq!(secret.expose(), "clave-super-secreta");
    }

    #[test]
    fn se_serializa_y_compara_sin_filtrar() {
        let secret = Secret::new("abc");
        assert_eq!(serde_json::to_string(&secret).unwrap(), "\"abc\"");
        let back: Secret = serde_json::from_str("\"abc\"").unwrap();
        assert_eq!(back, secret);
        assert_ne!(back, Secret::new("abd"));
    }
}
