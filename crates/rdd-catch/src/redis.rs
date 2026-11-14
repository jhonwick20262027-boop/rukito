//! Store Redis con RESP2 escrito a mano (§10.14, RF-286).
//!
//! Un nodo por `redis://[:clave@]host:puerto[/db]`; sin clúster, Sentinel ni
//! TLS. Cada operación reintenta una vez si la conexión cae.

use std::fmt;
use std::sync::Arc;
use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::sync::Mutex;
use tokio::time::timeout;

use rdd_core::http::BoxFuture;

use crate::event::{Event, EventFilter, EventId};
use crate::secret::Secret;
use crate::store::{CatchSettings, CatchStore};

const EVENTS: &str = "rddcatch:events";
const SETTINGS: &str = "rddcatch:settings";
const SETTINGS_FIELD: &str = "default";
const IO_TIMEOUT: Duration = Duration::from_secs(5);

/// Cliente RESP2 compartible entre stores.
#[derive(Clone)]
pub struct RedisClient {
    inner: Arc<Inner>,
}

struct Inner {
    addr: String,
    password: Option<Secret>,
    username: Option<String>,
    db: Option<u32>,
    conn: Mutex<Option<Conn>>,
}

struct Conn {
    stream: TcpStream,
}

impl fmt::Debug for RedisClient {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RedisClient")
            .field("addr", &self.inner.addr)
            .field("db", &self.inner.db)
            .finish_non_exhaustive()
    }
}

impl RedisClient {
    /// Analiza el URL; la conexión se abre en la primera operación.
    pub fn connect(url: &str) -> rdd_core::Result<Self> {
        let parts = parse_url(url)?;
        Ok(Self {
            inner: Arc::new(Inner {
                addr: parts.addr,
                password: parts.password,
                username: parts.username,
                db: parts.db,
                conn: Mutex::new(None),
            }),
        })
    }

    /// `PING` para validar la conexión al arrancar.
    pub async fn ping(&self) -> rdd_core::Result<()> {
        match self.command(&["PING"]).await? {
            Reply::Simple(text) if text == "PONG" => Ok(()),
            other => Err(internal(format!(
                "respuesta inesperada de PING: {}",
                other.preview()
            ))),
        }
    }

    async fn command(&self, args: &[&str]) -> rdd_core::Result<Reply> {
        let mut guard = self.inner.conn.lock().await;
        for attempt in 0..2 {
            if guard.is_none() {
                *guard = Some(self.open().await?);
            }
            let Some(conn) = guard.as_mut() else {
                return Err(internal("conexión Redis cerrada".to_owned()));
            };
            match conn.command(args).await {
                Ok(reply) => return check(reply),
                Err(err) if attempt == 0 => {
                    tracing::warn!("redis: se reintenta tras un fallo de conexión: {err}");
                    *guard = None;
                }
                Err(err) => return Err(err),
            }
        }
        Err(internal("no se pudo hablar con Redis".to_owned()))
    }

    async fn open(&self) -> rdd_core::Result<Conn> {
        let stream = timeout(IO_TIMEOUT, TcpStream::connect(&self.inner.addr))
            .await
            .map_err(|_| internal(format!("Redis no respondió en {}", self.inner.addr)))?
            .map_err(|err| internal(format!("no se pudo conectar a Redis: {err}")))?;
        let _ = stream.set_nodelay(true);
        let mut conn = Conn { stream };
        if let Some(password) = &self.inner.password {
            let reply = match &self.inner.username {
                Some(username) => conn.command(&["AUTH", username, password.expose()]).await?,
                None => conn.command(&["AUTH", password.expose()]).await?,
            };
            check(reply)?;
        }
        if let Some(db) = self.inner.db {
            let db = db.to_string();
            check(conn.command(&["SELECT", &db]).await?)?;
        }
        Ok(conn)
    }
}

impl Conn {
    async fn command(&mut self, args: &[&str]) -> rdd_core::Result<Reply> {
        let frame = encode(args);
        timeout(IO_TIMEOUT, self.stream.write_all(&frame))
            .await
            .map_err(|_| internal("Redis no aceptó la escritura".to_owned()))?
            .map_err(|err| internal(format!("fallo al escribir en Redis: {err}")))?;
        timeout(IO_TIMEOUT, read_reply(&mut self.stream, 0))
            .await
            .map_err(|_| internal("Redis no respondió".to_owned()))?
    }
}

struct UrlParts {
    addr: String,
    password: Option<Secret>,
    username: Option<String>,
    db: Option<u32>,
}

fn parse_url(url: &str) -> rdd_core::Result<UrlParts> {
    let invalid = |detail: &str| {
        internal(format!(
            "URL de Redis inválida ({detail}): se espera redis://[:clave@]host:puerto[/db]"
        ))
    };
    let rest = url
        .strip_prefix("redis://")
        .ok_or_else(|| invalid("el esquema debe ser redis"))?;
    if url.starts_with("rediss://") {
        return Err(invalid("`rediss://` no está soportado"));
    }
    let (userinfo, hostpart) = match rest.rsplit_once('@') {
        Some((userinfo, hostpart)) => (Some(userinfo), hostpart),
        None => (None, rest),
    };
    let (password, username) = match userinfo {
        Some(userinfo) if !userinfo.is_empty() => match userinfo.split_once(':') {
            Some((username, password)) => (
                Some(Secret::new(password)),
                (!username.is_empty()).then(|| username.to_owned()),
            ),
            None => (Some(Secret::new(userinfo)), None),
        },
        _ => (None, None),
    };
    let (hostport, db) = match hostpart.split_once('/') {
        Some((hostport, db)) => {
            let db = db.trim();
            if db.is_empty() {
                (hostport, None)
            } else {
                let db = db
                    .parse::<u32>()
                    .map_err(|_| invalid("la base debe ser un número"))?;
                (hostport, Some(db))
            }
        }
        None => (hostpart, None),
    };
    let (host, port) =
        split_host_port(hostport).ok_or_else(|| invalid("host o puerto no válidos"))?;
    let addr = match host.contains(':') {
        true => format!("[{host}]:{port}"),
        false => format!("{host}:{port}"),
    };
    Ok(UrlParts {
        addr,
        password,
        username,
        db,
    })
}

fn split_host_port(hostport: &str) -> Option<(&str, u16)> {
    if let Some(rest) = hostport.strip_prefix('[') {
        let (host, tail) = rest.split_once(']')?;
        let port = tail.strip_prefix(':')?;
        return Some((host, parse_port(port)?));
    }
    match hostport.rsplit_once(':') {
        Some((host, port)) => Some((host, parse_port(port)?)),
        None => Some((hostport, 6379)),
    }
}

fn parse_port(raw: &str) -> Option<u16> {
    if raw.is_empty() || !raw.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    match raw.parse::<u16>() {
        Ok(0) | Err(_) => None,
        Ok(port) => Some(port),
    }
}

#[derive(Debug)]
enum Reply {
    Simple(String),
    Error(String),
    Integer(i64),
    Bulk(Option<String>),
    Array(Vec<Reply>),
}

impl Reply {
    fn preview(&self) -> String {
        match self {
            Self::Simple(text) | Self::Error(text) => text.chars().take(80).collect(),
            Self::Integer(value) => value.to_string(),
            Self::Bulk(Some(text)) => text.chars().take(80).collect(),
            Self::Bulk(None) => "nil".to_owned(),
            Self::Array(items) => format!("array de {}", items.len()),
        }
    }
}

fn check(reply: Reply) -> rdd_core::Result<Reply> {
    match reply {
        Reply::Error(message) => Err(internal(format!("Redis respondió: {message}"))),
        other => Ok(other),
    }
}

fn internal(detail: String) -> rdd_core::Error {
    rdd_core::Error::internal(anyhow::anyhow!(detail))
}

fn encode(args: &[&str]) -> Vec<u8> {
    let mut frame = Vec::new();
    frame.extend_from_slice(format!("*{}\r\n", args.len()).as_bytes());
    for arg in args {
        frame.extend_from_slice(format!("${}\r\n", arg.len()).as_bytes());
        frame.extend_from_slice(arg.as_bytes());
        frame.extend_from_slice(b"\r\n");
    }
    frame
}

async fn read_reply(stream: &mut TcpStream, depth: usize) -> rdd_core::Result<Reply> {
    if depth > 8 {
        return Err(internal("respuesta de Redis demasiado anidada".to_owned()));
    }
    let prefix = stream
        .read_u8()
        .await
        .map_err(|err| internal(format!("Redis cerró la conexión: {err}")))?;
    match prefix {
        b'+' => Ok(Reply::Simple(read_line(stream).await?)),
        b'-' => Ok(Reply::Error(read_line(stream).await?)),
        b':' => Ok(Reply::Integer(parse_int(&read_line(stream).await?)?)),
        b'$' => {
            let length = parse_int(&read_line(stream).await?)?;
            if length < 0 {
                return Ok(Reply::Bulk(None));
            }
            let length = usize::try_from(length)
                .map_err(|_| internal("longitud de Redis no válida".to_owned()))?;
            let mut buffer = vec![0_u8; length];
            stream
                .read_exact(&mut buffer)
                .await
                .map_err(|err| internal(format!("respuesta incompleta de Redis: {err}")))?;
            let mut crlf = [0_u8; 2];
            stream
                .read_exact(&mut crlf)
                .await
                .map_err(|err| internal(format!("respuesta incompleta de Redis: {err}")))?;
            String::from_utf8(buffer)
                .map(|text| Reply::Bulk(Some(text)))
                .map_err(|_| internal("Redis devolvió texto que no es UTF-8".to_owned()))
        }
        b'*' => {
            let count = parse_int(&read_line(stream).await?)?;
            if count < 0 {
                return Ok(Reply::Array(Vec::new()));
            }
            let count = usize::try_from(count)
                .map_err(|_| internal("longitud de Redis no válida".to_owned()))?;
            let mut items = Vec::with_capacity(count.min(1024));
            for _ in 0..count {
                items.push(Box::pin(read_reply(stream, depth + 1)).await?);
            }
            Ok(Reply::Array(items))
        }
        other => Err(internal(format!(
            "prefijo de respuesta Redis desconocido: {}",
            char::from(other)
        ))),
    }
}

async fn read_line(stream: &mut TcpStream) -> rdd_core::Result<String> {
    let mut line = Vec::new();
    loop {
        let byte = stream
            .read_u8()
            .await
            .map_err(|err| internal(format!("Redis cerró la conexión: {err}")))?;
        if byte == b'\r' {
            let mut next = [0_u8; 1];
            stream
                .read_exact(&mut next)
                .await
                .map_err(|err| internal(format!("respuesta incompleta de Redis: {err}")))?;
            break;
        }
        line.push(byte);
        if line.len() > 64 * 1024 {
            return Err(internal("línea de Redis demasiado larga".to_owned()));
        }
    }
    String::from_utf8(line).map_err(|_| internal("Redis devolvió texto que no es UTF-8".to_owned()))
}

fn parse_int(raw: &str) -> rdd_core::Result<i64> {
    raw.trim()
        .parse::<i64>()
        .map_err(|_| internal(format!("entero de Redis no válido: {raw}")))
}

/// Eventos en un ZSET y ajustes en un HASH.
pub struct RedisCatchStore {
    client: RedisClient,
}

impl RedisCatchStore {
    /// Store sobre un cliente compartible.
    pub fn new(client: RedisClient) -> rdd_core::Result<Self> {
        Ok(Self { client })
    }

    /// Valida la conexión al arrancar.
    pub async fn ping(&self) -> rdd_core::Result<()> {
        self.client.ping().await
    }

    fn parse_events(&self, reply: Reply) -> rdd_core::Result<Vec<Event>> {
        let Reply::Array(items) = reply else {
            return Err(internal("Redis no devolvió un array de eventos".to_owned()));
        };
        let mut events = Vec::with_capacity(items.len());
        for item in items {
            let Reply::Bulk(Some(text)) = item else {
                continue;
            };
            match serde_json::from_str::<Event>(&text) {
                Ok(event) => events.push(event),
                Err(err) => {
                    tracing::warn!("evento de rdd-catch ilegible en Redis: {err}");
                }
            }
        }
        Ok(events)
    }
}

impl CatchStore for RedisCatchStore {
    fn append(&self, event: Event) -> BoxFuture<'_, rdd_core::Result<()>> {
        Box::pin(async move {
            let payload = serde_json::to_string(&event)
                .map_err(|err| internal(format!("el evento no es serializable: {err}")))?;
            let score = event.timestamp.to_string();
            self.client
                .command(&["ZADD", EVENTS, &score, &payload])
                .await?;
            Ok(())
        })
    }

    fn query(&self, filter: EventFilter) -> BoxFuture<'_, rdd_core::Result<Vec<Event>>> {
        Box::pin(async move {
            let from = filter
                .from
                .map(|value| value.to_string())
                .unwrap_or_else(|| "-inf".to_owned());
            let to = filter
                .to
                .map(|value| value.to_string())
                .unwrap_or_else(|| "+inf".to_owned());
            let reply = self
                .client
                .command(&["ZRANGEBYSCORE", EVENTS, &from, &to, "REV"])
                .await?;
            let events = self.parse_events(reply)?;
            Ok(filter.apply(events))
        })
    }

    fn get(&self, id: EventId) -> BoxFuture<'_, rdd_core::Result<Option<Event>>> {
        Box::pin(async move {
            let reply = self.client.command(&["ZRANGE", EVENTS, "0", "-1"]).await?;
            Ok(self
                .parse_events(reply)?
                .into_iter()
                .find(|event| event.id == id))
        })
    }

    fn prune(&self, before_ms: i64) -> BoxFuture<'_, rdd_core::Result<u64>> {
        Box::pin(async move {
            let Some(upper) = before_ms.checked_sub(1) else {
                return Ok(0);
            };
            let upper = upper.to_string();
            let reply = self
                .client
                .command(&["ZREMRANGEBYSCORE", EVENTS, "-inf", &upper])
                .await?;
            match reply {
                Reply::Integer(count) => Ok(u64::try_from(count).unwrap_or(0)),
                other => Err(internal(format!(
                    "ZREMRANGEBYSCORE devolvió {}",
                    other.preview()
                ))),
            }
        })
    }

    fn settings(&self) -> BoxFuture<'_, rdd_core::Result<CatchSettings>> {
        Box::pin(async move {
            let reply = self
                .client
                .command(&["HGET", SETTINGS, SETTINGS_FIELD])
                .await?;
            let payload = match reply {
                Reply::Bulk(Some(payload)) => payload,
                Reply::Bulk(None) => return Ok(CatchSettings::default()),
                other => {
                    return Err(internal(format!("HGET devolvió {}", other.preview())));
                }
            };
            serde_json::from_str(&payload)
                .map_err(|err| internal(format!("los ajustes de Redis no son JSON válido: {err}")))
        })
    }

    fn set_settings(&self, settings: CatchSettings) -> BoxFuture<'_, rdd_core::Result<()>> {
        Box::pin(async move {
            let payload = serde_json::to_string(&settings)
                .map_err(|err| internal(format!("los ajustes no son serializables: {err}")))?;
            self.client
                .command(&["HSET", SETTINGS, SETTINGS_FIELD, &payload])
                .await?;
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn analiza_url_con_clave_y_base() {
        let parts = parse_url("redis://secreta@127.0.0.1:6380/3").unwrap();
        assert_eq!(parts.addr, "127.0.0.1:6380");
        assert_eq!(parts.password.as_ref().map(Secret::expose), Some("secreta"));
        assert_eq!(parts.db, Some(3));
        assert!(parts.username.is_none());
    }

    #[test]
    fn analiza_usuario_y_puerto_por_defecto() {
        let parts = parse_url("redis://usuario:clave@localhost").unwrap();
        assert_eq!(parts.addr, "localhost:6379");
        assert_eq!(parts.username.as_deref(), Some("usuario"));
        assert_eq!(parts.password.as_ref().map(Secret::expose), Some("clave"));
        assert!(parts.db.is_none());
    }

    #[test]
    fn rechaza_esquemas_y_puertos_invalidos() {
        assert!(parse_url("rediss://host:6379").is_err());
        assert!(parse_url("http://host:6379").is_err());
        assert!(parse_url("redis://host:0").is_err());
        assert!(parse_url("redis://host:abc").is_err());
        assert!(parse_url("redis://host:x").is_err());
    }

    #[test]
    fn codifica_resp2() {
        assert_eq!(encode(&["PING"]), b"*1\r\n$4\r\nPING\r\n");
        assert_eq!(encode(&["GET", "k"]), b"*2\r\n$3\r\nGET\r\n$1\r\nk\r\n");
    }
}
