//! DSN de ingesta de `rdd-catch` (§10.14, RF-280).
//!
//! Formato: `https://<clave>@<host>[:puerto]/<ruta>/<proyecto>`. `http://` solo
//! se acepta para un host local. Ni `Debug` ni `Display` repiten la clave.

use std::fmt;

use rdd_core::Error;

use crate::Secret;

/// Esquema aceptado por el DSN.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Scheme {
    Http,
    Https,
}

impl Scheme {
    fn as_str(self) -> &'static str {
        match self {
            Self::Http => "http",
            Self::Https => "https",
        }
    }
}

/// Destino de la ingesta remota.
#[derive(Clone)]
pub struct Dsn {
    scheme: Scheme,
    host: String,
    port: Option<u16>,
    prefix: String,
    project_id: String,
    public_key: Secret,
}

impl Dsn {
    /// Analiza un DSN; un texto mal formado falla sin repetir la clave.
    pub fn parse(raw: &str) -> rdd_core::Result<Self> {
        let invalid = |detail: &str| {
            Error::internal(anyhow::anyhow!(
                "DSN de rdd-catch inválido ({detail}): se espera \
                 https://<clave>@<host>[:puerto]/<ruta>/<proyecto>"
            ))
        };

        let (scheme, rest) = raw
            .split_once("://")
            .ok_or_else(|| invalid("falta el esquema"))?;
        let scheme = match scheme {
            "https" => Scheme::Https,
            "http" => Scheme::Http,
            "rediss" => return Err(invalid("`rediss://` no está soportado")),
            _ => return Err(invalid("el esquema debe ser https o http local")),
        };
        let (public_key, authority) = rest
            .split_once('@')
            .ok_or_else(|| invalid("falta la clave pública antes de `@`"))?;
        if public_key.is_empty()
            || public_key.len() > 256
            || public_key
                .chars()
                .any(|c| c.is_whitespace() || c.is_control())
        {
            return Err(invalid("la clave pública no es válida"));
        }

        let (hostport, path) = match authority.split_once('/') {
            Some((hostport, path)) => (hostport, Some(path)),
            None => (authority, None),
        };
        if hostport.is_empty() {
            return Err(invalid("falta el host"));
        }
        let (host, port) =
            split_host_port(hostport).ok_or_else(|| invalid("host o puerto no válidos"))?;
        if host.is_empty() || host.contains('@') {
            return Err(invalid("el host no es válido"));
        }
        if scheme == Scheme::Http && !is_local_host(host) {
            return Err(invalid("`http://` solo se acepta para un host local"));
        }

        let mut segments: Vec<&str> = path
            .unwrap_or_default()
            .split('/')
            .filter(|segment| !segment.is_empty())
            .collect();
        let project_id = segments.pop().ok_or_else(|| invalid("falta el proyecto"))?;
        if !valid_project_id(project_id) {
            return Err(invalid("el identificador de proyecto no es válido"));
        }
        Ok(Self {
            scheme,
            host: host.to_owned(),
            port,
            prefix: segments.join("/"),
            project_id: project_id.to_owned(),
            public_key: Secret::new(public_key),
        })
    }

    /// `https://host[:puerto]` más la ruta opcional del DSN.
    pub fn base(&self) -> String {
        let mut base = format!("{}://{}", self.scheme.as_str(), self.host);
        if let Some(port) = self.port {
            base.push(':');
            base.push_str(&port.to_string());
        }
        if !self.prefix.is_empty() {
            base.push('/');
            base.push_str(&self.prefix);
        }
        base
    }

    /// `POST {base}/api/{proyecto}/store`.
    pub fn ingest_url(&self) -> String {
        format!("{}/api/{}/store", self.base(), self.project_id)
    }

    /// Clave pública para `x-rdd-catch-auth`.
    pub fn public_key(&self) -> &str {
        self.public_key.expose()
    }

    /// Proyecto del DSN.
    pub fn project_id(&self) -> &str {
        &self.project_id
    }

    /// Host del DSN.
    pub fn host(&self) -> &str {
        &self.host
    }

    /// Puerto explícito, si lo hay.
    pub fn port(&self) -> Option<u16> {
        self.port
    }

    /// Ruta base sin barras en los extremos; puede estar vacía.
    pub fn path_prefix(&self) -> &str {
        &self.prefix
    }
}

impl fmt::Debug for Dsn {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Dsn")
            .field("scheme", &self.scheme.as_str())
            .field("host", &self.host)
            .field("port", &self.port)
            .field("path_prefix", &self.prefix)
            .field("project_id", &self.project_id)
            .field("public_key", &self.public_key)
            .finish()
    }
}

impl fmt::Display for Dsn {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}://<redactado>@{}/{}",
            self.scheme.as_str(),
            host_port(self),
            self.project_id
        )
    }
}

fn host_port(dsn: &Dsn) -> String {
    match dsn.port {
        Some(port) => format!("{}:{}", dsn.host, port),
        None => dsn.host.clone(),
    }
}

fn split_host_port(hostport: &str) -> Option<(&str, Option<u16>)> {
    if let Some(rest) = hostport.strip_prefix('[') {
        let (host, tail) = rest.split_once(']')?;
        let port = match tail.strip_prefix(':') {
            Some(port) => Some(valid_port(port)?),
            None if tail.is_empty() => None,
            None => return None,
        };
        return Some((host, port));
    }
    match hostport.rsplit_once(':') {
        Some((host, port)) => Some((host, Some(valid_port(port)?))),
        None => Some((hostport, None)),
    }
}

fn valid_port(raw: &str) -> Option<u16> {
    if raw.is_empty() || !raw.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    match raw.parse::<u16>() {
        Ok(0) | Err(_) => None,
        Ok(port) => Some(port),
    }
}

fn is_local_host(host: &str) -> bool {
    matches!(host, "localhost" | "127.0.0.1" | "::1")
}

fn valid_project_id(project_id: &str) -> bool {
    !project_id.is_empty()
        && project_id.len() <= 64
        && project_id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn acepta_host_puerto_ruta_y_proyecto() {
        let dsn = Dsn::parse("https://clave@errores.example.com/rdd/42").unwrap();
        assert_eq!(dsn.host(), "errores.example.com");
        assert_eq!(dsn.port(), None);
        assert_eq!(dsn.path_prefix(), "rdd");
        assert_eq!(dsn.project_id(), "42");
        assert_eq!(dsn.base(), "https://errores.example.com/rdd");
        assert_eq!(
            dsn.ingest_url(),
            "https://errores.example.com/rdd/api/42/store"
        );
    }

    #[test]
    fn acepta_puerto_y_sin_ruta() {
        let dsn = Dsn::parse("https://k@127.0.0.1:8443/7").unwrap();
        assert_eq!(dsn.port(), Some(8443));
        assert_eq!(dsn.base(), "https://127.0.0.1:8443");
        assert_eq!(dsn.ingest_url(), "https://127.0.0.1:8443/api/7/store");
    }

    #[test]
    fn http_solo_para_local() {
        assert!(Dsn::parse("http://k@localhost:9000/core/1").is_ok());
        assert!(Dsn::parse("http://k@127.0.0.1/1").is_ok());
        assert!(Dsn::parse("http://k@[::1]:9000/1").is_ok());
        assert!(Dsn::parse("http://k@errores.example.com/1").is_err());
    }

    #[test]
    fn rechaza_mal_formados_sin_repetir_la_clave() {
        for raw in [
            "clave@host/1",
            "https://host/1",
            "https://clave@/1",
            "https://clave@host/",
            "https://clave@host/proyecto con espacio",
            "rediss://clave@host/1",
            "ftp://clave@host/1",
            "https://clave@host:0/1",
            "https://clave@host:99999/1",
        ] {
            let err = Dsn::parse(raw).unwrap_err().to_string();
            assert!(!err.contains("clave@host"), "{raw}: {err}");
            assert!(!err.contains(raw), "{raw}: {err}");
        }
    }

    #[test]
    fn debug_y_display_no_muestran_la_clave() {
        let dsn = Dsn::parse("https://super-secreta@host/1").unwrap();
        assert!(!format!("{dsn:?}").contains("super-secreta"));
        assert!(!format!("{dsn}").contains("super-secreta"));
        assert!(format!("{dsn}").contains("host"));
    }
}
