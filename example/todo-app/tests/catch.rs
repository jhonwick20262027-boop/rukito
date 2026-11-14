//! K-10 (§26.14): `--catch` sobre el binario real con SQLite.
//!
//! Prepara un archivo SQLite temporal con las migraciones del demo y arranca
//! `todo-app --catch --openapi`. Recorre autorización del dashboard, captura de
//! un 500, detalle con stack y breadcrumbs, overview, webhook firmado e ingesta
//! por DSN. Al final reinicia sobre el mismo archivo: la incidencia sigue ahí,
//! así que el store es SQL y no memoria.

use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

use bytes::Bytes;
use hmac::{Hmac, Mac};
use http::{HeaderMap, Method, StatusCode};
use http_body_util::{BodyExt, Full};
use hyper_util::rt::TokioIo;
use sha2::Sha256;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::process::{Child, Command};
use tokio::time::timeout;

const WAIT: Duration = Duration::from_secs(20);
const POLL: Duration = Duration::from_millis(150);
const POLLS: usize = 40;
const SECRET: &str = "secreto-de-prueba-lo-bastante-largo-para-hs256";
const PASSWORD: &str = "contrasena-de-prueba";
const ADMIN: &str = "admin@example.com";
const USER: &str = "user@example.com";
const PUBLIC_KEY: &str = "clave-k10";
const PROJECT: &str = "proyecto-k10";
const HOOK_SECRET: &str = "secreto-del-webhook-k10";

const MIGRATIONS: &[&str] = &[
    include_str!("../migrations/0001_tasks.sql"),
    include_str!("../migrations/0002_users.sql"),
    include_str!("../migrations/0004_catch.sql"),
];

struct Demo {
    child: Child,
    addr: SocketAddr,
}

impl Demo {
    async fn start(db: &Path, args: &[&str]) -> Self {
        let port = free_port().await;
        let child = command(db, args, port)
            .stdout(Stdio::null())
            .stderr(Stdio::inherit())
            .kill_on_drop(true)
            .spawn()
            .expect("no arrancó todo-app");
        let addr = SocketAddr::from(([127, 0, 0, 1], port));

        timeout(WAIT, async {
            loop {
                if TcpStream::connect(addr).await.is_ok() {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        })
        .await
        .expect("el demo no abrió el puerto a tiempo");

        Self { child, addr }
    }

    async fn send(
        &self,
        method: Method,
        uri: &str,
        headers: &[(&str, &str)],
        body: Bytes,
    ) -> (StatusCode, HeaderMap, Bytes) {
        let stream = TcpStream::connect(self.addr).await.expect("sin conexión");
        let (mut sender, conn) = hyper::client::conn::http1::handshake(TokioIo::new(stream))
            .await
            .expect("handshake");
        tokio::spawn(async move {
            let _ = conn.await;
        });
        let mut request = http::Request::builder().method(method).uri(uri);
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        let request = request.body(Full::new(body)).expect("petición");
        let resp = sender.send_request(request).await.expect("sin respuesta");
        let (parts, body) = resp.into_parts();
        let body = timeout(WAIT, body.collect())
            .await
            .expect("la respuesta no terminó")
            .expect("cuerpo ilegible")
            .to_bytes();
        (parts.status, parts.headers, body)
    }

    /// Registra y autentica una cuenta; devuelve su JWT.
    async fn token(&self, email: &str) -> String {
        let credentials = format!(r#"{{"email":"{email}","password":"{PASSWORD}"}}"#);
        let headers = [("content-type", "application/json")];

        let (status, _, _) = self
            .send(
                Method::POST,
                "/auth/register",
                &headers,
                Bytes::from(credentials.clone()),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "registro de {email}");

        let (status, _, body) = self
            .send(
                Method::POST,
                "/auth/login",
                &headers,
                Bytes::from(credentials),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "login de {email}");
        let json: serde_json::Value = serde_json::from_slice(&body).expect("login en JSON");
        json["access_token"]
            .as_str()
            .expect("el login devuelve un JWT")
            .to_owned()
    }

    async fn stop(mut self) {
        let _ = self.child.kill().await;
        let _ = self.child.wait().await;
    }
}

fn command(db: &Path, args: &[&str], port: u16) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_todo-app"));
    command
        .args(args)
        .env("DATABASE_URL", sqlite_url(db))
        .env("JWT_SECRET", SECRET)
        .env("HOST", "127.0.0.1")
        .env("PORT", port.to_string())
        .env("ADMIN_EMAIL", ADMIN)
        // Vacías: `dotenvy` no pisa una variable ya definida y `env_opt` trata
        // el vacío como ausente, así que el store es SQL y la ingesta usa la
        // clave pública del demo (RF-288).
        .env("REDIS_URL", "")
        .env("RDD_CATCH_DSN", "")
        .env("RDD_CATCH_PUBLIC_KEY", PUBLIC_KEY)
        .env("RDD_CATCH_PROJECT", PROJECT)
        .env_remove("RDD_MEMORY");
    command
}

fn sqlite_url(db: &Path) -> String {
    format!("sqlite://{}", db.to_string_lossy().replace('\\', "/"))
}

async fn free_port() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    listener.local_addr().unwrap().port()
}

/// Crea el archivo SQLite y aplica las migraciones pedidas del demo.
async fn prepare_db(db: &Path, migrations: &[&'static str]) {
    let options = SqliteConnectOptions::new()
        .filename(db)
        .create_if_missing(true);
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(options)
        .await
        .expect("no se pudo crear la base temporal");
    for &sql in migrations {
        sqlx::raw_sql(sql)
            .execute(&pool)
            .await
            .expect("migración del demo");
    }
    pool.close().await;
}

fn json(body: &Bytes) -> serde_json::Value {
    serde_json::from_slice(body).expect("el cuerpo debe ser JSON")
}

async fn issues(demo: &Demo, auth: &str) -> serde_json::Value {
    let (status, _, body) = demo
        .send(
            Method::GET,
            "/rdd-catch/api/issues",
            &[("authorization", auth)],
            Bytes::new(),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "listado de incidencias");
    json(&body)
}

/// La captura entrega en segundo plano (RF-282), así que se sondea el listado.
async fn wait_total(demo: &Demo, auth: &str, expected: u64) -> serde_json::Value {
    for _ in 0..POLLS {
        let body = issues(demo, auth).await;
        if body["total"].as_u64().unwrap_or(0) >= expected {
            return body;
        }
        tokio::time::sleep(POLL).await;
    }
    panic!("el dashboard no llegó a {expected} incidencias");
}

/// Acepta una entrega del webhook y devuelve cabeceras y cuerpo.
async fn receive_hook(listener: TcpListener) -> (BTreeMap<String, String>, Vec<u8>) {
    let (mut socket, _) = listener.accept().await.expect("sin conexión del webhook");
    let mut buffer = Vec::new();
    let mut chunk = [0_u8; 2048];

    let header_end = loop {
        let read = socket.read(&mut chunk).await.expect("lectura del webhook");
        assert!(read > 0, "el webhook cerró antes de las cabeceras");
        buffer.extend_from_slice(&chunk[..read]);
        if let Some(index) = buffer.windows(4).position(|window| window == b"\r\n\r\n") {
            break index + 4;
        }
    };

    let head = String::from_utf8_lossy(&buffer[..header_end]).into_owned();
    let mut headers = BTreeMap::new();
    for line in head.lines().skip(1) {
        if let Some((name, value)) = line.split_once(':') {
            headers.insert(name.trim().to_ascii_lowercase(), value.trim().to_owned());
        }
    }

    let length = headers
        .get("content-length")
        .and_then(|value| value.parse::<usize>().ok())
        .unwrap_or(0);
    while buffer.len() < header_end + length {
        let read = socket.read(&mut chunk).await.expect("lectura del cuerpo");
        if read == 0 {
            break;
        }
        buffer.extend_from_slice(&chunk[..read]);
    }
    let body = buffer[header_end..header_end + length].to_vec();

    socket
        .write_all(b"HTTP/1.1 200 OK\r\ncontent-length: 0\r\nconnection: close\r\n\r\n")
        .await
        .expect("respuesta del webhook");
    socket.flush().await.ok();

    (headers, body)
}

#[tokio::test]
async fn k10_dashboard_captura_webhook_e_ingesta_sobre_sqlite() {
    let dir = tempfile::tempdir().expect("directorio temporal");
    let db = dir.path().join("todo-app.db");
    prepare_db(&db, MIGRATIONS).await;

    let demo = Demo::start(&db, &["--catch", "--openapi"]).await;
    let admin = demo.token(ADMIN).await;
    let user = demo.token(USER).await;
    let admin_auth = format!("Bearer {admin}");
    let user_auth = format!("Bearer {user}");

    // Sin sesión el dashboard responde 401; un usuario autenticado, 403 (RF-288).
    let (status, _, _) = demo
        .send(Method::GET, "/rdd-catch", &[], Bytes::new())
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _, _) = demo
        .send(
            Method::GET,
            "/rdd-catch",
            &[("authorization", &user_auth)],
            Bytes::new(),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // El admin recibe el HTML con la app embebida y la ruta ya sustituida.
    let (status, headers, body) = demo
        .send(
            Method::GET,
            "/rdd-catch",
            &[("authorization", &admin_auth)],
            Bytes::new(),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        headers
            .get("content-type")
            .and_then(|value| value.to_str().ok())
            .is_some_and(|value| value.starts_with("text/html")),
        "el dashboard debe ser HTML"
    );
    let html = String::from_utf8(body.to_vec()).expect("el dashboard es UTF-8");
    assert!(html.contains("<title>rdd · catch</title>"));
    assert!(html.contains("/rdd-catch"));
    assert!(
        !html.contains("__RDD_CATCH_PATH__"),
        "la ruta quedó sin sustituir"
    );
    assert!(
        !html.contains("src=\"http"),
        "script externo en el dashboard"
    );
    assert!(
        !html.contains("href=\"http"),
        "enlace externo en el dashboard"
    );

    // `POST /catch-demo/fail` es 500 y el evento aparece en el dashboard.
    let (status, _, body) = demo
        .send(
            Method::POST,
            "/catch-demo/fail",
            &[("authorization", &user_auth)],
            Bytes::new(),
        )
        .await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(json(&body)["status"], 500);

    let list = wait_total(&demo, &admin_auth, 1).await;
    assert_eq!(list["total"], 1);
    let issue = list["issues"]
        .as_array()
        .expect("incidencias")
        .iter()
        .find(|issue| {
            issue["message"]
                .as_str()
                .is_some_and(|message| message.contains("fallo de demostración"))
        })
        .expect("la incidencia del 500")
        .clone();
    let fingerprint = issue["fingerprint"]
        .as_str()
        .expect("la incidencia trae huella")
        .to_owned();
    assert_eq!(issue["level"], "error");
    assert_eq!(issue["count"], 1);

    // El detalle trae el evento con excepción, stack y breadcrumbs.
    let detail_uri = format!("/rdd-catch/api/issues/{fingerprint}");
    let (status, _, body) = demo
        .send(
            Method::GET,
            &detail_uri,
            &[("authorization", &admin_auth)],
            Bytes::new(),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let detail = json(&body);
    assert_eq!(detail["issue"]["fingerprint"], fingerprint.as_str());
    let event = detail["events"]
        .as_array()
        .expect("eventos del detalle")
        .iter()
        .find(|event| {
            event["message"]
                .as_str()
                .is_some_and(|message| message.contains("fallo de demostración"))
        })
        .expect("el evento del 500");
    let exception = &event["exception"];
    assert_eq!(exception["kind"], "Error");
    assert!(
        exception["value"]
            .as_str()
            .expect("valor de la excepción")
            .contains("fallo de demostración")
    );
    assert!(exception["frames"].is_array(), "el evento trae stack");
    assert!(
        event["breadcrumbs"]
            .as_array()
            .expect("breadcrumbs")
            .iter()
            .any(|crumb| crumb["message"]
                .as_str()
                .is_some_and(|message| message.contains("POST /catch-demo/fail"))),
        "falta la breadcrumb de la petición"
    );

    let (status, _, body) = demo
        .send(
            Method::GET,
            "/rdd-catch/api/overview?range=24h",
            &[("authorization", &admin_auth)],
            Bytes::new(),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let overview = json(&body);
    assert_eq!(overview["totals"]["events"], 1);
    assert_eq!(overview["totals"]["issues"], 1);

    // Webhook: se configura, se prueba desde el dashboard y se verifica la
    // firma HMAC-SHA256 por cuenta propia.
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("listener del webhook");
    let hook_addr = listener.local_addr().unwrap();
    let hook = tokio::spawn(receive_hook(listener));
    let hook_url = format!("http://{hook_addr}/hook");

    let settings = serde_json::json!({
        "webhooks": [{ "url": hook_url, "secret": HOOK_SECRET, "min_level": "error" }]
    });
    let (status, _, body) = demo
        .send(
            Method::PUT,
            "/rdd-catch/api/settings",
            &[
                ("authorization", &admin_auth),
                ("content-type", "application/json"),
            ],
            Bytes::from(serde_json::to_vec(&settings).unwrap()),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "guardar ajustes");
    let saved = json(&body);
    let webhook_id = saved["webhooks"][0]["id"]
        .as_str()
        .expect("id del webhook")
        .to_owned();
    assert_eq!(saved["webhooks"][0]["has_secret"], true);

    let test_body = serde_json::json!({ "id": webhook_id });
    let (status, _, body) = demo
        .send(
            Method::POST,
            "/rdd-catch/api/settings/webhooks/test",
            &[
                ("authorization", &admin_auth),
                ("content-type", "application/json"),
            ],
            Bytes::from(serde_json::to_vec(&test_body).unwrap()),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "prueba del webhook");
    assert_eq!(json(&body)["sent"], true);

    let (headers, received) = timeout(WAIT, hook)
        .await
        .expect("el webhook no llegó")
        .expect("listener del webhook");
    assert!(headers.contains_key("x-rdd-catch-event"));
    let signature = headers
        .get("x-rdd-catch-signature")
        .expect("firma del webhook")
        .clone();
    assert!(signature.starts_with("sha256="));
    let mut mac = Hmac::<Sha256>::new_from_slice(HOOK_SECRET.as_bytes()).expect("HMAC-SHA256");
    mac.update(&received);
    assert_eq!(
        signature.trim_start_matches("sha256="),
        hex::encode(mac.finalize().into_bytes()),
        "la firma no coincide con el cuerpo"
    );
    assert_eq!(
        json(&Bytes::from(received))["message"],
        "evento de prueba de rdd-catch"
    );

    // Ingesta por DSN: 401 sin credencial o con proyecto ajeno, 200 con los del demo.
    let event = serde_json::json!({
        "id": "00000000-0000-0000-0000-000000000000",
        "timestamp": 0,
        "level": "error",
        "message": "evento remoto de ingesta",
        "exception": null,
        "tags": { "origen": "k10" },
        "extra": {},
        "breadcrumbs": [],
        "user": null,
        "request": null,
        "environment": "pruebas",
        "release": null,
        "server_name": null,
        "handled": true,
        "fingerprint": ""
    });
    let payload = Bytes::from(serde_json::to_vec(&event).unwrap());
    let ingest_uri = format!("/rdd-catch/api/{PROJECT}/store");
    let ingest_auth = format!("RddCatch key={PUBLIC_KEY}");

    let (status, _, _) = demo
        .send(Method::POST, &ingest_uri, &[], payload.clone())
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "ingesta sin credencial");
    let (status, _, _) = demo
        .send(
            Method::POST,
            &ingest_uri,
            &[("x-rdd-catch-auth", "RddCatch key=ajena")],
            payload.clone(),
        )
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "ingesta con clave ajena");
    let (status, _, _) = demo
        .send(
            Method::POST,
            "/rdd-catch/api/otro/store",
            &[("x-rdd-catch-auth", &ingest_auth)],
            payload.clone(),
        )
        .await;
    assert_eq!(
        status,
        StatusCode::UNAUTHORIZED,
        "ingesta con proyecto ajeno"
    );
    let (status, _, body) = demo
        .send(
            Method::POST,
            &ingest_uri,
            &[("x-rdd-catch-auth", &ingest_auth)],
            payload,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "ingesta aceptada");
    let ingested = json(&body)["id"]
        .as_str()
        .expect("id del evento")
        .to_owned();
    assert_eq!(ingested.len(), 36, "el servidor completa el id");

    let list = wait_total(&demo, &admin_auth, 2).await;
    assert_eq!(list["total"], 2);

    // Reinicio sobre el mismo archivo: el store SQL conserva las incidencias (RF-119).
    demo.stop().await;
    let demo = Demo::start(&db, &["--catch", "--openapi"]).await;
    let list = issues(&demo, &admin_auth).await;
    assert!(
        list["total"].as_u64().unwrap_or(0) >= 2,
        "la incidencia no sobrevivió al reinicio"
    );
    assert!(
        list["issues"]
            .as_array()
            .expect("incidencias tras el reinicio")
            .iter()
            .any(|issue| issue["fingerprint"].as_str() == Some(fingerprint.as_str())),
        "la huella del 500 no sobrevivió al reinicio"
    );
    let (status, _, _) = demo
        .send(
            Method::GET,
            &detail_uri,
            &[("authorization", &admin_auth)],
            Bytes::new(),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "detalle tras el reinicio");

    demo.stop().await;
}

#[tokio::test]
async fn k10_sin_catch_las_rutas_no_existen() {
    let dir = tempfile::tempdir().expect("directorio temporal");
    let db = dir.path().join("todo-app.db");
    prepare_db(&db, MIGRATIONS).await;

    let demo = Demo::start(&db, &["--openapi"]).await;
    let user = demo.token(USER).await;
    let auth = format!("Bearer {user}");

    let (status, _, _) = demo
        .send(
            Method::GET,
            "/rdd-catch",
            &[("authorization", &auth)],
            Bytes::new(),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _, _) = demo
        .send(
            Method::POST,
            "/catch-demo/fail",
            &[("authorization", &auth)],
            Bytes::new(),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    demo.stop().await;
}

#[tokio::test]
async fn k10_sin_migracion_0004_falla_al_arrancar() {
    let dir = tempfile::tempdir().expect("directorio temporal");
    let db = dir.path().join("todo-app.db");
    prepare_db(&db, &MIGRATIONS[..2]).await;

    let port = free_port().await;
    let output = timeout(
        WAIT,
        command(&db, &["--catch"], port)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .output(),
    )
    .await
    .expect("el arranque sin 0004 no terminó")
    .expect("no se pudo ejecutar todo-app");

    assert!(
        !output.status.success(),
        "arrancó con una base sin rdd_catch_events"
    );
    let logs = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        logs.contains("0004_catch.sql"),
        "el error no nombra la migración: {logs}"
    );
}
