//! Dashboard y API JSON de `rdd-catch` (§10.14, RF-288).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use bytes::Bytes;
use rdd_core::Error;
use rdd_core::http::response::{error_response_for, json_response, problem_response};
use rdd_core::http::{
    HeaderName, HeaderValue, Method, Request, Response, StatusCode, header, normalize_path,
};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::event::{Event, EventFilter, EventId, Level, now_ms};
use crate::secret::Secret;
use crate::store::{CatchSettings, CatchStore, Webhook};

/// HTML compilado por `crates/rdd-catch/ui`; no editar a mano (ADR-35).
const DASHBOARD: &str = include_str!("dashboard.html");

/// Marcador que el servidor sustituye por la ruta de montaje real.
const PATH_TOKEN: &str = "__RDD_CATCH_PATH__";

const CONTENT_SECURITY_POLICY: &str = "default-src 'none'; script-src 'unsafe-inline'; \
     style-src 'unsafe-inline'; img-src data:; connect-src 'self'";

type Authorize = dyn Fn(&Request) -> rdd_core::Result<()> + Send + Sync;

/// Configuración del dashboard.
pub struct CatchHttpConfig {
    path: String,
    ui: bool,
    public: bool,
    retention_hours: u32,
    authorize: Option<Arc<Authorize>>,
    ingest_key: Option<(String, String)>,
}

impl CatchHttpConfig {
    /// Ruta `/rdd-catch`, UI activa, API cerrada y retención de 720 horas.
    pub fn new() -> Self {
        Self {
            path: "/rdd-catch".to_owned(),
            ui: true,
            public: false,
            retention_hours: 720,
            authorize: None,
            ingest_key: None,
        }
    }

    /// Ruta donde se monta el dashboard.
    pub fn path(mut self, path: impl Into<String>) -> Self {
        self.path = path.into();
        self
    }

    /// Sirve o no el HTML; la API funciona igual.
    pub fn ui(mut self, ui: bool) -> Self {
        self.ui = ui;
        self
    }

    /// Abre el HTML y la API sin `authorize`.
    pub fn public(mut self, public: bool) -> Self {
        self.public = public;
        self
    }

    /// Retención por defecto mientras no se guarden ajustes.
    pub fn retention_hours(mut self, hours: u32) -> Self {
        self.retention_hours = hours;
        self
    }

    /// Se ejecuta después de los globales; `Err` se responde como Problem Details.
    pub fn authorize<F>(mut self, f: F) -> Self
    where
        F: Fn(&Request) -> rdd_core::Result<()> + Send + Sync + 'static,
    {
        self.authorize = Some(Arc::new(f));
        self
    }

    /// Credenciales de ingesta cuando no hay DSN en el hub.
    pub fn ingest_key(
        mut self,
        public_key: impl Into<String>,
        project_id: impl Into<String>,
    ) -> Self {
        self.ingest_key = Some((public_key.into(), project_id.into()));
        self
    }

    /// Ruta normalizada.
    pub fn path_value(&self) -> &str {
        &self.path
    }

    /// Cierto si sirve el HTML.
    pub fn serves_ui(&self) -> bool {
        self.ui
    }

    /// Cierto si no exige `authorize`.
    pub fn is_public(&self) -> bool {
        self.public
    }

    /// Retención configurada.
    pub fn retention_hours_value(&self) -> u32 {
        self.retention_hours
    }
}

impl Default for CatchHttpConfig {
    fn default() -> Self {
        Self::new()
    }
}

/// Dashboard y API sobre un [`CatchStore`].
pub struct CatchHttp {
    store: Arc<dyn CatchStore>,
    base: String,
    config: CatchHttpConfig,
    ingest: Option<(Arc<str>, Arc<str>)>,
}

impl CatchHttp {
    /// Construye el manejador; la ingesta usa el DSN del hub si no hay clave propia.
    pub fn new(store: Arc<dyn CatchStore>, config: CatchHttpConfig) -> Self {
        let base = normalize_path(&config.path);
        let ingest = config
            .ingest_key
            .as_ref()
            .map(|(key, project)| {
                (
                    Arc::<str>::from(key.as_str()),
                    Arc::<str>::from(project.as_str()),
                )
            })
            .or_else(|| {
                crate::hub()
                    .and_then(|hub| hub.config().dsn_value())
                    .map(|dsn| {
                        (
                            Arc::<str>::from(dsn.public_key()),
                            Arc::<str>::from(dsn.project_id()),
                        )
                    })
            });
        Self {
            store,
            base,
            config,
            ingest,
        }
    }

    /// Configuración efectiva.
    pub fn config(&self) -> &CatchHttpConfig {
        &self.config
    }

    /// Store consultado por el dashboard.
    pub fn store(&self) -> &Arc<dyn CatchStore> {
        &self.store
    }

    /// Responde una petición ya preparada por la plataforma (RP-034).
    pub async fn handle(&self, req: Request) -> Response {
        let instance = normalize_path(req.uri().path());
        let Some(segments) = self.relative(&instance) else {
            return not_found(&instance);
        };
        let method = req.method().clone();

        if let ["api", project, "store"] = segments.as_slice() {
            return if method == Method::POST {
                self.ingest(&req, project, &instance).await
            } else {
                method_not_allowed(&instance, &[Method::POST])
            };
        }

        if let Some(response) = self.authorized(&req, &instance) {
            return response;
        }

        let allow_only = |allowed: &[Method]| {
            if allowed.contains(&method) {
                None
            } else {
                Some(method_not_allowed(&instance, allowed))
            }
        };

        match segments.as_slice() {
            [] => {
                if !self.config.ui {
                    return not_found(&instance);
                }
                match allow_only(&[Method::GET]) {
                    Some(response) => response,
                    None => self.serve_ui(),
                }
            }
            ["api", "overview"] => match allow_only(&[Method::GET]) {
                Some(response) => response,
                None => self.overview(&req).await,
            },
            ["api", "issues"] => match allow_only(&[Method::GET]) {
                Some(response) => response,
                None => self.issues(&req).await,
            },
            ["api", "issues", fingerprint] => match allow_only(&[Method::GET]) {
                Some(response) => response,
                None => self.issue(fingerprint, &instance).await,
            },
            ["api", "events", id] => match allow_only(&[Method::GET]) {
                Some(response) => response,
                None => self.event(id, &instance).await,
            },
            ["api", "settings"] => match method {
                Method::GET => self.get_settings(&instance).await,
                Method::PUT => self.put_settings(&req, &instance).await,
                _ => method_not_allowed(&instance, &[Method::GET, Method::PUT]),
            },
            ["api", "settings", "webhooks", "test"] => match allow_only(&[Method::POST]) {
                Some(response) => response,
                None => self.test_webhook(&req, &instance).await,
            },
            _ => not_found(&instance),
        }
    }

    fn relative<'a>(&self, instance: &'a str) -> Option<Vec<&'a str>> {
        if self.base == "/" {
            return None;
        }
        let rest = instance.strip_prefix(self.base.as_str())?;
        if !rest.is_empty() && !rest.starts_with('/') {
            return None;
        }
        let rest = rest.trim_start_matches('/');
        if rest.is_empty() {
            Some(Vec::new())
        } else {
            Some(rest.split('/').collect())
        }
    }

    fn authorized(&self, req: &Request, instance: &str) -> Option<Response> {
        if self.config.public {
            return None;
        }
        let Some(authorize) = &self.config.authorize else {
            return Some(error_response_for(&Error::Unauthorized, instance));
        };
        authorize(req)
            .err()
            .map(|err| error_response_for(&err, instance))
    }

    fn serve_ui(&self) -> Response {
        let html = DASHBOARD.replace(PATH_TOKEN, &js_string(&self.base));
        let mut resp = Response::new(Bytes::from(html));
        resp.headers_mut().insert(
            header::CONTENT_TYPE,
            HeaderValue::from_static("text/html; charset=utf-8"),
        );
        resp.headers_mut()
            .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
        resp.headers_mut().insert(
            HeaderName::from_static("content-security-policy"),
            HeaderValue::from_static(CONTENT_SECURITY_POLICY),
        );
        resp.headers_mut().insert(
            HeaderName::from_static("x-content-type-options"),
            HeaderValue::from_static("nosniff"),
        );
        resp
    }

    async fn ingest(&self, req: &Request, project: &str, instance: &str) -> Response {
        let Some((key, expected_project)) = &self.ingest else {
            return unauthorized(
                instance,
                "la ingesta no está configurada: define un DSN o `CatchHttpConfig::ingest_key`",
            );
        };
        let header = req
            .headers()
            .get("x-rdd-catch-auth")
            .and_then(|value| value.to_str().ok())
            .unwrap_or_default();
        let expected = format!("RddCatch key={key}");
        let header_ok = crate::constant_time_eq(header.as_bytes(), expected.as_bytes());
        let project_ok = crate::constant_time_eq(project.as_bytes(), expected_project.as_bytes());
        if !(header_ok && project_ok) {
            return unauthorized(instance, "credenciales de ingesta no válidas");
        }

        let event = match json_body::<Event>(req) {
            Ok(event) => normalize_event(event),
            Err(detail) => return bad_request(instance, &detail),
        };
        let id = event.id;
        match self.store.append(event).await {
            Ok(()) => {
                let body = serde_json::json!({ "id": id.to_string() });
                json_response(StatusCode::OK, &body)
            }
            Err(err) => error_response_for(&err, instance),
        }
    }

    async fn overview(&self, req: &Request) -> Response {
        let instance = normalize_path(req.uri().path());
        let range = match parse_range(req) {
            Ok(range) => range,
            Err(detail) => return bad_request(&instance, &detail),
        };
        let filter = match base_filter(req, &range) {
            Ok(filter) => filter,
            Err(detail) => return bad_request(&instance, &detail),
        };
        let events = match self.store.query(filter).await {
            Ok(events) => events,
            Err(err) => return error_response_for(&err, &instance),
        };

        let totals = Totals::from_events(&events);
        let groups = group_events(&events);
        let mut issues: Vec<Group> = groups.into_values().collect();
        issues.sort_by(|a, b| {
            b.count
                .cmp(&a.count)
                .then_with(|| b.last_seen.cmp(&a.last_seen))
        });

        let mut levels = BTreeMap::new();
        for (name, level) in [
            ("fatal", Level::Fatal),
            ("error", Level::Error),
            ("warning", Level::Warning),
            ("info", Level::Info),
            ("debug", Level::Debug),
        ] {
            let count = events.iter().filter(|event| event.level == level).count();
            levels.insert(name.to_owned(), count as u64);
        }

        let mut tags: BTreeMap<String, u64> = BTreeMap::new();
        let mut environments: BTreeMap<String, u64> = BTreeMap::new();
        let mut releases: BTreeMap<String, u64> = BTreeMap::new();
        let mut culprits: BTreeMap<String, u64> = BTreeMap::new();
        for event in &events {
            for key in event.tags.keys() {
                *tags.entry(key.clone()).or_default() += 1;
            }
            if let Some(environment) = event.environment.as_ref().filter(|value| !value.is_empty())
            {
                *environments.entry(environment.clone()).or_default() += 1;
            }
            if let Some(release) = event.release.as_ref().filter(|value| !value.is_empty()) {
                *releases.entry(release.clone()).or_default() += 1;
            }
            if let Some(culprit) = culprit(event) {
                *culprits.entry(culprit).or_default() += 1;
            }
        }
        let mut culprits: Vec<Culprit> = culprits
            .into_iter()
            .map(|(culprit, count)| Culprit { culprit, count })
            .collect();
        culprits.sort_by(|a, b| {
            b.count
                .cmp(&a.count)
                .then_with(|| a.culprit.cmp(&b.culprit))
        });
        culprits.truncate(10);

        let response = Overview {
            range: RangeInfo {
                from: range.from,
                to: range.to,
                interval_ms: range.interval_ms,
            },
            totals,
            series: series(&events, &range),
            levels,
            top_issues: issues.iter().take(10).map(summary).collect(),
            issue_total: issues.len() as u64,
            tags,
            environments,
            releases,
            culprits,
        };
        json_response(StatusCode::OK, &response)
    }

    async fn issues(&self, req: &Request) -> Response {
        let instance = normalize_path(req.uri().path());
        let range = match parse_range(req) {
            Ok(range) => range,
            Err(detail) => return bad_request(&instance, &detail),
        };
        let filter = match base_filter(req, &range) {
            Ok(filter) => filter,
            Err(detail) => return bad_request(&instance, &detail),
        };
        let (limit, offset) = match page(req) {
            Ok(page) => page,
            Err(detail) => return bad_request(&instance, &detail),
        };
        let events = match self.store.query(filter).await {
            Ok(events) => events,
            Err(err) => return error_response_for(&err, &instance),
        };
        let mut issues: Vec<Group> = group_events(&events).into_values().collect();
        issues.sort_by(|a, b| {
            b.last_seen
                .cmp(&a.last_seen)
                .then_with(|| a.fingerprint.cmp(&b.fingerprint))
        });
        let total = issues.len();
        let page: Vec<IssueSummary> = issues
            .iter()
            .skip(offset)
            .take(limit)
            .map(summary)
            .collect();
        json_response(
            StatusCode::OK,
            &Issues {
                total,
                issues: page,
            },
        )
    }

    async fn issue(&self, fingerprint: &str, instance: &str) -> Response {
        let events = match self.store.query(EventFilter::default()).await {
            Ok(events) => events,
            Err(err) => return error_response_for(&err, instance),
        };
        let matching: Vec<Event> = events
            .into_iter()
            .filter(|event| event.fingerprint == fingerprint)
            .collect();
        let Some(first) = matching.first() else {
            return not_found(instance);
        };
        let group = Group::from_event(first);
        let mut group = group;
        for event in &matching[1..] {
            group.absorb(event);
        }
        let events: Vec<Event> = matching.into_iter().take(200).collect();
        json_response(
            StatusCode::OK,
            &IssueDetail {
                issue: summary(&group),
                events,
            },
        )
    }

    async fn event(&self, raw: &str, instance: &str) -> Response {
        let Some(id) = EventId::parse(raw) else {
            return not_found(instance);
        };
        match self.store.get(id).await {
            Ok(Some(event)) => json_response(StatusCode::OK, &event),
            Ok(None) => not_found(instance),
            Err(err) => error_response_for(&err, instance),
        }
    }

    async fn get_settings(&self, instance: &str) -> Response {
        match self.store.settings().await {
            Ok(settings) => json_response(
                StatusCode::OK,
                &SettingsView::from_settings(&settings, self.config.retention_hours),
            ),
            Err(err) => error_response_for(&err, instance),
        }
    }

    async fn put_settings(&self, req: &Request, instance: &str) -> Response {
        let input = match json_body::<SettingsInput>(req) {
            Ok(input) => input,
            Err(detail) => return bad_request(instance, &detail),
        };
        let current = match self.store.settings().await {
            Ok(settings) => settings,
            Err(err) => return error_response_for(&err, instance),
        };
        let settings = match merge_settings(current, input) {
            Ok(settings) => settings,
            Err(detail) => return bad_request(instance, &detail),
        };
        match self.store.set_settings(settings.clone()).await {
            Ok(()) => json_response(
                StatusCode::OK,
                &SettingsView::from_settings(&settings, self.config.retention_hours),
            ),
            Err(err) => error_response_for(&err, instance),
        }
    }

    async fn test_webhook(&self, req: &Request, instance: &str) -> Response {
        #[cfg(not(feature = "webhook"))]
        {
            let _ = req;
            not_implemented(
                instance,
                "la prueba de webhooks necesita la feature `webhook` de rdd-catch",
            )
        }

        #[cfg(feature = "webhook")]
        {
            let input = if req.body().is_empty() {
                WebhookTestInput::default()
            } else {
                match json_body::<WebhookTestInput>(req) {
                    Ok(input) => input,
                    Err(detail) => return bad_request(instance, &detail),
                }
            };
            let settings = match self.store.settings().await {
                Ok(settings) => settings,
                Err(err) => return error_response_for(&err, instance),
            };
            let selected = match &input.id {
                Some(id) => settings.webhooks.iter().find(|webhook| &webhook.id == id),
                None => settings.webhooks.iter().find(|webhook| webhook.enabled),
            };
            let Some(webhook) = selected else {
                return not_found(instance);
            };
            if !webhook.has_secret() {
                return bad_request(instance, "el webhook no tiene secreto de firma");
            }
            let mut event = Event::new(Level::Error, "evento de prueba de rdd-catch");
            event.environment = crate::hub().and_then(|hub| hub.config().environment_value());
            if let Err(err) = crate::webhook::test(webhook, event).await {
                return error_response_for(&err, instance);
            }
            let body = serde_json::json!({ "sent": true, "id": webhook.id });
            json_response(StatusCode::OK, &body)
        }
    }
}

#[derive(Serialize)]
struct Overview {
    range: RangeInfo,
    totals: Totals,
    series: Vec<Point>,
    levels: BTreeMap<String, u64>,
    top_issues: Vec<IssueSummary>,
    issue_total: u64,
    tags: BTreeMap<String, u64>,
    environments: BTreeMap<String, u64>,
    releases: BTreeMap<String, u64>,
    culprits: Vec<Culprit>,
}

#[derive(Serialize)]
struct RangeInfo {
    from: i64,
    to: i64,
    interval_ms: i64,
}

#[derive(Serialize, Default)]
struct Totals {
    events: u64,
    issues: u64,
    users: u64,
    error_ratio: f64,
}

impl Totals {
    fn from_events(events: &[Event]) -> Self {
        let total = events.len() as u64;
        let users: BTreeSet<&str> = events
            .iter()
            .filter_map(|event| event.user.as_ref())
            .map(|user| user.id.as_str())
            .filter(|id| !id.is_empty())
            .collect();
        let issues: BTreeSet<&str> = events
            .iter()
            .map(|event| event.fingerprint.as_str())
            .collect();
        let errors = events
            .iter()
            .filter(|event| event.level.severity() >= Level::Error.severity())
            .count() as u64;
        let error_ratio = if total == 0 {
            0.0
        } else {
            let ratio = errors as f64 / total as f64;
            (ratio * 10_000.0).round() / 10_000.0
        };
        Self {
            events: total,
            issues: issues.len() as u64,
            users: users.len() as u64,
            error_ratio,
        }
    }
}

#[derive(Serialize)]
struct Point {
    timestamp: i64,
    count: u64,
}

#[derive(Serialize)]
struct Culprit {
    culprit: String,
    count: u64,
}

#[derive(Clone, Serialize)]
struct IssueSummary {
    fingerprint: String,
    message: String,
    level: Level,
    count: u64,
    users: u64,
    first_seen: i64,
    last_seen: i64,
}

#[derive(Serialize)]
struct Issues {
    total: usize,
    issues: Vec<IssueSummary>,
}

#[derive(Serialize)]
struct IssueDetail {
    issue: IssueSummary,
    events: Vec<Event>,
}

struct Group {
    fingerprint: String,
    message: String,
    level: Level,
    count: u64,
    users: BTreeSet<String>,
    first_seen: i64,
    last_seen: i64,
}

impl Group {
    fn from_event(event: &Event) -> Self {
        let mut group = Self {
            fingerprint: event.fingerprint.clone(),
            message: event.message.clone(),
            level: event.level,
            count: 0,
            users: BTreeSet::new(),
            first_seen: event.timestamp,
            last_seen: event.timestamp,
        };
        group.absorb(event);
        group
    }

    fn absorb(&mut self, event: &Event) {
        self.count += 1;
        self.first_seen = self.first_seen.min(event.timestamp);
        if event.timestamp >= self.last_seen {
            self.last_seen = event.timestamp;
            self.message.clone_from(&event.message);
            self.level = event.level;
        }
        if let Some(user) = &event.user
            && !user.id.is_empty()
        {
            self.users.insert(user.id.clone());
        }
    }
}

fn summary(group: &Group) -> IssueSummary {
    IssueSummary {
        fingerprint: group.fingerprint.clone(),
        message: group.message.clone(),
        level: group.level,
        count: group.count,
        users: group.users.len() as u64,
        first_seen: group.first_seen,
        last_seen: group.last_seen,
    }
}

fn group_events(events: &[Event]) -> BTreeMap<String, Group> {
    let mut groups: BTreeMap<String, Group> = BTreeMap::new();
    for event in events {
        match groups.get_mut(&event.fingerprint) {
            Some(group) => group.absorb(event),
            None => {
                groups.insert(event.fingerprint.clone(), Group::from_event(event));
            }
        }
    }
    groups
}

fn culprit(event: &Event) -> Option<String> {
    let exception = event.exception.as_ref()?;
    let frame = exception.frames.iter().find(|frame| frame.in_app)?;
    let file = frame.file.as_ref()?;
    Some(match frame.line {
        Some(line) => format!("{file}:{line}"),
        None => file.clone(),
    })
}

fn series(events: &[Event], range: &RangeSpec) -> Vec<Point> {
    let interval = range.interval_ms.max(1);
    let start = range.from - range.from.rem_euclid(interval);
    let slots = (((range.to - start) / interval) + 1).clamp(1, 500) as usize;
    let mut counts = vec![0_u64; slots];
    for event in events {
        if event.timestamp < start {
            continue;
        }
        let index = ((event.timestamp - start) / interval) as usize;
        if index < slots {
            counts[index] += 1;
        }
    }
    counts
        .into_iter()
        .enumerate()
        .map(|(index, count)| Point {
            timestamp: start + index as i64 * interval,
            count,
        })
        .collect()
}

struct RangeSpec {
    from: i64,
    to: i64,
    interval_ms: i64,
}

fn parse_range(req: &Request) -> Result<RangeSpec, String> {
    let raw = query_pairs(req)
        .into_iter()
        .find(|(key, _)| key == "range")
        .map(|(_, value)| value)
        .unwrap_or_else(|| "24h".to_owned());
    let (span, interval_ms) = match raw.as_str() {
        "1h" => (3_600_000, 300_000),
        "6h" => (21_600_000, 900_000),
        "24h" => (86_400_000, 3_600_000),
        "7d" => (604_800_000, 21_600_000),
        "30d" => (2_592_000_000, 86_400_000),
        other => return Err(format!("rango no válido: {other}")),
    };
    let to = now_ms();
    Ok(RangeSpec {
        from: to - span,
        to,
        interval_ms,
    })
}

fn base_filter(req: &Request, range: &RangeSpec) -> Result<EventFilter, String> {
    let mut filter = EventFilter {
        from: Some(range.from),
        to: Some(range.to),
        ..EventFilter::default()
    };
    for (key, raw) in query_pairs(req) {
        if raw.is_empty() {
            continue;
        }
        match key.as_str() {
            "level" => {
                filter.level =
                    Some(Level::parse(&raw).ok_or_else(|| format!("nivel no válido: {raw}"))?);
            }
            "environment" => filter.environment = Some(raw),
            "release" => filter.release = Some(raw),
            "tag" => {
                let (name, value) = raw
                    .split_once(':')
                    .or_else(|| raw.split_once('='))
                    .ok_or_else(|| "el tag debe ser clave:valor".to_owned())?;
                filter.tag = Some((name.to_owned(), value.to_owned()));
            }
            "q" => filter.search = Some(raw),
            _ => {}
        }
    }
    Ok(filter)
}

fn page(req: &Request) -> Result<(usize, usize), String> {
    let mut limit = 50_usize;
    let mut offset = 0_usize;
    for (key, raw) in query_pairs(req) {
        match key.as_str() {
            "limit" => {
                limit = raw
                    .parse::<usize>()
                    .map_err(|_| "límite no válido".to_owned())?
                    .clamp(1, 500);
            }
            "offset" => {
                offset = raw
                    .parse::<usize>()
                    .map_err(|_| "desplazamiento no válido".to_owned())?;
            }
            _ => {}
        }
    }
    Ok((limit, offset))
}

fn query_pairs(req: &Request) -> Vec<(String, String)> {
    let Some(query) = req.uri().query() else {
        return Vec::new();
    };
    query
        .split('&')
        .filter(|pair| !pair.is_empty())
        .map(|pair| {
            let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
            (percent_decode(key), percent_decode(value))
        })
        .collect()
}

fn percent_decode(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'+' => {
                decoded.push(b' ');
                index += 1;
            }
            b'%' if index + 2 < bytes.len() => {
                let high = hex_value(bytes[index + 1]);
                let low = hex_value(bytes[index + 2]);
                match (high, low) {
                    (Some(high), Some(low)) => {
                        decoded.push(high * 16 + low);
                        index += 3;
                    }
                    _ => {
                        decoded.push(bytes[index]);
                        index += 1;
                    }
                }
            }
            byte => {
                decoded.push(byte);
                index += 1;
            }
        }
    }
    String::from_utf8_lossy(&decoded).into_owned()
}

fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

#[derive(Default, Deserialize)]
struct SettingsInput {
    webhooks: Option<Vec<WebhookInput>>,
    retention_hours: Option<u32>,
}

#[derive(Deserialize)]
struct WebhookInput {
    id: Option<String>,
    url: Option<String>,
    secret: Option<String>,
    enabled: Option<bool>,
    min_level: Option<Level>,
    environments: Option<Vec<String>>,
}

#[cfg(feature = "webhook")]
#[derive(Default, Deserialize)]
struct WebhookTestInput {
    id: Option<String>,
}

fn merge_settings(current: CatchSettings, input: SettingsInput) -> Result<CatchSettings, String> {
    let mut settings = current.clone();
    if let Some(hours) = input.retention_hours {
        if !(1..=8760).contains(&hours) {
            return Err("la retención debe estar entre 1 y 8760 horas".to_owned());
        }
        settings.retention_hours = hours;
    }
    let Some(webhooks) = input.webhooks else {
        return Ok(settings);
    };
    if webhooks.len() > 50 {
        return Err("no se admiten más de 50 webhooks".to_owned());
    }
    let mut merged = Vec::with_capacity(webhooks.len());
    for (index, item) in webhooks.into_iter().enumerate() {
        let previous = item
            .id
            .as_ref()
            .and_then(|id| current.webhooks.iter().find(|webhook| &webhook.id == id));
        let url = item.url.unwrap_or_default().trim().to_owned();
        if !is_http_url(&url) {
            return Err(format!(
                "el webhook {} no tiene una URL http(s) válida",
                index + 1
            ));
        }
        let secret = item
            .secret
            .filter(|secret| !secret.trim().is_empty())
            .map(Secret::new)
            .or_else(|| previous.map(|webhook| webhook.secret.clone()))
            .unwrap_or_default();
        let environments = match item.environments {
            Some(environments) => environments,
            None => previous
                .map(|webhook| webhook.environments.clone())
                .unwrap_or_default(),
        };
        if environments.len() > 20 || environments.iter().any(|value| value.len() > 64) {
            return Err(format!(
                "el webhook {} tiene más de 20 entornos o uno demasiado largo",
                index + 1
            ));
        }
        merged.push(Webhook {
            id: previous
                .map(|webhook| webhook.id.clone())
                .unwrap_or_else(|| Uuid::new_v4().to_string()),
            url,
            secret,
            enabled: item
                .enabled
                .or_else(|| previous.map(|webhook| webhook.enabled))
                .unwrap_or(true),
            min_level: item
                .min_level
                .or_else(|| previous.map(|webhook| webhook.min_level))
                .unwrap_or(Level::Error),
            environments,
        });
    }
    settings.webhooks = merged;
    Ok(settings)
}

fn is_http_url(url: &str) -> bool {
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"));
    rest.is_some_and(|rest| {
        let host = rest.split('/').next().unwrap_or_default();
        !host.is_empty() && !host.starts_with(':')
    })
}

#[derive(Serialize)]
struct WebhookView {
    id: String,
    url: String,
    enabled: bool,
    min_level: Level,
    environments: Vec<String>,
    has_secret: bool,
}

#[derive(Serialize)]
struct SettingsView {
    webhooks: Vec<WebhookView>,
    retention_hours: u32,
}

impl SettingsView {
    fn from_settings(settings: &CatchSettings, default_retention: u32) -> Self {
        let retention_hours =
            if settings.webhooks.is_empty() && settings == &CatchSettings::default() {
                default_retention
            } else {
                settings.retention_hours
            };
        Self {
            webhooks: settings
                .webhooks
                .iter()
                .map(|webhook| WebhookView {
                    id: webhook.id.clone(),
                    url: webhook.url.clone(),
                    enabled: webhook.enabled,
                    min_level: webhook.min_level,
                    environments: webhook.environments.clone(),
                    has_secret: webhook.has_secret(),
                })
                .collect(),
            retention_hours,
        }
    }
}

fn normalize_event(mut event: Event) -> Event {
    if event.id.is_nil() {
        event.id = EventId::new();
    }
    if event.timestamp == 0 {
        event.timestamp = now_ms();
    }
    if event.message.is_empty()
        && let Some(exception) = &event.exception
    {
        event.message.clone_from(&exception.value);
    }
    if event.fingerprint.is_empty() {
        event.fingerprint = match &event.exception {
            Some(exception) => crate::stack::fingerprint_exception(exception),
            None => crate::stack::fingerprint_message(&event.message),
        };
    }
    event
}

fn json_body<T: DeserializeOwned>(req: &Request) -> Result<T, String> {
    serde_json::from_slice::<T>(req.body().as_ref())
        .map_err(|err| format!("cuerpo JSON no válido: {err}"))
}

fn js_string(value: &str) -> String {
    value
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('<', "\\u003c")
}

fn problem(
    status: StatusCode,
    title: &str,
    detail: &str,
    instance: &str,
    allow: Option<String>,
) -> Response {
    let problem = rdd_core::Problem {
        r#type: "about:blank".to_owned(),
        title: title.to_owned(),
        status: status.as_u16(),
        detail: detail.to_owned(),
        instance: instance.to_owned(),
    };
    problem_response(status, &problem, allow)
}

fn bad_request(instance: &str, detail: &str) -> Response {
    problem(
        StatusCode::BAD_REQUEST,
        "Bad Request",
        detail,
        instance,
        None,
    )
}

fn unauthorized(instance: &str, detail: &str) -> Response {
    problem(
        StatusCode::UNAUTHORIZED,
        "Unauthorized",
        detail,
        instance,
        None,
    )
}

fn not_found(instance: &str) -> Response {
    problem(
        StatusCode::NOT_FOUND,
        "Not Found",
        "la ruta no existe en el dashboard de captura",
        instance,
        None,
    )
}

#[cfg(not(feature = "webhook"))]
fn not_implemented(instance: &str, detail: &str) -> Response {
    problem(
        StatusCode::NOT_IMPLEMENTED,
        "Not Implemented",
        detail,
        instance,
        None,
    )
}

fn method_not_allowed(instance: &str, allowed: &[Method]) -> Response {
    let mut names: Vec<&str> = allowed.iter().map(Method::as_str).collect();
    names.sort_unstable();
    names.dedup();
    problem(
        StatusCode::METHOD_NOT_ALLOWED,
        "Method Not Allowed",
        "el método no está permitido en esta ruta",
        instance,
        Some(names.join(", ")),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::memory::MemoryCatchStore;

    fn request(method: Method, path: &str, body: &str, headers: &[(&str, &str)]) -> Request {
        let mut builder = http::Request::builder()
            .method(method)
            .uri(path)
            .header(header::CONTENT_TYPE, "application/json");
        for (name, value) in headers {
            builder = builder.header(*name, *value);
        }
        builder.body(Bytes::from(body.to_owned())).unwrap()
    }

    fn dashboard() -> CatchHttp {
        CatchHttp::new(
            Arc::new(MemoryCatchStore::default()),
            CatchHttpConfig::new()
                .public(true)
                .ingest_key("clave-publica", "proyecto"),
        )
    }

    #[tokio::test]
    async fn sirve_el_html_con_la_ruta_real() {
        let dashboard = dashboard();
        let response = dashboard
            .handle(request(Method::GET, "/rdd-catch", "", &[]))
            .await;
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(
            response.headers().get(header::CONTENT_TYPE).unwrap(),
            "text/html; charset=utf-8"
        );
        assert!(response.headers().get("content-security-policy").is_some());
        let html = String::from_utf8_lossy(response.body());
        assert!(html.contains("\"/rdd-catch\""));
        assert!(!html.contains(PATH_TOKEN));
    }

    #[tokio::test]
    async fn la_ui_cerrada_exige_un_bearer() {
        let dashboard = CatchHttp::new(
            Arc::new(MemoryCatchStore::default()),
            CatchHttpConfig::new(),
        );
        let response = dashboard
            .handle(request(Method::GET, "/rdd-catch", "", &[]))
            .await;
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn la_ingesta_compara_clave_y_proyecto() {
        let dashboard = dashboard();
        let event = Event::new(Level::Error, "boom");
        let body = serde_json::to_string(&event).unwrap();

        let denied = dashboard
            .handle(request(
                Method::POST,
                "/rdd-catch/api/proyecto/store",
                &body,
                &[("x-rdd-catch-auth", "RddCatch key=otra")],
            ))
            .await;
        assert_eq!(denied.status(), StatusCode::UNAUTHORIZED);

        let wrong_project = dashboard
            .handle(request(
                Method::POST,
                "/rdd-catch/api/otro/store",
                &body,
                &[("x-rdd-catch-auth", "RddCatch key=clave-publica")],
            ))
            .await;
        assert_eq!(wrong_project.status(), StatusCode::UNAUTHORIZED);

        let accepted = dashboard
            .handle(request(
                Method::POST,
                "/rdd-catch/api/proyecto/store",
                &body,
                &[("x-rdd-catch-auth", "RddCatch key=clave-publica")],
            ))
            .await;
        assert_eq!(accepted.status(), StatusCode::OK);
        let stored = dashboard
            .store()
            .get(event.id)
            .await
            .unwrap()
            .expect("evento guardado");
        assert_eq!(stored.message, "boom");
    }

    #[tokio::test]
    async fn las_rutas_desconocidas_y_los_metodos_responden_problem_details() {
        let dashboard = dashboard();
        let missing = dashboard
            .handle(request(Method::GET, "/rdd-catch/api/nada", "", &[]))
            .await;
        assert_eq!(missing.status(), StatusCode::NOT_FOUND);
        assert_eq!(
            missing.headers().get(header::CONTENT_TYPE).unwrap(),
            "application/problem+json"
        );

        let wrong_method = dashboard
            .handle(request(Method::DELETE, "/rdd-catch/api/settings", "", &[]))
            .await;
        assert_eq!(wrong_method.status(), StatusCode::METHOD_NOT_ALLOWED);
        assert_eq!(
            wrong_method.headers().get(header::ALLOW).unwrap(),
            "GET, PUT"
        );
    }

    #[tokio::test]
    async fn el_resumen_agrega_eventos_e_incidencias() {
        let store = Arc::new(MemoryCatchStore::default());
        let mut first = Event::new(Level::Error, "boom");
        first.fingerprint = "aaa".to_owned();
        first.user = Some(crate::event::User {
            id: "u-1".to_owned(),
            email: None,
        });
        let mut second = Event::new(Level::Warning, "aviso");
        second.fingerprint = "bbb".to_owned();
        store.append(first).await.unwrap();
        store.append(second).await.unwrap();

        let dashboard = CatchHttp::new(store, CatchHttpConfig::new().public(true));
        let response = dashboard
            .handle(request(
                Method::GET,
                "/rdd-catch/api/overview?range=24h",
                "",
                &[],
            ))
            .await;
        assert_eq!(response.status(), StatusCode::OK);
        let body: serde_json::Value = serde_json::from_slice(response.body()).unwrap();
        assert_eq!(body["totals"]["events"], 2);
        assert_eq!(body["totals"]["issues"], 2);
        assert_eq!(body["totals"]["users"], 1);
        assert_eq!(body["totals"]["error_ratio"], 0.5);
        assert_eq!(body["issue_total"], 2);
        assert!(
            body["series"]
                .as_array()
                .is_some_and(|series| !series.is_empty())
        );
    }

    #[tokio::test]
    async fn los_ajustes_no_devuelven_el_secreto_y_lo_conservan() {
        let dashboard = dashboard();
        let body = r#"{
            "webhooks": [{
                "url": "https://example.com/hook",
                "secret": "s3cr3t",
                "min_level": "warning"
            }],
            "retention_hours": 48
        }"#;
        let saved = dashboard
            .handle(request(Method::PUT, "/rdd-catch/api/settings", body, &[]))
            .await;
        assert_eq!(saved.status(), StatusCode::OK);
        let saved_body: serde_json::Value = serde_json::from_slice(saved.body()).unwrap();
        assert_eq!(saved_body["webhooks"][0]["has_secret"], true);
        assert!(!saved_body.to_string().contains("s3cr3t"));
        assert_eq!(saved_body["retention_hours"], 48);

        let keep = r#"{"webhooks": [{
            "id": "ID",
            "url": "https://example.com/hook",
            "secret": ""
        }]}"#
            .replace("ID", saved_body["webhooks"][0]["id"].as_str().unwrap());
        let updated = dashboard
            .handle(request(Method::PUT, "/rdd-catch/api/settings", &keep, &[]))
            .await;
        assert_eq!(updated.status(), StatusCode::OK);
        let settings = dashboard.store().settings().await.unwrap();
        assert!(settings.webhooks[0].has_secret());
    }

    #[tokio::test]
    async fn el_detalle_de_incidencia_y_evento() {
        let store = Arc::new(MemoryCatchStore::default());
        let mut event = Event::new(Level::Error, "boom");
        event.fingerprint = "abc123".to_owned();
        let id = event.id;
        store.append(event).await.unwrap();

        let dashboard = CatchHttp::new(
            Arc::clone(&store) as Arc<dyn CatchStore>,
            CatchHttpConfig::new().public(true),
        );
        let issue = dashboard
            .handle(request(
                Method::GET,
                "/rdd-catch/api/issues/abc123",
                "",
                &[],
            ))
            .await;
        assert_eq!(issue.status(), StatusCode::OK);
        let body: serde_json::Value = serde_json::from_slice(issue.body()).unwrap();
        assert_eq!(body["issue"]["count"], 1);
        assert_eq!(body["events"][0]["id"], id.to_string());

        let detail = dashboard
            .handle(request(
                Method::GET,
                &format!("/rdd-catch/api/events/{id}"),
                "",
                &[],
            ))
            .await;
        assert_eq!(detail.status(), StatusCode::OK);
    }
}
