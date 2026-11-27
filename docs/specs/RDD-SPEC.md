# RDD — Especificación técnica del framework REST DDD en Rust

| Campo | Valor |
|---|---|
| Documento | `RDD-SPEC.md` — **única fuente de verdad** del proyecto |
| Versión del documento | 0.15.2-draft |
| Fecha | 2026-11-27 |
| Estado | Borrador para aprobación |
| Nombre del framework | `rdd` (provisional; verificar disponibilidad de nombres de crates antes de publicar) |

---

## 0. Cómo usar este documento

1. **Este documento manda.** Si el código y el documento discrepan, se corrige el código, o se cambia primero el documento mediante un cambio explícito (ver §24).
2. **Palabras normativas:** **DEBE** = obligatorio. **NO DEBE** = prohibido. **DEBERÍA** = recomendado, con excepción justificada. **PUEDE** = opcional.
3. **Cada requisito tiene un ID** (`RF-xxx` funcional, `RN-xxx` no funcional, `RA-xxx` regla de arquitectura, `RP-xxx` requisito de plataforma HTTP). Los commits y PRs referencian los IDs.
4. **No se fijan versiones de dependencias aquí.** Al iniciar cada fase se usan las últimas versiones estables compatibles y se fijan en `Cargo.lock`. Las dependencias cuyo comportamiento cambia entre versiones mayores (Axum, Prisma CLI) están marcadas con ⚠️ en la lista de verificaciones (§22).
5. **MSRV:** Rust 1.94 (edición 2024), requerido por SQLx 0.9.

---

## 1. Visión y principios

**Visión.** Un framework REST para Rust con la ergonomía de NestJS y el minimalismo de las Minimal APIs de .NET, que guía al desarrollador hacia una organización DDD sin obligarlo a usar patrones avanzados.

**Principios de diseño**

| # | Principio | Consecuencia |
|---|---|---|
| P1 | **Simple primero** | Un crate, un binario, sin buses ni microservicios en el alcance actual. |
| P2 | **El dominio no conoce HTTP ni SQL** | `domain.rs` no importa `axum`, `sqlx` ni nada de `rdd::http`. |
| P3 | **Núcleo mínimo, extras como paquetes** | CORS, logging, Prisma son crates separados que se añaden con `cargo add`. |
| P4 | **El núcleo no depende de ningún servidor HTTP** | Axum es una *plataforma* intercambiable detrás de la interfaz `Platform` (§4.4), igual que `platform-express`/`platform-fastify` en NestJS. |
| P5 | **Errores claros** | Las macros producen diagnósticos accionables con código (§8.7). |
| P6 | **Magia acotada** | Las macros generan código predecible y documentado (§8); no hay reflexión ni comportamiento oculto en tiempo de ejecución. |
| P7 | **Honestidad técnica** | Lo que Rust no permite (reflexión, DI resuelta por tipos en tiempo de ejecución) se documenta, no se simula. |

---

## 2. Alcance

### 2.1 Dentro del alcance (fases 0.1 a 0.16)

- Servidor REST con controladores declarativos por macros, sobre una interfaz de plataforma (§4.4). **Axum es la plataforma por defecto** (`rdd-axum`).
- Building blocks DDD mínimos: `Aggregate`, `Service`, `Repo<T>`, `Error` de dominio.
- Inyección de dependencias (singleton) por contenedor.
- Sistema de middlewares propio del núcleo: globales, por módulo, por controlador y por ruta. Las capas Tower se admiten como opción de la plataforma Axum (RF-089).
- Suite de conformidad de plataformas (§4.5) y, en la fase 0.5, una segunda plataforma (`rdd-hyper`) que valide la abstracción.
- Crates externos `rdd-cors` y `rdd-logger`.
- Persistencia multi-motor **vía adaptadores**: el núcleo define el puerto `DbAdapter` y cada motor vive en su propio crate (§12). SQLite se incluye como adaptador predeterminado para proyectos locales; PostgreSQL cuenta con adaptador y MySQL, MongoDB, Redis y MSSQL quedan para fases posteriores.
- Migraciones y esquema con **Prisma CLI** y generación de código Rust a partir de `schema.prisma`.
- CLI `rdd` para scaffolding y ejecución.
- Tiempo real **opcional** (fase 0.8): WebSocket sobre un **puerto de actualización** en el núcleo (§10.4) y el crate `rdd-socket` con un hub de salas y presencia (§10.5). El REST sigue siendo el camino principal: sin el crate y sin `.socket(...)` la app se comporta igual que hoy.
- Servidor **MCP** opcional: el crate `rdd-mcp` implementa JSON-RPC 2.0 a mano y lo expone por **stdio** (fase 0.7, §10.6, §10.7) y por **Streamable HTTP** en una ruta `/mcp` (fase 0.9, §10.8) montada por `rdd-axum` con la feature `mcp-http`. Los tools son otro adaptador de entrada del módulo: llaman a los casos de uso, igual que el controller REST. Los dos transportes comparten protocolo, tools y sesión por petición (ADR-22, ADR-25).
- **GraphQL** opcional (fase 0.10, §10.9): el crate `rdd-graphql` implementa un subconjunto tipado del lenguaje —queries, mutations, subscriptions, variables, fragmentos e introspección— con un motor propio (ADR-26) y un explorer profesional embebido (ADR-29). El esquema se declara con macros sobre Rust, sin SDL (ADR-27); las subscriptions viajan por **SSE** (ADR-28) y el punto de entrada `/graphql` lo monta `rdd-axum` con la feature `graphql`. Los resolvers son adaptadores de presentación: llaman a los mismos casos de uso y leen la identidad por contexto (§10.9).
- **OpenAPI** opcional (fase 0.12, §10.10): el crate `rdd-openapi` modela el documento OpenAPI 3.1 con un builder tipado y una validación de arranque que compara las operaciones documentadas con las rutas montadas. La documentación se sirve en `/api-docs` (alias `/docs` y `/swagger`) y el JSON en `/api-docs/openapi.json`; la UI es una app Vue 3 + shadcn-vue con el tema «oxide forge» compilada a un único HTML embebido, y el montaje lo hace `rdd-axum` con la feature `openapi` (ADR-30). Como GraphQL, no genera el documento desde los controllers: lo compone la app y el framework lo valida (RP-032, RA-022).
- **Rendimiento medido** (fase 0.12): el crate interno `rdd-bench` mide HTTP con keep-alive y eco WebSocket contra un `AxumPlatform` real en un puerto efímero, calcula p50/p95/p99 y tasas, y publica un informe JSON versionado que alimenta la página `docs/benchmark.html` del sitio (ADR-31).
- **Archivos estáticos** opcionales (fase 0.13, §10.11): el crate `rdd-static` sirve un directorio del disco con resolución segura de rutas, MIME, ETag, caché, índice y fallback de SPA; es neutral —solo depende de `rdd-core`— y el montaje lo hace `rdd-axum` con la feature `static-files` (ADR-32, RP-033). Los archivos se leen en tiempo de petición: no hay *hot reload*, vigilancia de archivos ni empaquetado de assets en el binario; los únicos artefactos embebidos siguen siendo el explorer (§10.9) y la UI de OpenAPI (§10.10).
- **Trabajos en segundo plano** opcionales (fase 0.14, §10.12): el crate neutral `rdd-jobs` define el puerto `Queue`, el contrato `Job`, el `Worker` con concurrencia, reintentos con espera exponencial, *lease* de visibilidad, *dead-letter* e idempotencia de encolado; `InMemoryQueue` cubre pruebas y `SqliteQueue` vive en `rdd-sqlite` con la feature `jobs` (ADR-33). La entrega es **at-least-once**: un trabajo puede ejecutarse más de una vez y el handler debe ser idempotente. Redis, los brokers externos y el cron quedan fuera de esta fase.
- **Subida de archivos** opcional (fase 0.15, §10.13): el crate neutral `rdd-upload` define el puerto `ObjectStorage` (`put`/`get`/`head`/`delete`), la política de claves `ObjectKey` y un `MemoryStorage` para pruebas y desarrollo, y trae adaptadores para **AWS S3**, **Azure Blob Storage**, **Google Cloud Storage** y **Cloudflare R2** que firman sus peticiones REST a mano (SigV4, `SharedKey` y `GOOG4-HMAC-SHA256`) sobre un único cliente `hyper` + `hyper-rustls`, sin SDK de nube (ADR-34). Cada adaptador se configura por constructor o por variables de entorno (`AWS_*`, `AZURE_STORAGE_*`, `GCS_*`, `R2_*`), con precedencia constructor > entorno > defecto no secreto. El framework no monta rutas ni conoce credenciales: la app usa el puerto desde sus services y controllers.
- **Captura de errores** opcional (fase 0.16, §10.14): el crate neutral `rdd-catch` replica la funcionalidad esencial de Sentry —DSN, `environment`, `release`, `tags`, `scope`, breadcrumbs y stack trace— con captura explícita (`rdd::catch(&err)`), gancho de pánicos y un puerto `CatchStore`; `SqlCatchStore` guarda por defecto en el adaptador de BD activo (SQLite en el demo, y cualquier otro motor de §12 sin cambiar el crate), `MemoryCatchStore` sirve a los tests y `RedisCatchStore` (RESP2 escrito a mano) queda como adaptador opcional, y `rdd-axum` monta el dashboard `/rdd-catch` con una UI Vue 3 + shadcn-vue del tema «oxide forge» (ADR-35). El dashboard ofrece métricas, incidencias agrupadas, detalle del stack, filtros y configuración de webhooks firmados. Ingesta remota por DSN opcional; sin protocolo Envelope de Sentry ni dependencia de su SDK o de su servidor.

### 2.2 Fuera del alcance (explícito)

| Fuera de alcance | Nota |
|---|---|
| Microservicios, bus de eventos, NATS/Kafka, clientes remotos | Eliminado a petición; el diseño no lo impide en el futuro. |
| Event Sourcing, CQRS formal, sagas | Reservado, no implementar en 0.x. |
| **Cliente Prisma para Rust** | El proyecto `prisma-client-rust` está sin mantenimiento; se usa Prisma **solo** para esquema y migraciones (§13). |
| gRPC | No. GraphQL ya no vive en esta tabla: entró como entrada opcional en 0.10 (§10.9). |
| SDL como entrada del esquema, directivas personalizadas, interfaces, uniones, enums y `@defer`/`@stream` | El esquema se declara con macros sobre Rust (ADR-27) y 0.10 cubre queries, mutations, subscriptions, variables, fragmentos e introspección. El resto queda como extensión futura; no se simula. |
| Subscriptions GraphQL por WebSocket (`graphql-transport-ws`) | 0.10 entrega subscriptions por SSE (ADR-28). El puerto de §10.4 permite añadir el subprotocolo WS después sin tocar el esquema ni los resolvers. |
| Batching, persisted queries y APQ | Un POST lleva una operación; con varias operaciones en el documento hay que nombrar `operationName` (RF-234). |
| GraphQL en el scaffold por defecto | `rdd new` no genera esquema GraphQL; §26.9 muestra cómo montarlo en el demo. |
| **Tiempo real distribuido** (varios procesos, broker externo, pub/sub entre instancias) | El hub de §10.5 es local al proceso y no se coordina con otros; la primera fila de esta tabla sigue excluyendo NATS/Kafka/Redis pub-sub. |
| Transporte MCP sobre HTTP en plataformas distintas de `rdd-axum` | La fase 0.9 monta `/mcp` solo en `rdd-axum` (feature `mcp-http`). La semántica vive en `McpHttp`, neutral (ADR-23), así que `rdd-hyper` puede añadir el montaje después sin tocar el protocolo ni las tools (RP-029). |
| Reanudación de SSE (`Last-Event-ID`), `GET /mcp` y mensajes iniciados por el servidor | El servidor nunca inicia peticiones (RF-213), así que no hay flujo de servidor a cliente: `GET /mcp` responde 405. La reanudación de un flujo cortado queda fuera; el cliente reintenta la llamada (ADR-24). |
| Batching JSON-RPC y versiones `2025-03-26`/`2024-11-05` por HTTP | Un POST lleva **un** mensaje (RF-224). Esas dos versiones siguen disponibles por stdio (§10.7), pero por HTTP no se sirven: `2025-03-26` permitía batching y `2024-11-05` usa el transporte SSE heredado de dos extremos (RF-225). |
| Sesiones MCP distribuidas o persistentes | Las sesiones viven en memoria del proceso y caducan por inactividad (ADR-24); varios procesos no se coordinan, igual que el hub de §10.5 (§2.2). |
| `resources/*` y `prompts/*` de MCP | El framework implementa `initialize`, `ping`, `tools/list` y `tools/call`. Recursos y prompts quedan como métodos opcionales futuros (RF-206). |
| Streaming de cuerpos de petición/respuesta | Cuerpos en memoria con límite en 0.x (ADR-12). El canal WebSocket de §10.4 y las respuestas SSE de `/mcp` (§10.8) y `/graphql` (§10.9) son recursos aparte, no cuerpos HTTP. |
| Capas Tower por ruta, o dentro de `App` | Solo como opción de `AxumPlatform` (RF-089). |
| Runtimes distintos de Tokio | El núcleo y las plataformas asumen Tokio (ADR-11). |
| OpenAPI generado automáticamente desde los controllers o las macros | El documento se compone a mano con `OpenApiBuilder` y el framework lo valida al montar (§10.10). Derivarlo de las rutas o de las macros queda como extensión futura; no se simula. |
| Servir Swagger UI o Redoc desde CDN | La UI es propia, compilada a un único HTML embebido, sin CDN ni `eval` (§10.10, ADR-30). |
| Benchmark como criterio de CI o comparación entre máquinas | `rdd-bench` publica un informe reproducible con su entorno (§20); no es una compuerta de rendimiento ni un número absoluto (ADR-31). |
| **Hot reload / recarga en caliente de archivos estáticos** | `rdd-static` lee el archivo en cada petición, pero no vigila el directorio ni reinicia nada: el navegador recarga y el servidor sirve la versión actual del disco, sin watcher, sin WebSocket de desarrollo y sin recompilar. Un watcher de desarrollo queda fuera de 0.x (§10.11, ADR-32). |
| Empaquetar los archivos estáticos en el binario, minificarlos o procesarlos | El montaje sirve el directorio tal cual, con MIME por extensión; no hay bundler, huella de contenido ni transformación. Los únicos HTML embebidos son el explorer y la UI de OpenAPI, que no son archivos de usuario (§10.9, §10.10). |
| **Redis como backend de colas, brokers externos (NATS/Kafka/RabbitMQ) y colas entre servicios** | La fase 0.14 entrega el puerto `Queue` con `InMemoryQueue` y `SqliteQueue`; un adaptador Redis o un broker entran después sin tocar `Worker` ni los handlers (§10.12, ADR-33). La primera fila de esta tabla sigue excluyendo el bus de eventos. |
| Entrega exactamente una vez | La cola garantiza **at-least-once**: un *lease* vencido o un proceso caído puede repetir el trabajo. `idempotency_key` deduplica el **encolado**, no la ejecución; el handler debe ser idempotente (§10.12, RF-263). |
| Cron, tareas recurrentes, prioridades, cancelación y panel de administración | Solo hay trabajos de una ejecución con `run_at` (incluido el reintento); no hay calendario, prioridad, cancelación ni UI de colas en 0.x (§10.12, RF-264). |
| **Subidas multiparte, reanudables y URLs prefirmadas** | La fase 0.15 hace **un `PUT` por objeto** con el cuerpo en memoria (ADR-12) y credenciales estáticas. Multiparte, reanudación, `Transfer-Encoding: chunked` de salida y URLs prefirmadas para subir desde el navegador quedan para una fase posterior; no se simulan (§10.13, ADR-34). |
| **Administración de buckets/containers, listado y configuración del servicio** | El adaptador asume que el bucket o contenedor ya existe y opera por clave: no los crea, no lista ni busca por prefijo y no configura lifecycle, CORS, versionado, cifrado del lado del servidor ni políticas de acceso. Eso es del operador de la nube (§10.13). |
| **Identidades de nube por metadatos y SDKs oficiales** | Solo se admiten **claves estáticas** por constructor o entorno (más `AWS_SESSION_TOKEN`). Quedan fuera IMDS, workload identity, managed identity, service-account JSON/OAuth2, ADC y los crates `aws-sdk-s3`, `azure_storage_*` y `google-cloud-*`: la firma y el protocolo viven en `rdd-upload` (ADR-34). GCS se autentica con **claves HMAC de interoperabilidad**, no con una cuenta de servicio. |
| **Reintentos automáticos y *failover* entre nubes** | Un fallo del proveedor se devuelve a la app con su estado y su código; `rdd-upload` no reintenta, no cambia de región ni de proveedor y no oculta el error. La política de reintentos es de la app (§10.13, RF-275). |
| **Protocolo Envelope de Sentry, SDK oficial y compatibilidad con su servidor** | `rdd-catch` replica el modelo y la experiencia —DSN, scope, tags, `environment`, `release`, stack y agrupación—, no el protocolo: la ingesta acepta un JSON propio con una cabecera de clave del DSN (§10.14, ADR-35). Un cliente Sentry real no puede apuntar a `/rdd-catch` y el SDK `sentry` no se usa. |
| **Source maps, simbolización, artefactos de release, alertas, equipos y cuentas** | El stack se captura con `std::backtrace::Backtrace` y se muestra tal cual; no hay subida de artefactos ni simbolización de binarios, ni reglas de alerta, miembros, roles ni facturación. El dashboard de 0.16 es de un proyecto y una app (§10.14, RF-288 a RF-289). |
| **Rendimiento, trazas distribuidas, replay y feedback de usuario** | `rdd-catch` captura errores y mensajes, no transacciones ni spans. Quedan fuera el *performance monitoring*, las trazas distribuidas, la sesión replay, el feedback del usuario y los cron monitors de Sentry (§10.14). |
| **Redis Cluster, Sentinel y `rediss://`** | El adaptador habla RESP2 contra un nodo por `redis://` con `AUTH`/`SELECT` opcionales; el clúster, la conmutación por fallo y TLS quedan fuera de 0.16 (§10.14, RF-286). La reconexión es un reintento único por operación, no un *failover*. |
| **Entrega garantizada de webhooks** | El webhook es *best effort*: un intento con tiempo límite fijo, sin cola durable, sin reintentos ni orden. Un fallo se registra y no afecta a la captura ni a la respuesta de la app (§10.14, RF-287). |
| **Captura automática de excepciones del lenguaje** | Rust no tiene excepciones: `rdd::catch(&err)` es una llamada explícita y el gancho de pánicos cubre los `panic`; no hay intercepción de `Result`, de `?` ni de cada 5xx (§10.14, RF-282, RF-284). |
| Autenticación completa | Solo el mecanismo de middlewares; un crate `rdd-auth` es candidato futuro. §26 muestra cómo escribir JWT y roles **a nivel de aplicación** con ese mecanismo, que es lo único que el framework promete hoy. |
| Motores sin adaptador publicado | El puerto `DbAdapter` (§12) es la vía de extensión. SQLite está implementado en `rdd-sqlite` y es el adaptador predeterminado; Oracle, Cassandra y DynamoDB no están previstos. |
| Migraciones multi-motor | Prisma (§13) sigue siendo **solo PostgreSQL**. Los demás motores usan su herramienta nativa o esquema manual; unificar migraciones es fase aparte. |
| Transacciones declarativas (`#[transactional]`) | Candidato post-0.4. |

---

## 3. Glosario DDD aplicado

| Concepto | Definición en `rdd` | Dónde vive |
|---|---|---|
| **Aggregate** | Entidad raíz que protege invariantes. Se modifica solo mediante sus métodos. | `domain.rs` |
| **Value Object** | Tipo inmutable validado al construirse (ej. `Title`). Sin identidad. | `domain.rs` |
| **Caso de uso** | Operación de aplicación que coordina repositorios y aggregates; no contiene reglas de negocio. | `application/<use_case>.rs` |
| **Repository** | Abstracción de persistencia de aggregates. En `rdd` es `Repo<T>`. | Framework / `repository.rs` |
| **Controller** | Adaptador HTTP: traduce petición a llamada de servicio y resultado a respuesta. No decide nada. | `routes.rs` |
| **Module** | Carpeta que agrupa un contexto (`tasks/`) y se registra con `.module(...)`. | `<modulo>/mod.rs` |
| **Middleware** | Lógica transversal (CORS, logging, auth) que envuelve el procesamiento de la petición. | Crates / `middleware.rs` |
| **Platform** | Adaptador que conecta el `HttpApp` del núcleo con un servidor HTTP concreto (Axum, hyper). No contiene lógica de aplicación. | Crates `rdd-axum`, `rdd-hyper` |

**Regla de oro (RA-001):** las reglas de negocio viven en el aggregate. El controller nunca decide.

---

## 4. Arquitectura general

### 4.1 Workspace del framework

```
rdd/                              # repositorio del framework
├── Cargo.toml                    # [workspace]
├── RDD-SPEC.md                   # este documento
├── crates/
│   ├── rdd/                      # FACHADA: re-exporta rdd-core + rdd-macros + plataformas por feature
│   ├── rdd-core/                 # núcleo: App, DI, middlewares, errores, Repo<T>, puerto DbAdapter, HttpApp, trait Platform
│   ├── rdd-macros/               # proc-macros
│   ├── rdd-axum/                 # plataforma por defecto (features `mcp-http`, `graphql`, `openapi` y `static-files`)
│   ├── rdd-hyper/                # plataforma propia (fase 0.5)
│   ├── rdd-platform-tests/       # suite de conformidad de plataformas (§4.5)
│   ├── rdd-db-tests/             # suite de conformidad de adaptadores (§12.4)
│   ├── rdd-sqlite/               # adaptador SQLite predeterminado (sqlx); `SqliteQueue` con la feature `jobs` (fase 0.14)
│   ├── rdd-postgres/             # adaptador PostgreSQL (sqlx)
│   ├── rdd-mysql/                # adaptador MySQL/MariaDB (sqlx)
│   ├── rdd-mongodb/              # adaptador MongoDB (fase 0.6)
│   ├── rdd-redis/                # adaptador Redis: KV + caché (fase 0.6)
│   ├── rdd-mssql/                # adaptador SQL Server (tiberius-ng, fase 0.6)
│   ├── rdd-cors/                 # middleware CORS
│   ├── rdd-logger/               # middleware de logging / request-id
│   ├── rdd-socket/               # hub de salas y presencia (fase 0.8)
│   ├── rdd-mcp/                  # servidor MCP: JSON-RPC 2.0, stdio y `McpHttp` neutral (fases 0.7 y 0.9)
│   ├── rdd-graphql/              # motor GraphQL propio: esquema, parser, ejecutor, SSE y explorer (fases 0.10–0.11)
│   ├── rdd-openapi/              # documento OpenAPI 3.1, validación de rutas y UI embebida (fase 0.12)
│   ├── rdd-static/               # archivos estáticos: rutas seguras, MIME, caché y SPA (fase 0.13)
│   ├── rdd-jobs/                 # puerto Queue, Job, Worker e InMemoryQueue (fase 0.14)
│   ├── rdd-upload/               # storage de objetos: puerto ObjectStorage, MemoryStorage y adaptadores S3, Azure Blob, GCS y Cloudflare R2 (fase 0.15)
│   ├── rdd-catch/                # captura de errores estilo Sentry: DSN, scope, stores SQL/Memory/Redis, webhooks y dashboard (fase 0.16)
│   ├── rdd-bench/                # arnés interno de rendimiento HTTP y WebSocket (fase 0.12, no se publica)
│   ├── rdd-prisma/               # parser de schema.prisma + generador
│   └── rdd-cli/                  # binario `rdd`
└── todo-app-ddd/                 # app de ejemplo (§25): la genera `rdd new`, miembro del workspace
```

**Por qué hay un crate `rdd-core` y otro `rdd`.** Si el núcleo se llamara `rdd` y además incluyera `rdd-axum` como feature, habría una dependencia circular (`rdd-axum` necesita el núcleo). Por eso el núcleo es `rdd-core` y `rdd` es una **fachada** que lo re-exporta junto con las macros y activa la plataforma por feature. El usuario solo declara `rdd` (y los paquetes opcionales como `rdd-cors`). En crates.io el paquete de la fachada se llama **`rdd-framework`**, porque `rdd` está ocupado por otro crate; la dependencia se declara con `package = "rdd-framework"` y el alias `rdd` mantiene válidas las rutas `::rdd::...` que generan las macros (RA-013).

```toml
# Cargo.toml del usuario
rdd      = { package = "rdd-framework", version = "..." }   # axum + sqlite por defecto (§12.6)
rdd-cors = "..."
rdd-socket = "..."                        # opcional: hub y salas de tiempo real (§10.5)
rdd-mcp  = "..."                          # opcional: servidor MCP por stdio (§10.6, §10.7)
# o, con la fachada y el transporte HTTP de la fase 0.9:
# rdd = { package = "rdd-framework", version = "...", features = ["socket", "mcp-http"] }
# o, con GraphQL de la fase 0.10:
# rdd = { package = "rdd-framework", version = "...", features = ["graphql"] }
# o, con la documentación OpenAPI de la fase 0.12:
# rdd = { package = "rdd-framework", version = "...", features = ["openapi"] }
# o, con archivos estáticos de la fase 0.13:
# rdd = { package = "rdd-framework", version = "...", features = ["static-files"] }
# o, con la cola SQLite de la fase 0.14:
# rdd = { package = "rdd-framework", version = "...", features = ["jobs-sqlite"] }
# o, con la subida de archivos de la fase 0.15 (un adaptador por nube):
# rdd = { package = "rdd-framework", version = "...", features = ["upload-aws"] }
# (`upload-azure`, `upload-gcs` y `upload-r2` para los demás; `upload` a secas da el puerto y MemoryStorage)
# o, con la captura de errores y el dashboard de la fase 0.16:
# rdd = { package = "rdd-framework", version = "...", features = ["catch", "catch-redis", "catch-webhook"] }
uuid     = { version = "1", features = ["v4", "serde"] }   # el id del agregado (§7.2)
# o, sin Axum:
# rdd = { package = "rdd-framework", version = "...", default-features = false, features = ["hyper", "sqlite"] }
```

### 4.2 Dependencias entre crates (RA-010)

```
rdd-macros ──┐
rdd-core ◄───┼── rdd (fachada) ──► [feature axum]   rdd-axum
     ▲       │                 ├─► [feature hyper]  rdd-hyper
     │       │                 ├─► [feature socket] rdd-socket
     │       │                 ├─► [feature mcp]    rdd-mcp
     │       │                 ├─► [feature graphql] rdd-graphql
     │       │                 ├─► [feature openapi] rdd-openapi
     │       │                 ├─► [feature static-files] rdd-static
     │       │                 ├─► [feature jobs]   rdd-jobs
     │       │                 ├─► [feature upload] rdd-upload
     │       │                 └─► [feature catch]  rdd-catch
     ├── rdd-axum, rdd-hyper
     ├── rdd-axum ──► rdd-mcp (solo feature `mcp-http`, RA-020)
     ├── rdd-axum ──► rdd-graphql (solo feature `graphql`, RA-021)
     ├── rdd-axum ──► rdd-openapi (solo feature `openapi`, RA-022)
     ├── rdd-axum ──► rdd-static (solo feature `static-files`, RA-023)
     ├── rdd-axum ──► rdd-catch (solo feature `catch`, RA-026)
     ├── rdd-sqlite ──► rdd-jobs (solo feature `jobs`, RA-024)
     ├── rdd-cors, rdd-logger, rdd-socket, rdd-mcp, rdd-graphql, rdd-openapi, rdd-static, rdd-jobs, rdd-upload, rdd-catch
     ├── rdd-sqlite, rdd-postgres, rdd-mysql, rdd-mongodb, rdd-redis, rdd-mssql
     ├── rdd-platform-tests ──► (dev) cada plataforma
     └── rdd-db-tests ────────► (dev) cada adaptador
rdd-prisma ──► rdd-cli
rdd-bench ──► rdd-axum (herramienta interna, nadie depende de ella)
```

| Crate | Puede depender de | NO DEBE depender de |
|---|---|---|
| `rdd-core` | `http`, `bytes`, `futures`, `tokio`, `serde`, `serde_json`, `tracing`, `uuid`, `thiserror`, `anyhow` | `axum`, `hyper`, `tower-http`, cualquier plataforma, **cualquier driver de BD** (`sqlx`, `mongodb`, `redis`, `tiberius`), Prisma, Node |
| `rdd-macros` | `syn`, `quote`, `proc-macro2`, crate de diagnósticos | `rdd-core` |
| `rdd` | `rdd-core`, `rdd-macros`, plataformas, adaptadores, `rdd-socket`, `rdd-mcp`, `rdd-graphql`, `rdd-openapi`, `rdd-static`, `rdd-jobs`, `rdd-upload` y `rdd-catch` (opcionales por feature) | — |
| `rdd-sqlite` | `rdd-core`, `sqlx` (feature SQLite), `tokio`, `anyhow`; `rdd-jobs` solo con la feature `jobs` | cualquier otro adaptador, cualquier plataforma |
| `rdd-axum` | `rdd-core`, `axum` (con la feature `ws`), `tower`, `tower-http`; `rdd-mcp` solo con la feature `mcp-http`; `rdd-graphql` solo con la feature `graphql`; `rdd-openapi` solo con la feature `openapi`; `rdd-static` solo con la feature `static-files`; `rdd-catch` solo con la feature `catch` | `rdd-hyper` |
| `rdd-hyper` | `rdd-core`, `hyper`, `hyper-util` | `rdd-axum`, `axum` |
| `rdd-cors`, `rdd-logger` | `rdd-core`, `http`, `bytes`, `serde`, `thiserror`, `toml`, `tracing` | `axum`, `hyper`, `tower`, `tower-http`, cualquier plataforma |
| `rdd-socket` | `rdd-core`, `serde`, `serde_json`, `bytes`, `tokio`, `tracing`, `thiserror` | `axum`, `hyper`, `tower`, `tokio-tungstenite`, cualquier plataforma, cualquier driver de BD |
| `rdd-mcp` | `rdd-core`, `serde`, `serde_json`, `tokio`, `tokio-util`, `tracing`, `thiserror`, `anyhow` | `axum`, `hyper`, `tower`, `tokio-tungstenite`, cualquier plataforma, cualquier driver de BD, `rdd-cli` |
| `rdd-graphql` | `rdd-core`, `serde`, `serde_json`, `bytes`, `tokio`, `tokio-util`, `tracing`, `thiserror`, `anyhow` | `axum`, `hyper`, `tower`, `tokio-tungstenite`, cualquier plataforma, cualquier driver de BD, `rdd-cli` |
| `rdd-openapi` | `rdd-core`, `serde`, `serde_json`, `bytes`, `anyhow` | `axum`, `hyper`, `tower`, cualquier plataforma, cualquier driver de BD, `rdd-cli` |
| `rdd-static` | `rdd-core`, `anyhow`, `bytes`, `mime_guess`, `tokio` (feature `fs`) | `axum`, `hyper`, `tower`, `tower-http`, cualquier plataforma, cualquier driver de BD, `rdd-cli` |
| `rdd-jobs` | `rdd-core`, `serde`, `serde_json`, `tokio`, `tracing`, `anyhow` | `axum`, `hyper`, `tower`, cualquier plataforma, cualquier driver de BD (`sqlx`, `mongodb`, `redis`, `tiberius`), `rdd-sqlite`, `rdd-cli` |
| `rdd-upload` | `rdd-core`, `bytes`, `tokio`, `tracing`, `anyhow`, `thiserror`, `percent-encoding` (codificación de `ObjectKey`, con o sin adaptadores); con las features `aws`/`azure`/`gcp`, además `hyper` y `hyper-util` (cliente), `hyper-rustls` con `rustls` y `webpki-roots`, `http`, `http-body-util`, `hmac`, `sha2`, `hex`, `base64` y `chrono` | `axum`, `tower`, `tower-http`, cualquier plataforma, cualquier driver de BD (`sqlx`, `mongodb`, `redis`, `tiberius`), los SDK de nube (`aws-sdk-s3`, `azure_storage_*`, `google-cloud-*`), `rdd-cli` |
| `rdd-catch` | `rdd-core`, `serde`, `serde_json`, `bytes`, `tokio`, `tracing`, `anyhow`, `thiserror`, `uuid`, `sha2`, `hex` (huella de agrupación); con la feature `redis`, además el cliente RESP propio sobre `tokio::net` (sin crate `redis`); con las features `http`/`webhook`, además `hyper` y `hyper-util` (cliente), `hyper-rustls` con `rustls` y `webpki-roots`, `http`, `http-body-util` y `hmac` | `axum`, `tower`, `tower-http`, cualquier plataforma, cualquier driver de BD (`sqlx`, `mongodb`, `redis`, `tiberius`), el SDK `sentry` y su servidor, `rdd-cli` |
| `rdd-bench` | `rdd-core`, `rdd-axum` (con `ws`), `hyper`, `hyper-util`, `http`, `http-body-util`, `tokio-tungstenite`, `serde`, `serde_json`, `tokio`, `bytes`, `futures`, `anyhow`, `tracing` | cualquier crate del framework (es una herramienta interna; no se publica ni lo usa ningún otro crate) |
| `rdd-postgres`, `rdd-mysql` | `rdd-core`, `sqlx` (feature del motor), `tokio`, `anyhow` | cualquier otro adaptador, cualquier plataforma |
| `rdd-mongodb` | `rdd-core`, `mongodb`, `tokio`, `anyhow` | `sqlx`, cualquier otro adaptador |
| `rdd-redis` | `rdd-core`, cliente Redis, `tokio`, `anyhow` | `sqlx`, cualquier otro adaptador |
| `rdd-mssql` | `rdd-core`, `tiberius-ng`, `bb8`, `tokio-util`, `anyhow` | `sqlx`, cualquier otro adaptador |
| `rdd-platform-tests` | `rdd-core`; las plataformas y `tokio-tungstenite` (cliente WS para C-13 a C-16) como `dev-dependencies` (⚠️ V17) | — |
| `rdd-db-tests` | `rdd-core`, `uuid`, `serde_json`; `tokio` como `dev-dependency` | cualquier adaptador, cualquier driver |
| `rdd-prisma` | `serde`, `thiserror` | `axum`, `sqlx`, `rdd-core` |
| `rdd-cli` | `rdd-prisma`, `clap`, `sqlx` (Any, migraciones SQLite/PostgreSQL), `tokio`, `toml`, `dotenvy` | `rdd-core` (el CLI no enlaza el framework) |

`anyhow` entra en los adaptadores porque `Error::internal` recibe un `anyhow::Error`
(RF-042): así el error del driver se conserva como fuente en vez de aplanarse a
texto. La suite de conformidad va en la dirección contraria a la que sugería su
nombre: **cada adaptador depende de `rdd-db-tests` como `dev-dependency`**, nunca al
revés, para que la suite no arrastre ningún driver.

`serde`, `toml` y `tracing` entran en `rdd-cors` y `rdd-logger` porque RF-151 les
manda leer **su propia sección** de `rdd.toml`: sin un parser de TOML no pueden
hacerlo, y el núcleo no lleva uno (§4.2, RA-014). `tracing` es además lo que exige
RF-091. `http` y `bytes` son los tipos neutros de §4.3 —los mismos que usa el
núcleo para `Request`/`Response`— y `thiserror` deriva el error de configuración;
ninguno arrastra una plataforma. «Depender solo de `rdd-core`» (RF-095) se refiere
a los crates del framework: lo que no puede entrar es ninguna plataforma ni Tower,
que es el objetivo real de RA-011 y de ADR-13. `rdd-socket` cae del lado del hub: su
trabajo es salas y presencia con canales de Tokio, y todo lo que toca el protocolo
WebSocket (tramas, 101, ping/pong) vive en la plataforma, así que su lista prohibida
incluye `tokio-tungstenite` igual que `axum` (RA-017). `rdd-mcp` cae del mismo
lado: implementa JSON-RPC y el framing de líneas, y los clientes MCP son procesos
locales que hablan por tuberías, así que no necesita red, plataforma ni driver
(RA-018). La fase 0.9 no cambia eso: `McpHttp` vive en `rdd-mcp` y usa los tipos
neutros de `rdd_core::http`; el transporte real (cuerpo de Axum, `Body::from_stream`
para SSE) lo pone `rdd-axum` con la feature `mcp-http`. La dependencia va en una
sola dirección —`rdd-axum` → `rdd-mcp`— y nunca al revés (RA-020). `rdd-graphql`
sigue la misma regla por la misma razón (RA-021): el motor, el parser, la
introspección, el formato SSE y el explorer viven en el crate neutral, y el
montaje HTTP —cuerpo de Axum, `Body::from_stream` para el stream SSE— lo hace
`rdd-axum` con la feature `graphql`. Tampoco implementa un servidor WebSocket ni
depende de él: las suscripciones viajan por el mismo SSE (§10.9, ADR-28).
`rdd-openapi` cierra la misma secuencia (RA-022): el modelo del documento, el
builder, la validación de rutas, el JSON y el HTML de la UI viven en un crate
neutral que solo usa `rdd_core::http`; el montaje —leer el cuerpo, `prepare` y
traducir la respuesta— lo pone `rdd-axum` con la feature `openapi`. `rdd-bench`
es la excepción declarada: no es un crate del framework, es una herramienta
interna que depende de `rdd-axum` para medir la plataforma completa y ningún
crate depende de ella (ADR-31).

`rdd-static` sigue la misma secuencia que los tres montajes anteriores (RA-023):
la resolución de rutas, la prevención de traversal, el MIME, el ETag, la caché,
el índice y el fallback de SPA viven en un crate neutral que solo usa
`rdd_core::http` y el sistema de archivos; el montaje —leer el cuerpo con
límite, ejecutar `prepare`, traducir la respuesta y devolver el 404 canónico en
un fallo— lo pone `rdd-axum` con la feature `static-files`. `mime_guess` entra
solo en `rdd-static` porque la plataforma no debe elegir tipos MIME ni arrastrar
`tower-http` para algo que es una tabla por extensión. El crate no vigila el
directorio ni empaqueta los archivos: lee el archivo en cada petición (ADR-32).

La cola de trabajos repite el reparto una vez más: `rdd-jobs` define el puerto
`Queue`, el contrato `Job`, el `Worker` y una `InMemoryQueue` para pruebas, sin
conocer ningún motor; `rdd-sqlite` implementa `SqliteQueue` con la feature `jobs`
y solo traduce el puerto a SQL (§10.12). La app compone el `Worker` con sus
handlers y lo ejecuta junto al servidor; ni el router ni `HttpApp` saben que
existe una cola. `rdd-hyper` no arrastra `rdd-jobs` y un adaptador Redis futuro
entra por el mismo puerto sin tocar `Worker` ni los handlers (RA-024, ADR-33).

El storage de objetos cierra la misma secuencia (RA-025): `rdd-upload` define el
puerto `ObjectStorage`, la política de claves y un `MemoryStorage`, y sus cuatro
adaptadores traducen ese puerto a la API REST de cada nube. La diferencia con los
crates anteriores es que aquí hace falta salir a la red, y eso **no** convierte a
`rdd-upload` en una plataforma: `hyper` se usa como **cliente** HTTP/1.1 con TLS
de `rustls`, nunca como servidor, y ninguna plataforma depende de él. Las firmas
se construyen con `hmac` y `sha2` —no hay criptografía propia— y las cuatro nubes
comparten el mismo modelo de objeto, el mismo transporte y la misma política de
claves, así que viven en un solo crate con una feature por proveedor en vez de
tres crates que triplicarían lo común (ADR-34). R2 reutiliza el firmador SigV4 de
S3 porque su API es compatible. GCS se firma con una clave HMAC
de interoperabilidad y el algoritmo V4 (`GOOG4-HMAC-SHA256`), que reutiliza el
firmador de S3; una cuenta de servicio JSON exigiría firmar JWT RS256 y canjear
un token OAuth2, y eso queda fuera (§2.2). Los SDK oficiales se descartaron: no
estaban en la caché offline al planificar la fase, arrastran su propio stack
HTTP/TLS y sus tres modelos de error, y el subconjunto que necesita el puerto son
cuatro operaciones sobre REST (⚠️ V29, V30).

La captura de errores repite la forma de los montajes anteriores, con una
diferencia: el cliente y el dashboard viven en el mismo crate. `rdd-catch` define
el modelo del evento, el DSN, el scope, el puerto `CatchStore` y los stores SQL,
de memoria y Redis, y compone la respuesta HTTP del dashboard; `rdd-axum` solo
monta el prefijo `/rdd-catch` con la feature `catch` (RA-026). El store SQL usa
el puerto `DbAdapter` del núcleo, así que el mismo código sirve para SQLite,
PostgreSQL y los demás motores de §12 sin que `rdd-catch` dependa de un driver
(RA-026). El adaptador Redis se
escribe a mano sobre RESP2 porque el crate `redis` no estaba en la caché offline
y el subconjunto que usa el store son siete comandos; `rediss://`, el clúster y
Sentinel quedan fuera (§2.2, ⚠️ V31). El dashboard es otra UI Vue 3 + shadcn-vue
con el tema «oxide forge» compilada a un único HTML embebido, igual que el
explorer y `/api-docs` (ADR-29, ADR-30, ADR-35).

| ID | Requisito |
|---|---|
| RA-011 | `rdd-core`, `rdd-cors` y `rdd-logger` NO DEBEN tener a `axum` ni `hyper` en su árbol de dependencias. CI DEBE verificarlo (`cargo tree -p rdd-core` y regla `bans` de `cargo-deny`). |
| RA-012 | Las plataformas NO DEBEN depender entre sí. |
| RA-013 | Las macros generan rutas absolutas `::rdd::...` (RN-012); por tanto todo proyecto de usuario depende de `rdd` (la fachada), nunca solo de `rdd-core`. |
| RA-014 | `rdd-core` NO DEBE tener ningún driver de base de datos en su árbol de dependencias. El puerto `DbAdapter` (§12.1) es lo único que el núcleo conoce. CI DEBE verificarlo igual que RA-011. |
| RA-015 | Los adaptadores NO DEBEN depender entre sí, ni de plataforma alguna. Cada uno depende de `rdd-core` y de su driver. |
| RA-016 | Todo adaptador publicado DEBE pasar `rdd-db-tests` (§12.4) contra un servidor real de su motor. Un adaptador sin servidor donde verificarse NO se publica: queda como verificación pendiente en §22. |
| RA-017 | `rdd-socket` NO DEBE depender de ninguna plataforma, de Tower, de `tokio-tungstenite` ni de un driver de BD: solo de `rdd-core` y crates neutrales. El puerto de actualización vive en `rdd-core` (§10.4) y NO DEBE introducir `axum`, `hyper` ni `tokio-tungstenite` en su árbol (RA-011). CI DEBE verificarlo con `cargo tree -p rdd-core` y `cargo tree -p rdd-socket`. |
| RA-018 | `rdd-mcp` NO DEBE depender de ninguna plataforma, de Tower, de un cliente o servidor WebSocket ni de un driver de BD: solo de `rdd-core` y crates neutrales. El protocolo y los transportes no usan el router de ningún servidor: stdio no abre puertos (§10.7) y `McpHttp` (§10.8) solo consume y produce los tipos de `rdd_core::http`. CI DEBE verificarlo con `cargo tree -p rdd-mcp`. |
| RA-021 | La dependencia entre `rdd-axum` y `rdd-graphql` va en una sola dirección: `rdd-axum` PUEDE depender de `rdd-graphql` con la feature `graphql`, y `rdd-graphql` NO DEBE depender de `rdd-axum`, de `rdd-hyper` ni de ningún crate de plataforma, de Tower, de `tokio-tungstenite` ni de un driver de BD: solo de `rdd-core` y crates neutrales. El documento GraphQL, el ejecutor y el explorer no tocan el router de ningún servidor; `GraphqlHttp` (§10.9) solo consume y produce los tipos de `rdd_core::http`. La fachada declara `graphql = ["dep:rdd-graphql", "rdd-axum/graphql"]`, así que activarla sin `axum` es un error de compilación claro (RP-012). CI DEBE verificar `cargo tree -p rdd-graphql` (sin plataformas) y `cargo tree -p rdd-hyper -e features` (sin `rdd-graphql`). |
| RA-020 | La dependencia entre `rdd-axum` y `rdd-mcp` va en una sola dirección: `rdd-axum` PUEDE depender de `rdd-mcp` con la feature `mcp-http`, y `rdd-mcp` NO DEBE depender de `rdd-axum`, de `rdd-hyper` ni de ningún crate de plataforma. La fachada declara `mcp-http = ["mcp", "axum/mcp-http"]`, así que activarla sin `axum` es un error de compilación claro (RP-012). CI DEBE verificar `cargo tree -p rdd-mcp` (sin plataformas) y `cargo tree -p rdd-hyper -e features` (sin `rdd-mcp`). |
| RA-022 | La dependencia entre `rdd-axum` y `rdd-openapi` va en una sola dirección: `rdd-axum` PUEDE depender de `rdd-openapi` con la feature `openapi`, y `rdd-openapi` NO DEBE depender de `rdd-axum`, de `rdd-hyper` ni de ningún crate de plataforma, de Tower ni de un driver de BD: solo de `rdd-core` y crates neutrales. El documento, el builder, la validación de rutas y el HTML de la UI no tocan el router; `OpenApiHttp` (§10.10) solo consume y produce los tipos de `rdd_core::http`. La fachada declara `openapi = ["dep:rdd-openapi", "rdd-axum/openapi"]`, así que activarla sin `axum` es un error de compilación claro (RP-012). CI DEBE verificar `cargo tree -p rdd-openapi` (sin plataformas) y `cargo tree -p rdd-hyper -e features` (sin `rdd-openapi`). `rdd-bench` es una herramienta interna que ningún crate del framework usa (ADR-31). |
| RA-023 | La dependencia entre `rdd-axum` y `rdd-static` va en una sola dirección: `rdd-axum` PUEDE depender de `rdd-static` con la feature `static-files`, y `rdd-static` NO DEBE depender de `rdd-axum`, de `rdd-hyper` ni de ningún crate de plataforma, de Tower, de `tower-http` ni de un driver de BD: solo de `rdd-core` y crates neutrales (`anyhow`, `bytes`, `mime_guess`, `tokio` con `fs`). La resolución de rutas, el MIME, la caché y el SPA no tocan el router; `StaticFiles::handle` (§10.11) solo consume y produce los tipos de `rdd_core::http`. La fachada declara `static-files = ["dep:rdd-static", "rdd-axum/static-files"]`, así que activarla sin `axum` es un error de compilación claro (RP-012). CI DEBE verificar `cargo tree -p rdd-static` (sin plataformas) y `cargo tree -p rdd-hyper -e features` (sin `rdd-static`). |
| RA-024 | `rdd-jobs` NO DEBE depender de ninguna plataforma, de Tower, de un driver de BD ni de `rdd-sqlite`: solo de `rdd-core` y crates neutrales (`serde`, `serde_json`, `tokio`, `tracing`, `anyhow`). El puerto `Queue`, el `Worker` y la `InMemoryQueue` no tocan SQL ni el router. La dependencia con el motor va en una sola dirección: `rdd-sqlite` PUEDE depender de `rdd-jobs` con la feature `jobs` y NO al revés; ningún otro adaptador lo arrastra. La fachada declara `jobs = ["dep:rdd-jobs"]` y `jobs-sqlite = ["jobs", "sqlite", "rdd-sqlite/jobs"]`; `jobs-sqlite` sin `sqlite` es imposible por construcción y `rdd-hyper` no arrastra `rdd-jobs`. CI DEBE verificar `cargo tree -p rdd-jobs` (sin plataformas ni drivers), `cargo tree -p rdd-sqlite -e features` (sin plataformas) y `cargo tree -p rdd-hyper -e features` (sin `rdd-jobs`). |
| RA-025 | `rdd-upload` NO DEBE depender de ninguna plataforma, de Tower, de `tower-http`, de un driver de BD ni de un SDK de nube: el puerto, `MemoryStorage` y los cuatro adaptadores solo usan crates neutrales y, con las features `aws`/`azure`/`gcp`/`r2`, el **cliente** HTTP `hyper` + `hyper-rustls` (nunca un servidor). Ninguna plataforma DEBE depender de `rdd-upload`: solo la fachada lo reexporta. La fachada declara `upload = ["dep:rdd-upload"]`, `upload-aws = ["upload", "rdd-upload/aws"]`, `upload-azure = ["upload", "rdd-upload/azure"]`, `upload-gcs = ["upload", "rdd-upload/gcp"]` y `upload-r2 = ["upload", "rdd-upload/r2"]`. CI DEBE verificar `cargo tree -p rdd-upload` (sin plataformas, drivers ni SDKs), `cargo tree -p rdd-axum -e features` y `cargo tree -p rdd-hyper -e features` (sin `rdd-upload`). |
| RA-026 | La dependencia entre `rdd-axum` y `rdd-catch` va en una sola dirección: `rdd-axum` PUEDE depender de `rdd-catch` con la feature `catch`, y `rdd-catch` NO DEBE depender de `rdd-axum`, de `rdd-hyper` ni de ningún crate de plataforma, de Tower ni de un driver de BD: solo de `rdd-core` y crates neutrales. El cliente RESP del store Redis es propio (no el crate `redis`), y el cliente HTTP de `http`/`webhook` es saliente, nunca un servidor. `CatchHttp` (§10.14) solo consume y produce los tipos de `rdd_core::http`; el dashboard no conoce el router. La fachada declara `catch = ["dep:rdd-catch", "rdd-axum/catch"]`, `catch-redis = ["catch", "rdd-catch/redis"]` y `catch-webhook = ["catch", "rdd-catch/webhook"]`. CI DEBE verificar `cargo tree -p rdd-catch` (sin plataformas, drivers ni SDK de Sentry) y `cargo tree -p rdd-axum -e features` / `-p rdd-hyper -e features` (sin `rdd-catch`). |

### 4.3 Stack tecnológico

| Necesidad | Elección | Dónde | Razón |
|---|---|---|---|
| Runtime async | `tokio` | núcleo | Estándar de facto (ADR-11). |
| Tipos HTTP | crate `http` (`Method`, `StatusCode`, `HeaderMap`, `Request`, `Response`) + `bytes` | núcleo | Neutrales: los comparten Axum, hyper y Tower. |
| Plataforma por defecto | `axum` (⚠️ V1) | `rdd-axum` | Router y servidor maduros. |
| Plataforma propia | `hyper` + `hyper-util` (⚠️ V9) | `rdd-hyper` | Control total, valida la abstracción. |
| Capas Tower | `tower`, `tower-http` | solo `rdd-axum` | Opcionales vía `AxumPlatform::layer` (RF-089). |
| Puerto de persistencia | `DbAdapter` propio (§12.1) | núcleo | Sin drivers: el núcleo no conoce ningún motor (RA-014). |
| SQLite / PostgreSQL / MySQL | `sqlx` 0.9 | `rdd-sqlite`, `rdd-postgres`, `rdd-mysql` | Async, sin ORM pesado; SQLite es el adaptador predeterminado para proyectos locales. |
| MongoDB | `mongodb` 3.x (oficial) | `rdd-mongodb` | Driver oficial async. Documental: no hay SQL ni `JOIN`. |
| Redis | cliente async (⚠️ V13) | `rdd-redis` | KV: agregados simples por clave + caché/sesiones. |
| SQL Server | `tiberius-ng` 0.13 + `bb8` (⚠️ V12) | `rdd-mssql` | `sqlx` eliminó MSSQL en 0.7 y `tiberius` original está sin mantenimiento. |
| Serialización | `serde`, `serde_json` | núcleo | Estándar. |
| Transporte WebSocket | `axum` con feature `ws` (⚠️ V16) | `rdd-axum`, feature `ws` que activa `rdd/socket` | La plataforma traduce el upgrade; el núcleo no conoce tramas (§10.4, ADR-19). |
| Hub de tiempo real | propio: salas y canales `tokio::sync` | `rdd-socket` | Salas y presencia locales al proceso; sin broker externo (§2.2, ADR-19). |
| Protocolo MCP | JSON-RPC 2.0 implementado a mano sobre `serde_json` | `rdd-mcp` | Sin SDK oficial ni `schemars` (⚠️ V18): son pocos mensajes y los códigos de error quedan bajo control (§10.6, ADR-20). |
| Transporte MCP | stdio: un mensaje JSON por línea | `rdd-mcp` | Es lo que hablan los clientes locales (Claude Desktop, MCP Inspector) sin abrir un puerto (§10.7, ADR-21). |
| Transporte MCP HTTP | `McpHttp` neutral en `rdd-mcp` + montaje y SSE en `rdd-axum` (feature `mcp-http`) | `rdd-mcp`, `rdd-axum` | El protocolo sigue sin conocer el servidor (ADR-23); la plataforma solo traduce cuerpo y vuelca la cola SSE con `Body::from_stream` (⚠️ V20). |
| Sesiones MCP HTTP | mapa en memoria con TTL y tope | `rdd-mcp` | `Mcp-Session-Id`, cancelación entre POSTs y autorización por petición sin almacén externo (ADR-24). |
| Cancelación y progreso MCP | `tokio-util` (`CancellationToken`) + `mpsc` | `rdd-mcp` | `notifications/cancelled` y `notifications/progress` sin traer el SDK (RF-211, RF-212). |
| Esquema de entrada de las tools | `serde_json::Value` escrito a mano | `rdd-mcp` | El `inputSchema` es parte del contrato MCP y se publica tal cual (§10.6, ⚠️ V18). |
| Motor GraphQL | propio: lexer, parser del documento, validación, ejecución e introspección sobre `serde_json` | `rdd-graphql` | Ningún motor entra en la caché offline (⚠️ V22) y el subconjunto es acotado; escribirlo deja los errores y la introspección bajo el contrato (§10.9, ADR-26). |
| Esquema GraphQL | macros `#[derive(GraphqlObject)]`, `#[derive(GraphqlInput)]` y `#[graphql_object(...)]` | `rdd-macros` / `rdd-graphql` | El tipo Rust es el esquema: sin SDL aparte ni codegen en build, y un nombre duplicado es un diagnóstico de compilación (§10.9, ADR-27). |
| Suscripciones GraphQL | SSE (`event: next` / `event: complete`) sobre una cola `tokio::sync::mpsc` | `rdd-graphql` + `rdd-axum` | El hub de §10.5 ya es un `mpsc`; el subprotocolo `graphql-transport-ws` exigiría un transporte WS nuevo y no aporta nada al cliente SSE (§10.9, ADR-28). |
| Explorer GraphQL | App Vue 3 + TypeScript + Tailwind + shadcn-vue + CodeMirror, compilada con Vite a un único HTML con JS/CSS inline | `rdd-graphql` | El runtime sigue sin CDN ni peticiones externas: el artefacto es un solo HTML embebido con `include_str!`; la cadena de build vive fuera del binario y el artefacto se commitea (ADR-29). |
| Documento OpenAPI | tipos propios en `rdd-openapi` sobre `serde`/`serde_json` | `rdd-openapi` | Ningún crate de OpenAPI está en la caché offline y el subconjunto 3.1 que servimos es corto; escribirlo deja validación y errores bajo el contrato (§10.10, ADR-30). |
| UI de la documentación | Vue 3 + TypeScript + Tailwind + shadcn-vue + Lucide con el tema «oxide forge», compilada con Vite a un único HTML | `rdd-openapi/ui` | Mismo stack y misma paleta que el explorer; el artefacto se embebe con `include_str!` y no usa CDN ni `eval` (§10.10, ADR-30). |
| Arnés de rendimiento | `hyper` con keep-alive y `tokio-tungstenite` contra un `AxumPlatform` real en puerto efímero | `rdd-bench` | Mide el camino HTTP y el canal completos —router, cadena de middlewares y transporte—, no funciones aisladas; el informe es reproducible y versionado (§20, ADR-31). |
| Archivos estáticos | `tokio::fs` para leer el archivo pedido y `mime_guess` para el `Content-Type` por extensión | `rdd-static` | Lectura en tiempo de petición, sin empaquetar ni vigilar el directorio; la tabla MIME es una dependencia pequeña y evita que la plataforma elija tipos (§10.11, ADR-32). |
| Cola de trabajos | puerto `Queue` + `Worker` sobre `tokio`; `SqliteQueue` con `sqlx` (una sentencia `UPDATE … RETURNING` por reserva), WAL y `busy_timeout` | `rdd-jobs`, `rdd-sqlite` (feature `jobs`) | La semántica vive en un crate neutral y el motor solo persiste; SQLite da durabilidad local sin infraestructura nueva y deja Redis como adaptador posterior (§10.12, ADR-33). |
| Storage de objetos | puerto `ObjectStorage` propio + REST firmado a mano (`AWS4-HMAC-SHA256` para S3, `SharedKey` para Azure Blob y `GOOG4-HMAC-SHA256` para GCS) | `rdd-upload` | Los SDK oficiales de las tres nubes no estaban en la caché offline y arrastran su propio stack HTTP/TLS y su modelo de error; las tres APIs son REST y cuatro operaciones caben en un crate neutral (§10.13, ADR-34). |
| Primitivas de firma | `hmac`, `sha2`, `hex`, `base64` y `chrono`; la codificación por segmento de `ObjectKey` usa `percent-encoding` como dependencia base | `rdd-upload` (firma, con features de nube) | HMAC-SHA256, codificación canónica y sellos UTC son todo lo que piden las tres firmas; no se implementa criptografía propia. |
| Cliente HTTP saliente | `hyper` 1.x (cliente legacy de `hyper-util`) + `hyper-rustls` con `rustls` (proveedor `ring`) y raíces de `webpki-roots` | `rdd-upload` (features de nube) | Un solo cliente HTTP/1.1 con TLS para las tres nubes y `http://` para emuladores, sin OpenSSL ni `reqwest` (⚠️ V29). |
| Errores | `thiserror` + `anyhow` (interno) | núcleo | Errores tipados en el borde, contexto interno. |
| Trazas | `tracing`, `tracing-subscriber` | núcleo | Estándar. |
| IDs | `uuid` | núcleo | Estándar. |
| Macros | `syn`, `quote`, `proc-macro2`, crate de diagnósticos (⚠️ V6) | `rdd-macros` | Diagnósticos claros. |
| CLI y migraciones | `clap`, `sqlx` (Any, SQLite/PostgreSQL), `tokio`, `toml` | `rdd-cli` | `rdd migrate` ejecuta SQL versionado antes del despliegue. |
| Esquema/migraciones | `sqlx` 0.9 para migraciones versionadas runtime; Prisma CLI para schema y generación | `rdd-cli` / herramienta externa | `rdd migrate` aplica SQL versionado; Prisma continúa según §13. |

### 4.4 Interfaz de plataforma (modelo "adaptador sobre el router del servidor")

El núcleo define **qué** es una aplicación HTTP (rutas como datos, con middlewares ya compuestos). La plataforma solo sabe **servirla**.

```rust
// rdd-core
pub type Request   = http::Request<bytes::Bytes>;     // cuerpo ya en memoria (RP-002)
pub type Response  = http::Response<bytes::Bytes>;
pub type BoxHandler = Arc<dyn Fn(Request) -> BoxFuture<'static, Response> + Send + Sync>;

pub struct RouteDef {
    pub method:  Method,
    pub path:    String,              // SIEMPRE sintaxis "/:id" (RP-003); es `String` porque la
                                      // ruta final es `prefijo + ruta` y se calcula al montar (RF-051)
    pub handler: BoxHandler,          // incluye su cadena completa de middlewares
}

pub struct Limits {
    pub body_limit_bytes: usize,      // RF-017
    pub shutdown_grace:   Duration,   // RP-009
    pub socket_message_limit_bytes: usize, // RF-196; 1 MiB por defecto
    pub socket_outbound_queue: usize,      // RF-196; 64 mensajes por defecto
}

pub struct HttpApp {
    pub routes:   Vec<RouteDef>,
    pub upgrades: Vec<UpgradeDef>,    // canales de actualización (§10.4); vacío si no hay realtime
    pub fallback: BoxHandler,         // decide 404 o 405 (RP-007); también envuelto por middlewares globales
    pub limits:   Limits,
}

/// Resultado de la cadena global para una petición fuera de la tabla de rutas (RP-028).
pub enum Prepared {
    Continue(Request),   // la cadena terminó; `req` lleva contenedor y extensiones
    Reject(Response),    // CORS, un middleware o un `Error` ya produjeron la respuesta
}

impl HttpApp {
    /// Enrutado y ejecución sin servidor: usado por TestApp y por plataformas sin router propio (RP-014).
    pub async fn dispatch(&self, req: Request) -> Response;
    /// Cadena global + contenedor para un punto de entrada fuera de la tabla:
    /// `negotiate` (§10.4) y el montaje de `/mcp` (§10.8).
    pub async fn prepare(&self, req: Request) -> Prepared;
    /// Handshake de un canal de actualización: `prepare`, `authorize` y `101` (RP-024).
    pub async fn negotiate(&self, req: Request) -> Negotiation;
}

pub trait Platform: Send + 'static {
    fn name(&self) -> &'static str;
    /// ¿Transporta canales de §10.4? Si es `false`, el handshake se rechaza con 501 (RP-027).
    fn supports_upgrades(&self) -> bool { false }
    fn serve(self, app: HttpApp, listener: tokio::net::TcpListener, shutdown: ShutdownSignal)
        -> BoxFuture<'static, Result<()>>;
}
```

`App::run(addr)` usa la plataforma por defecto; `App::run_on(plataforma, addr)` usa la indicada:

```rust
App::new().module(tasks::module()).run("0.0.0.0:3000").await;                          // Axum (feature por defecto)
App::new().module(tasks::module()).run_on(HyperPlatform::new(), "0.0.0.0:3000").await; // plataforma propia
```

**Reparto de responsabilidades**

| Lo hace el núcleo (idéntico en toda plataforma) | Lo hace la plataforma |
|---|---|
| Composición y orden de los middlewares | Registrar/ejecutar las rutas con el router del servidor |
| Extractores (`Json`, `Path`, `Query`, servicios) | Traducir `/:id` a la sintaxis de su router y rellenar `PathParams` |
| DI y conversión de `Error` a respuesta (Problem Details) | Aceptar conexiones y leer cuerpos con límite |
| Respuestas 404/405/413 (cuerpos y formato) | Normalizar la barra final antes de enrutar |
| Captura de `panic` por handler | Drenar peticiones en curso al apagar |
| Handshake WebSocket: cadena global, `authorize` y 401/403 en Problem Details (§10.4) | Completar el 101 y traducir tramas a `SocketMessage` (RP-025) |
| Límite de mensaje y cola de salida del canal (RF-196) | Cerrar 1009/1013 y 1001 al apagar (RP-026) |
| Puntos de entrada fuera de la tabla: cadena global y petición preparada (RP-028) | Montar `/mcp`, leer el cuerpo y volcar SSE (RP-029) |
| Documento, validación, ejecución, introspección, stream SSE y HTML del explorer de GraphQL (§10.9) | Montar `/graphql`: leer el cuerpo, devolver el HTML ya generado y volcar el stream SSE (RP-030, RP-031) |
| Documento OpenAPI, validación de rutas, JSON y HTML de la UI (§10.10) | Montar `/api-docs` y sus alias: leer el cuerpo, ejecutar `prepare` y servir HTML o JSON (RP-032) |
| Resolución segura del directorio, MIME, ETag, caché, índice y SPA (§10.11) | Montar el prefijo: registrar el subárbol, leer el cuerpo con límite, ejecutar `prepare` y traducir la respuesta (RP-033) |
| Captura, agrupación, métricas, ingesta por DSN y HTML del dashboard (§10.14) | Montar `/rdd-catch`: leer el cuerpo con límite, ejecutar `prepare`, aplicar `authorize` y traducir la respuesta (RP-034) |
| Abrir el `TcpListener` y capturar señales (`SIGTERM`, `Ctrl+C`) | Servir sobre el `TcpListener` recibido |

**Requisitos de plataforma**

| ID | Requisito |
|---|---|
| RP-001 | El núcleo NO DEBE conocer ninguna plataforma concreta (RA-011). |
| RP-002 | `Request` y `Response` son `http::Request<Bytes>` / `http::Response<Bytes>`. El cuerpo se lee completo en memoria, respetando el límite (RP-006). El streaming queda fuera de 0.x (ADR-12). |
| RP-003 | Las rutas se declaran con `/:nombre`. La plataforma DEBE traducir esa sintaxis a la de su router y DEBE insertar los parámetros capturados en `req.extensions()` como `PathParams`. La traducción es un detalle interno de la plataforma (esto resuelve V1 sin afectar al usuario). |
| RP-004 | Los handlers son **infalibles** a este nivel: el núcleo ya convirtió todo `Error` en `Response`. La plataforma NO DEBE inspeccionar ni reescribir respuestas de handlers. |
| RP-005 | La plataforma NO DEBE reordenar ni insertar middlewares *entre* los de `rdd`. Solo puede envolver el conjunto completo por fuera (RF-089). |
| RP-006 | Si el cuerpo supera `limits.body_limit_bytes`, la plataforma DEBE responder `413` en formato Problem Details (`HttpApp::payload_too_large()`) sin leer el resto del cuerpo, antes de invocar al handler. |
| RP-007 | Si ninguna ruta coincide, la plataforma DEBE invocar `fallback`. Si la ruta existe con otros métodos, DEBE añadir `AllowedMethods(Vec<Method>)` a las extensiones; el `fallback` decide entre 404 y 405 (con cabecera `Allow`). |
| RP-008 | La plataforma DEBE tratar `/tasks/` y `/tasks` como la misma ruta (RF-018). |
| RP-009 | Al completarse `ShutdownSignal`, la plataforma DEBE dejar de aceptar conexiones nuevas y esperar a las peticiones en curso hasta `shutdown_grace` (por defecto 30 s); pasado ese plazo, DEBE cerrar. |
| RP-010 | Un fallo de una conexión individual NO DEBE detener el servidor. |
| RP-011 | Las capacidades específicas de un servidor (p. ej. capas Tower) DEBEN exponerse como opciones del constructor de la plataforma, nunca en `App`. |
| RP-012 | `run()` solo existe si la feature `axum` está activa; con otra configuración, el usuario DEBE usar `run_on` (error de compilación claro si no). |
| RP-013 | Toda plataforma DEBE implementar `name()`; el núcleo lo registra al arrancar (RN-042). |
| RP-014 | `HttpApp::dispatch` DEBE implementarse en el núcleo con una tabla de rutas propia (⚠️ V8). Es la **plataforma de referencia** en proceso: `TestApp` la usa (RF-160) y `rdd-hyper` puede apoyarse en ella. |
| RP-023 | Las rutas de `App::socket` se montan **o el arranque falla nombrando la ruta**: un `path` inválido, duplicado o que colisiona con una ruta HTTP impide arrancar, igual que una ruta duplicada de HTTP (RDD0304). Un canal no participa del 404/405 del `fallback`: un `GET` sin cabeceras de upgrade en esa ruta lo rechaza la plataforma como handshake inválido, no el núcleo. `HttpApp::dispatch` DEBE responder **501** en Problem Details a una petición dirigida a una ruta de upgrade, porque la plataforma de referencia en proceso no tiene transporte de sockets. |
| RP-024 | El handshake DEBE decidirse en el núcleo: `HttpApp::negotiate` ejecuta la cadena de middlewares globales con el contenedor inyectado sobre la petición de upgrade. Un middleware que cortocircuite con una `Response` o un `Error` produce un **rechazo** y se envía como HTTP normal (Problem Details si fue `Err`); solo si la cadena global termina y `SocketHandler::authorize` devuelve `Ok` la plataforma DEBE completar el 101. |
| RP-025 | La plataforma NO DEBE interpretar los mensajes: entrega `SocketMessage` al handler y envía lo que este produzca (RP-004 aplicado al canal). Ping, pong y cierre los traduce el transporte; la decisión de negocio nunca vive en la plataforma. |
| RP-026 | Al completarse `ShutdownSignal`, la plataforma DEBE dejar de aceptar conexiones nuevas (RP-009) y cerrar los canales abiertos con código **1001** (going away) dentro de `shutdown_grace`; pasado el plazo, DEBE forzar el cierre. Un canal que falla NO DEBE detener el servidor (RP-010). |
| RP-027 | Una plataforma con `supports_upgrades() == false` DEBE responder **501** en Problem Details a una petición de upgrade y queda exenta de C-13 a C-16; RP-020 se aplica a los casos que la plataforma declara. El tiempo real es opcional por plataforma: `rdd-axum` lo declara en la fase 0.8 y `rdd-hyper` puede seguir en `false` sin dejar de cumplir §4.5. |
| RP-028 | `HttpApp::prepare` DEBE ejecutar la cadena de middlewares globales con el contenedor inyectado sobre una petición que **no** pertenece a la tabla de rutas y devolver `Continue` con la petición preparada o `Reject` con la respuesta del cortocircuito. NO DEBE reordenar la cadena (RF-080) y DEBE ser el mismo camino que usa `negotiate` (§10.4), para que un punto de entrada nuevo no reimplemente CORS, JWT o RateLimit. |
| RP-029 | Un montaje fuera de la tabla (`/mcp`, §10.8) DEBE ejecutar `prepare` antes de su propio guardián, respetar RP-006 (límite de cuerpo y 413 antes del handler) y renderizar el `Reject` de `prepare` y el `Err` de `authorize` con el mismo mapeo a Problem Details que los handlers (§10.3). La plataforma solo traduce el cuerpo y la cola SSE; NO DEBE interpretar ni reescribir mensajes JSON-RPC (RP-004). `rdd-axum` expone el montaje con la feature `mcp-http`; otra plataforma que lo exponga DEBE pasar M-10 a M-15 (§20). |
| RP-030 | Un montaje fuera de la tabla (`/graphql`, §10.9) DEBE ejecutar `prepare` antes de su propio guardián y renderizar el `Reject` de `prepare` y el `Err` de `authorize` con el mismo mapeo a Problem Details que los handlers (§10.3). La plataforma solo traduce el cuerpo, sirve el HTML del explorer y vuelca el stream SSE; NO DEBE interpretar ni reescribir el documento GraphQL ni los eventos (RP-004). `rdd-axum` expone el montaje con la feature `graphql`; otra plataforma que lo exponga DEBE pasar G-01 a G-09 (§20). |
| RP-031 | Las suscripciones GraphQL DEBEN viajar por el mismo cuerpo SSE que el montaje ya vuelca: el motor entrega un `SseStream` neutral (bytes ya formateados con `event:`/`data:` y comentarios de latido) y la plataforma lo convierte en `Body::from_stream` sin tocar los eventos. Al desconectarse el cliente, el montaje DEBE cancelar la suscripción cerrando la cola; el motor NO DEBE reconectar ni reintentar por su cuenta, y NO DEBE abrir un canal WebSocket (ADR-28). |
| RP-032 | Un montaje fuera de la tabla (`/api-docs`, §10.10) DEBE ejecutar `prepare` antes de su propio guardián, respetar RP-006 (límite de cuerpo y 413 antes del handler) y renderizar el `Reject` de `prepare` y el `Err` de `authorize` con el mismo mapeo a Problem Details que los handlers (§10.3). La plataforma solo traduce el cuerpo: sirve el HTML y el JSON ya generados y NO DEBE reescribir el documento (RP-004). `rdd-axum` expone el montaje con la feature `openapi`; otra plataforma que lo exponga DEBE pasar O-01 a O-06 (§20). |
| RP-033 | Un montaje de archivos estáticos (`/site`, §10.11) DEBE ejecutar `prepare` antes de tocar el disco y respetar RP-006 (límite de cuerpo y 413 antes del handler). La plataforma NO DEBE resolver rutas, elegir MIME ni interpretar el archivo: registra el prefijo sobre todos los métodos para que la cadena global decida primero y delega en `StaticFiles::handle`. Si no hay archivo ni índice, DEBE responder el 404 canónico del núcleo **sin repetir la cadena global** (ya corrió en `prepare`). Las rutas literales del núcleo conservan prioridad sobre el subárbol del montaje. `rdd-axum` expone el montaje con la feature `static-files` y valida al arrancar el prefijo, los solapamientos y los choques con rutas HTTP, canales y otros montajes; otra plataforma que lo exponga DEBE pasar S-01 a S-08 (§20). |
| RP-034 | Un montaje de captura de errores (`/rdd-catch`, §10.14) DEBE ejecutar `prepare` antes de su propio guardián, respetar RP-006 (límite de cuerpo y 413 antes del handler) y renderizar el `Reject` de `prepare` y el `Err` de `authorize` con el mismo mapeo a Problem Details que los handlers (§10.3). La plataforma solo traduce la petición y la respuesta: NO DEBE interpretar el evento, agrupar incidencias, calcular métricas ni reescribir el HTML del dashboard (RP-004). El subárbol del dashboard NO DEBE interceptar rutas literales del núcleo, y la ingesta por DSN se autentica dentro de `CatchHttp`, no con `authorize`. `rdd-axum` expone el montaje con la feature `catch`; otra plataforma que lo exponga DEBE pasar K-09 a K-10 (§20). |

**Nota sobre `rdd-axum`:** registra las rutas de forma **nativa** en el router de Axum (no usa `dispatch`), para aprovechar su enrutado y el soporte de capas Tower. Como hay dos implementaciones de enrutado (Axum y `dispatch`), el riesgo de divergencia se controla con la suite de conformidad (§4.5), que se ejecuta contra ambas. Los canales de §10.4 siguen el mismo patrón: Axum aporta el transporte WebSocket (feature `ws`) y el handshake lo decide `HttpApp::negotiate` (RP-024). El montaje `/mcp` sigue el patrón otra vez: Axum lee el cuerpo, ejecuta `prepare` y vuelca la cola SSE; `McpHttp` decide todo lo demás (§10.8, RP-029). `/graphql` repite el mismo reparto: Axum sirve el HTML del explorer, ejecuta `prepare` y vuelca el `SseStream`; `GraphqlHttp` decide documento, validación, ejecución y eventos (§10.9, RP-030, RP-031). `/api-docs` hace lo mismo con la documentación: Axum lee el cuerpo, ejecuta `prepare` y devuelve el HTML o el JSON compilados; `OpenApiHttp` decide método, guardián, rutas y cuerpo (§10.10, RP-032). El montaje estático repite el patrón por última vez: Axum registra el prefijo sobre un comodín, lee el cuerpo, ejecuta `prepare` y traduce la respuesta; `StaticFiles` resuelve la ruta, el MIME, el ETag, la caché y el SPA, y un fallo se responde con el 404 canónico sin volver a correr la cadena global (§10.11, RP-033). El montaje `/rdd-catch` repite el patrón: Axum registra el subárbol, lee el cuerpo con límite, ejecuta `prepare` y traduce la respuesta; `CatchHttp` decide autenticación, ingesta, filtros, métricas y el HTML del dashboard (§10.14, RP-034).

### 4.5 Suite de conformidad (`rdd-platform-tests`)

Una abstracción con un solo adaptador tiende a copiar la forma de ese adaptador. La suite impide eso: **toda plataforma debe pasar los mismos casos** contra el mismo `HttpApp`.

```rust
// en el crate de cada plataforma, como test de integración:
#[tokio::test]
async fn conformance() {
    rdd_platform_tests::run_all(|| AxumPlatform::new()).await;
}
```

La suite levanta la plataforma en un puerto efímero (`127.0.0.1:0`, por eso el núcleo abre el `TcpListener`, §4.4) y ejecuta peticiones HTTP reales. Los casos C-13 a C-16 son de canal (§10.4): se ejecutan solo en plataformas que declaran `supports_upgrades()` (RP-027), y `dispatch` responde 501 a un upgrade (RP-023). El montaje `/mcp` no añade casos C: su suite es la M de §20 y se ejecuta contra `rdd-axum` con la feature `mcp-http` (RP-029); `dispatch` no lo sirve porque el montaje vive en la plataforma, así que una petición a `/mcp` por `dispatch` recibe el 404 del `fallback`. `/graphql` sigue la misma regla: su suite es la G de §20, se ejecuta contra `rdd-axum` con la feature `graphql` (RP-030) y no añade casos C. `/api-docs` también: su suite es la O de §20, se ejecuta contra `rdd-axum` con la feature `openapi` (RP-032) y no añade casos C. El montaje estático sigue la regla: su suite es la S de §20, se ejecuta contra `rdd-axum` con la feature `static-files` (RP-033) y no añade casos C; `dispatch` no sirve el directorio porque el montaje vive en la plataforma. La cola de trabajos tampoco añade casos C: no es una entrada HTTP y su suite es la J de §20, que corre en proceso con `InMemoryQueue` y contra un archivo SQLite temporal (RF-261 a RF-268). El dashboard de captura sigue la regla: su suite es la K de §20, se ejecuta contra `rdd-axum` con la feature `catch` (RP-034) y no añade casos C; `dispatch` no lo sirve porque el montaje vive en la plataforma.

| Caso | Verifica | Requisitos |
|---|---|---|
| C-01 | Orden de ejecución de tres middlewares anidados (global → módulo → controller → ruta) | RF-080 |
| C-02 | 404 en Problem Details; 405 con cabecera `Allow` | RF-072, RP-007 |
| C-03 | `/tasks` y `/tasks/` responden igual | RF-018, RP-008 |
| C-04 | Parámetros de ruta (`/tasks/:id/complete` con UUID) y UUID inválido → 400 | RF-055, RP-003 |
| C-05 | Cuerpo mayor al límite → 413 sin invocar al handler | RF-017, RP-006 |
| C-06 | JSON inválido → 400 | RF-055 |
| C-07 | `panic` en un handler → 500 y el servidor sigue vivo | RF-073, RP-010 |
| C-08 | Middleware global cubre respuestas 404/405 | RF-081 |
| C-09 | Preflight CORS responde sin ejecutar middlewares internos | RF-094, RF-096 |
| C-10 | `x-request-id` generado y propagado | RF-101 |
| C-11 | Apagado ordenado: una petición lenta en curso termina; una nueva es rechazada | RF-013, RP-009 |
| C-12 | 200 peticiones concurrentes responden correctamente | RP-010 |
| C-13 | Handshake WebSocket: 101, el handler recibe los parámetros de ruta y la identidad que insertó el middleware global | RF-194, RF-195, RF-198, RP-024 |
| C-14 | Middleware global que rechaza el handshake → 401/403 en Problem Details y **ningún** 101 | RF-198, RP-024 |
| C-15 | Eco de texto, binario, ping/pong y cierre normal (1000) entre cliente y handler | RF-197, RP-025 |
| C-16 | Mensaje mayor a `socket_message_limit_bytes` → cierre 1009 sin llegar al handler; cliente que no drena → 1013 | RF-196, RP-025 |

| ID | Requisito |
|---|---|
| RP-020 | Una plataforma NO DEBE publicarse si no pasa el 100 % de la suite. |
| RP-021 | La suite DEBE ejecutarse también contra `dispatch` (plataforma de referencia, sin red) para detectar divergencias del núcleo. `dispatch` no aplica C-13 a C-16 y responde 501 a un upgrade (RP-023, RP-027); en las demás plataformas esos casos se ejecutan solo si declaran `supports_upgrades()` (RP-027). |
| RP-022 | Todo caso nuevo de comportamiento HTTP DEBE añadirse a la suite en la misma PR que cambia el requisito. |

### 4.6 Costos asumidos

| Costo | Mitigación |
|---|---|
| Mínimo común denominador: lo que un servidor hace y otro no queda fuera de la interfaz | Extensiones como opciones de la plataforma (RP-011) |
| Una conversión extra de tipos por petición | Tipos `http` compartidos; medir (⚠️ V10) |
| Cuerpos en memoria | Límite por defecto de 2 MB (RF-017); streaming diferido |
| Dos implementaciones de enrutado (Axum y `dispatch`) | Suite de conformidad sobre ambas (RP-021) |
| El hub es local al proceso | Sin coordinación entre instancias; un broker externo sigue fuera de 0.x (§2.2, ADR-19) |
| Una conexión viva no es `Request`/`Response` | Puerto de actualización mínimo (§10.4); la plataforma conserva el transporte y el núcleo, la semántica |
| Más código a mantener (`rdd-cors` propio, extractores propios, suite) | Alcance acotado por fases (§21) |
| Protocolo MCP a mano; stdio en 0.7 y HTTP en 0.9 | Subconjunto de seis métodos y cinco códigos de error (§10.6); el transporte remoto reutiliza protocolo y tools (ADR-21, ADR-23) |
| Entrega at-least-once: un trabajo puede ejecutarse dos veces | El handler debe ser idempotente; `idempotency_key` evita el doble encolado y el `lease` acota la ventana de duplicado (§10.12, RF-262, RF-263) |
| SQLite tiene un solo escritor | WAL y `busy_timeout` con una cola por base; para más volumen, el puerto `Queue` deja entrar Redis o un broker después (§2.2, ADR-33) |
| SSE no cabe en un `Response` con cuerpo en memoria | La cola de eventos es neutral y la plataforma la vuelca en su cuerpo (`Body::from_stream`); `GET` y reanudación quedan fuera (§2.2, ADR-24) |

---

## 5. Estructura de un proyecto de usuario

La estructura conserva módulos por dominio y aplica una organización DDD
minimalista. Cada módulo usa las cuatro capas estándar; la adaptación a Rust se
documenta aquí para que el scaffold sea determinista:

- `x.y.ts` → `x_y.rs`: el punto no es válido en un identificador de módulo Rust.
- `__tests__/` → `tests/`: evita el aviso `non_snake_case` de rustc.
- `external-services/`, `payment-gateways/` → `external_services/`, `payment_gateways/`.
- `src/test/` y `test/` → `tests/` en la raíz: es el único directorio de tests de
  integración que cargo reconoce.
- `.prettierrc` → `rustfmt.toml`; `.eslintrc.json` → `clippy.toml`;
  `tsconfig.json` → `Cargo.toml` (`edition` + `rust-version`) y
  `rust-toolchain.toml` (perfil y componentes).
- `rust-toolchain.toml` NO fija `channel`: un canal pinned obliga a rustup a
  descargar otro toolchain y el proyecto dejaría de compilar sin red, lo que
  rompería RF-143. El mínimo soportado lo declara `rust-version` en `Cargo.toml`.
- Cada módulo se organiza en cuatro capas: `domain/`, `application/`,
  `infrastructure/` y `presentation/`. El CLI usa el singular para el archivo
  del agregado en `domain/` y conserva el plural para las otras capas.

```
todo-app-ddd/
├── Cargo.toml                    # ≈ package.json + tsconfig.json
├── rdd.toml                      # configuración (§15)
├── rust-toolchain.toml           # perfil y componentes; el MSRV va en Cargo.toml
├── rustfmt.toml                  # ≈ .prettierrc
├── clippy.toml                   # ≈ .eslintrc.json
├── Dockerfile
├── .env                          # NO versionado (RF-063)
├── .env.example
├── .gitignore                    # .env, target/ y la base SQLite local (RF-063)
├── prisma/
│   └── schema.prisma             # fuente de verdad del esquema de datos
├── migrations/                   # migraciones de la app
├── tests/                        # integración (cargo)
│   └── acceptance.rs             # recorre §10.3; aceptación de 0.1
└── src/
    ├── main.rs                   # ≈ main.ts
    ├── app_module.rs             # ≈ app.module.ts
    ├── app_controller.rs         # ≈ app.controller.ts
    ├── app_service.rs            # ≈ app.service.ts
    ├── config/
    │   ├── mod.rs                # ≈ configuration.ts
    │   ├── app_config.rs
    │   └── database_config.rs
    ├── modules/
    │   ├── mod.rs                # marcador `// rdd:mods` (§14.3)
    │   └── tasks/                # módulo de ejemplo; nombre fijo (§14.1)
    │       ├── mod.rs            # ≈ tasks.module.ts
    │       ├── domain/
    │       │   ├── mod.rs
    │       │   ├── task.rs
    │       │   └── tasks_repository.rs
    │       ├── application/
    │       │   ├── mod.rs
    │       │   └── tasks_use_cases.rs
    │       ├── infrastructure/
    │       │   ├── mod.rs
    │       │   └── tasks_repository.rs
    │       └── presentation/
    │           ├── mod.rs
    │           ├── dto.rs
    │           └── tasks_controller.rs
    └── generated/                # generado por `rdd db generate`; NO se edita
        └── mod.rs
```

### 5.1 Responsabilidad de cada carpeta

| Carpeta | Responsabilidad | Referencia aproximada |
|---|---|---|
| `modules/<m>/domain/` | Agregados, value objects, invariantes y puertos de persistencia. | `entities/` + `interfaces/` |
| `modules/<m>/application/` | Casos de uso; coordina el dominio mediante sus puertos. | `application/` |
| `modules/<m>/infrastructure/` | Adaptadores técnicos que implementan los puertos del dominio. | Repositories |
| `modules/<m>/presentation/` | Controllers HTTP y DTOs de entrada/salida. | `controllers/` + `dto/` |
| `config/` | Lectura de configuración por dominio, centralizada. | `config/` |

**Dependencias permitidas**: `presentation` → `application` → `domain`;
`infrastructure` implementa puertos de `domain`. Las reglas de negocio y sus
invariantes pertenecen a `domain`; los tests unitarios viven junto al código con
`#[cfg(test)]`. Un módulo NO importa archivos internos de otro (RA-004).

### 5.2 Requisitos de la estructura

| ID | Requisito |
|---|---|
| RF-001 | `rdd g module <name>` DEBE generar únicamente las capas `domain/`, `application/`, `infrastructure/` y `presentation/` del árbol de módulo de §5, con sus archivos funcionales, y registrarlo en `src/modules/mod.rs` y `src/main.rs` (§14.3). |
| RF-002 | `rdd new <name>` DEBE generar el árbol funcional y mínimo de §5, incluido el módulo de ejemplo `tasks`, salvo `--no-example`. |
| RF-003 | Toda carpeta del scaffold que sea un módulo Rust DEBE llevar un `mod.rs`. `migrations/`, usada por `rdd migrate`, DEBE llevar la migración inicial del módulo de ejemplo (RF-192); con `--no-example` lleva `.gitkeep`, única excepción a «ningún archivo en blanco» porque git no trackea directorios vacíos. No se generan carpetas vacías como `docs/`, `tests/e2e/` o capas transversales placeholder. |
| RF-004 | Cada `mod.rs` generado DEBE documentar en su cabecera la responsabilidad de su capa. Ningún `.rs` generado puede quedar vacío ni ser solo cabecera: o tiene código funcional —declarar submódulos cuenta—, o lleva un snippet de ejemplo. Hay dos excepciones nombradas, y solo dos. (a) `src/generated/mod.rs`, cuyo código llega en 0.4: lleva un snippet **documental** en un bloque `ignore` que muestra lo que emitirá el generador, y NO código que dependa de APIs sin implementar (RF-006). (b) `src/modules/mod.rs` con `--no-example`: su contenido es el marcador `// rdd:mods` donde `rdd g module` inserta (§14.3), que es funcional aunque todavía no declare nada; con el módulo de ejemplo sí lleva `pub mod tasks;`. El generador NO DEBE crear carpetas vacías ni capas placeholder. |
| RF-005 | El singular de los nombres de archivo se calcula con una regla fija y documentada: `ies`→`y`; `ses`/`xes`/`zes`/`ches`/`shes`→quita `es`; `s` final (salvo `ss`)→quita `s`; en otro caso, igual. |
| RF-006 | El scaffold NO DEBE generar código que dependa de macros o APIs aún no implementadas. Las invariantes viven en `domain/`, los casos de uso en `application/`, los adaptadores en `infrastructure/` y el transporte HTTP en `presentation/`. |

**RF-007** `rdd new` y `rdd g module` DEBEN producir un proyecto que pasa
`cargo check` sin edits manuales (RF-143), y `tests/acceptance.rs` DEBE pasar.
El scaffold DEBE además nacer limpio: `cargo clippy --all-targets -- -D warnings`
y `cargo fmt --all -- --check` sin diffs, porque el proyecto ya incluye
`clippy.toml` y `rustfmt.toml` (§5) y sería contradictorio entregarlos con el
código que los viola. El test de aceptación (§21) lo verifica también después de
añadir un módulo de varias palabras (`task-items`), que es donde una plantilla se
rompe por longitud de línea o por singularización.

Ninguna plantilla de texto fija cumple esto para cualquier nombre: el ancho de
`pub fn update(&mut self, …) -> Result<(), TaskError>` crece con el nombre del
agregado, y rustfmt parte la firma o la junta según cruce las 100 columnas.
`tasks` y `task-items` piden layouts distintos del mismo archivo, así que escoger
uno de los dos en la plantilla viola RF-007 con el otro. Por eso `rdd new` y
`rdd g module` DEBEN pasar por `rustfmt` (edición 2024, `skip_children=true`, solo
los archivos que acaban de escribir) antes de darse por terminados. Se invoca el
binario y no `cargo fmt`: `cargo fmt` consulta el registro de crates para resolver
el proyecto y RF-143 exige funcionar sin red. `rustfmt` es componente del toolchain
que `rust-toolchain.toml` ya declara (§5); si no está instalado, el comando avisa y
deja los archivos escritos —el proyecto sigue siendo usable y `cargo fmt --all` lo
compone—, pero si `rustfmt` corre y rechaza el código, eso es un error del
generador y el comando DEBE fallar.

---

## 6. Núcleo: `App`, `Module`, contenedor

### 6.1 `App`

```rust
App::new()
    .database(env("DATABASE_URL"))   // opcional; sin esto, sin Repo SQL
    .middleware(Cors::permissive())  // global (§11)
    .middleware(Logger::default())
    .module(tasks::module())
    .socket("/ws/tasks", TaskFeed::new())   // opcional; canal de §10.4
    .run("0.0.0.0:3000")
    .await
```

| ID | Requisito |
|---|---|
| RF-010 | `App::new()` DEBE crear una aplicación vacía válida (responde 404 a todo). |
| RF-011 | `.module(Module)` PUEDE llamarse múltiples veces; el orden de registro no afecta a la resolución de dependencias. |
| RF-012 | `.run(addr)` DEBE: construir el contenedor, validar dependencias, crear el pool, componer rutas y middlewares en un `HttpApp`, abrir el `TcpListener` y entregar todo a la plataforma (§4.4). |
| RF-013 | La aplicación DEBE apagarse ordenadamente ante `SIGTERM` y `Ctrl+C`, terminando las peticiones en curso. |
| RF-014 | `env("X")` DEBE resolverse en el arranque; si falta, el proceso termina con un mensaje que nombra la variable. |
| RF-015 | `.in_memory()` DEBE sustituir el backend de persistencia por uno en memoria (desarrollo y tests, §20). Tiene prioridad sobre una URL ya configurada. |
| RF-016 | La app DEBERÍA exponer `GET /health` (200 con `{"status":"ok"}`), desactivable con `.without_health()`. |
| RF-017 | Todo cuerpo de petición DEBE tener límite de tamaño por defecto de 2 MB, configurable con `.body_limit(bytes)`. |
| RF-018 | Las rutas DEBEN normalizar la barra final: `/tasks` y `/tasks/` responden igual. La implementación es responsabilidad de cada plataforma (RP-008) y la verifica la suite de conformidad (C-03). |
| RF-019 | `.run_on(plataforma, addr)` DEBE aceptar cualquier tipo que implemente `Platform` (§4.4). |

`.socket(ruta, handler)` registra un canal de actualización (§10.4, RF-194). El
puerto vive en el núcleo, así que `.socket` existe con o sin la feature `socket`;
esa feature solo añade el hub `rdd-socket` (§10.5) y el transporte `ws` de
`rdd-axum`. Sin ella, el resto de `App` no cambia.

### 6.2 `Module`

```rust
pub fn module() -> Module {
    module! {
        providers:   [TaskService],
        controllers: [TaskController],
        middlewares: [],              // opcional: aplican solo a este módulo
    }
}
```

Forma abreviada permitida: `module!(TaskService, TaskController)` — la macro clasifica cada tipo por el atributo con el que fue declarado (`#[service]` → provider, `#[controller]` → controller).

### 6.3 Contenedor de dependencias (DI)

**Limitación asumida (P7):** Rust no tiene reflexión. La DI de `rdd` **no se resuelve en compilación por completo**: las macros generan constructores tipados y el contenedor valida el grafo **al arrancar**.

| ID | Requisito |
|---|---|
| RF-020 | Todo provider es **singleton**: una instancia creada al arrancar, compartida vía `Arc`. |
| RF-021 | `#[service]` DEBE generar `impl FromContainer for T` que construye el struct tomando cada campo del contenedor por tipo. |
| RF-022 | Tipos inyectables: otros services, `Repo<T>`, `Config<T>`, `Arc<T>` de recursos registrados con `.provide(valor)`. |
| RF-023 | El contenedor DEBE construir los providers en orden topológico. |
| RF-024 | Si falta una dependencia, el arranque DEBE fallar con mensaje: tipo solicitante, campo, tipo faltante y cómo registrarlo. |
| RF-025 | Una dependencia circular DEBE detectarse al arrancar y reportar el ciclo completo (`A → B → A`). |
| RF-026 | Los services DEBEN ser `Clone + Send + Sync + 'static` (campos `Arc` internamente). |
| RF-027 | `rdd check` DEBERÍA detectar dependencias faltantes sin ejecutar la app (análisis estático básico, mejor esfuerzo). |
| RF-028 | Scope por petición (request-scoped): **fuera del alcance** en 0.x. |

**Ejemplo de código generado por `#[service]`** (referencia normativa de forma, no de nombres internos):

```rust
// El usuario escribe:
#[service]
pub struct TaskService { repo: Repo<Task> }

// La macro genera (simplificado):
impl ::rdd::di::FromContainer for TaskService {
    fn from_container(c: &::rdd::di::Container) -> ::rdd::Result<Self> {
        Ok(Self { repo: c.resolve::<Repo<Task>>("TaskService", "repo")? })
    }
}
// Extractor propio del núcleo (no depende de ninguna plataforma), con la firma
// de RF-057: `Ctx` y `Bind`, no un `Request` suelto.
impl ::rdd::http::FromRequest for TaskService {
    async fn from_request(ctx: &::rdd::http::Ctx, _bind: ::rdd::http::Bind) -> ::rdd::Result<Self> {
        ctx.resolve::<Self>()
    }
}
```

**Las dos impls son por tipo, nunca blanket.** `#[controller]` convierte cada
parámetro en `::rdd::api::extract::<T>(…)`, que exige `T: FromRequest` (RF-057). Un
`impl<T: FromContainer> FromRequest for T` solaparía con las impls locales de
`Json<T>`, `Path<T>`, `Query<T>`, `Header<T>` y `Ext<T>`: Rust no razona en
negativo, así que no puede demostrar que esos tipos nunca implementarán
`FromContainer` y rechaza el blanket con E0119. Por eso `#[service]` emite la impl
del tipo concreto, y por eso el service llega al handler como `svc: TaskService`
sin que el controller nombre el contenedor.

**Mientras `#[service]` no exista (RF-006), el scaffold escribe esas dos impls a
mano** en `modules/<m>/mod.rs`, con la misma forma que la macro emitirá. Un service
cuya única dependencia es `Repo<T>` no necesita entrada en `providers:` del módulo:
`App::build()` registra el valor `Db` y `Repo<T>: FromContainer` lo lee (§12.1),
así que `from_container` se limita a `c.resolve::<Repo<T>>("TaskService", "repo")`.
El singleton de RF-020 es el **adaptador** —el pool vive en `Db`— y el service es
un handle sin estado que se reconstruye por petición a partir de él; registrar el
service como provider sería redundante y obligaría a declarar `Repo<T>` como
dependencia del grafo, cuando no es un valor registrado sino un tipo resoluble.

**Por qué en `mod.rs` y no en la capa del service.** Las dos impls nombran a la vez
`rdd::http` (que RA-002 prohíbe en `application/`) y el adaptador de
`infrastructure/` (que RA-002 también prohíbe). `modules/<m>/mod.rs` es la **raíz de
composición** del módulo —el equivalente a `tasks.module.ts`— y no está dentro de
ninguna de las cuatro capas, así que RA-001, RA-002 y RA-003 no le aplican: puede
importar las cuatro para cablearlas. Poner las impls allí no relaja ninguna regla;
es el único lugar del módulo donde el cableado es legal. La regla de huérfanos lo
permite porque el tipo es local al crate. Cuando `#[service]` llegue, emitirá las
mismas dos impls en ese mismo archivo.

---

## 7. Building blocks DDD

### 7.1 `Aggregate`

```rust
pub trait Aggregate: Send + Sync + 'static {
    type Id: Clone + Send + Sync + 'static;
    fn id(&self) -> &Self::Id;

    /// Reservado para eventos de dominio. Implementación por defecto: vacío.
    /// NO implementar comportamiento en 0.x.
    fn take_events(&mut self) -> Vec<Box<dyn DomainEvent>> { Vec::new() }
}
```

### 7.2 `#[aggregate]`

```rust
#[aggregate(table = "tasks")]
pub struct Task {
    #[id]
    pub id: Uuid,
    pub title: String,
    pub done: bool,
}
```

| ID | Requisito |
|---|---|
| RF-030 | DEBE existir exactamente un campo `#[id]`; si no, error `RDD0101`. |
| RF-031 | La macro DEBE generar `impl Aggregate` y añadir `#[derive(Debug, Clone, Serialize)]`. NO DEBE derivar `Deserialize` (el dominio no se construye desde JSON). |
| RF-032 | Con `table = "..."` la macro DEBE generar `impl Persist` (§12) mapeando campos a columnas del mismo nombre en snake_case. |
| RF-033 | Con `row = RowType` (en vez de `table`), el aggregate DEBE implementar `From<RowType>` y `Into<RowType>`; así el dominio queda separado de la forma de la tabla (ver ADR-05). |
| RF-034 | Los campos DEBERÍAN ser privados salvo `id`; los métodos del aggregate imponen las invariantes. El modo simple permite campos `pub`. |

**Guía (no obligatoria):** devolver el aggregate directamente desde un controller es aceptable en el modo simple. En proyectos grandes DEBERÍA usarse un DTO (`impl From<&Task> for TaskDto`).

### 7.3 Value Objects

Se escriben a mano con constructor validado; el framework no impone macro en 0.x.

```rust
pub struct Title(String);
impl Title {
    pub fn new(s: impl Into<String>) -> Result<Self> {
        let s = s.into();
        if s.trim().is_empty() { return Err(Error::invalid("el título no puede estar vacío")); }
        Ok(Self(s))
    }
}
```

### 7.4 `Error` y `Result`

```rust
pub type Result<T, E = Error> = std::result::Result<T, E>;

pub enum Error {
    BadRequest(String),    // petición malformada
    Invalid(String),       // regla de dominio / validación
    Unauthorized,
    Forbidden,
    NotFound(String),
    Conflict(String),
    Internal(anyhow::Error),
}
```

| ID | Requisito |
|---|---|
| RF-040 | Constructores: `Error::invalid(msg)`, `bad_request`, `not_found`, `conflict`, `unauthorized`, `forbidden`. |
| RF-041 | `Error::Internal` DEBE registrar el detalle con `tracing::error!` y NO DEBE exponerlo al cliente. |
| RF-042 | Cada adaptador DEBE convertir el error de su driver a `Error` con el mismo mapa: fila/documento no encontrado → `NotFound`; violación de unicidad → `Conflict`; resto → `Internal`. La conversión vive en el crate del motor, no en el núcleo (RA-014): `rdd-core` no conoce `sqlx::Error` ni ningún otro error de driver. |

---

## 8. Macros

### 8.1 Catálogo

| Macro | Aplica a | Efecto |
|---|---|---|
| `#[rdd::main]` | `async fn main` | Crea el runtime Tokio, inicializa `tracing` y carga `.env`. |
| `#[aggregate(...)]` | `struct` | §7.2 |
| `#[service]` | `struct` | §6.3 |
| `#[controller("/ruta")]` | `impl` | §8.2 |
| `#[get]` `#[post]` `#[put]` `#[patch]` `#[delete]` | método dentro de `#[controller]` | §8.2 |
| `#[middleware(expr)]` | `impl` de controller o método | §11.4 |
| `module!` | expresión | §6.2 |

### 8.2 `#[controller]` y rutas

```rust
pub struct TaskController;            // DEBE declararse explícitamente

#[controller("/tasks")]
impl TaskController {
    #[get("/")]
    async fn list(svc: TaskService) -> Result<Vec<Task>> { svc.list().await }

    #[post("/")]
    async fn create(svc: TaskService, body: Json<NewTask>) -> Result<Task> {
        svc.create(body.title.clone()).await
    }

    #[put("/:id/complete")]
    async fn complete(svc: TaskService, id: Path<Uuid>) -> Result<Task> {
        svc.complete(*id).await
    }
}
```

| ID | Requisito |
|---|---|
| RF-050 | Los métodos del controller son **funciones asociadas sin `self`**; los parámetros son extractores. |
| RF-051 | La ruta final es `prefijo + ruta`, normalizando barras: `"/tasks"` + `"/"` → `/tasks`; `"/tasks"` + `"/:id"` → `/tasks/:id`. |
| RF-052 | `Result<T>` donde `T: Serialize` DEBE convertirse a respuesta JSON. |
| RF-053 | Código de estado por defecto: `POST` → **201**, `()` → **204**, resto → **200**. Se sobrescribe con `#[post("/", status = 202)]`. |
| RF-054 | Extractores disponibles: `Json<T>`, `Path<T>`, `Query<T>`, `Header<T>`, `Ext<T>` (extensiones puestas por middlewares), `Bytes` (cuerpo en memoria, RF-278), cualquier `#[service]`, y `Config<T>`. `Json`, `Path` y `Query` implementan `Deref` hacia su contenido. |
| RF-055 | Si un extractor falla (JSON inválido, UUID inválido), la respuesta DEBE ser `400` con el formato de §10.3. |
| RF-056 | El método `routes()` generado (`TaskController::routes()`) DEBE devolver `Vec<RouteDef>` (§4.4); es el único código público que genera la macro además de los handlers. |
| RF-057 | Los extractores implementan `rdd::http::FromRequest` (`async fn from_request(ctx: &Ctx, bind: Bind) -> Result<Self>`): [`Ctx`](§4.4) envuelve la petición ya leída (RP-002) y `Bind` es la pista de enlace que pasa la macro —qué parámetro de ruta o qué cabecera—, necesaria porque la firma es única para todos los extractores. Como el cuerpo está en memoria, varios extractores pueden leerlo en la misma petición. La macro desenrolla la llamada a cada extractor en el cuerpo generado, sin límite de parámetros impuesto por el sistema de tipos. |
| RF-278 | `Bytes` DEBE ser un extractor de los handlers que entrega el cuerpo completo en memoria (`bytes::Bytes`) y se combina con `Header<T>` para el nombre o el tipo de contenido. El límite de RF-017 se aplica antes de invocarlo y NO DEBE existir multiparte en el núcleo: separar campos y archivos es responsabilidad de la app o de una extensión posterior (§10.13, RF-277). |

### 8.3 Cambio respecto a borradores previos

En borradores anteriores `impl TaskController` aparecía sin declarar el struct. Una macro de atributo sobre un `impl` no puede declarar el tipo, por lo que **el struct se declara explícitamente** y el scaffold lo genera.

### 8.4 `#[rdd::main]`

```rust
#[rdd::main]
async fn main() -> Result<()> { App::new().module(tasks::module()).run("0.0.0.0:3000").await }
```

Equivale a un `#[tokio::main]` más: `dotenvy::dotenv().ok()`, inicialización de `tracing_subscriber` leyendo `RUST_LOG` (por defecto `info`), y conversión del `Result` final en código de salida.

### 8.5 Expansión de referencia de un handler

`#[controller]` emite, por cada handler, una función `__rdd_route_<handler>()` que
devuelve la `RouteDef` (RF-056), y un `routes()` público que las agrupa. La
composición de middlewares, la conversión `Result<T>` → respuesta y el aislamiento
de pánicos no se escriben aquí: los hace el núcleo a través de
[`rdd::api::route_def`], que es el contrato estable entre macro y núcleo (RA-010
impide que `rdd-macros` dependa de `rdd-core`).

```rust
// #[controller("/tasks")] impl TaskController { #[get("/")]
//     async fn list(svc: TaskService) -> Result<Vec<Task>> { ... } }
impl TaskController {
    #[doc(hidden)]
    #[allow(non_snake_case)]
    pub fn __rdd_route_list() -> ::rdd::http::RouteDef {
        ::rdd::api::route_def(
            ::rdd::http::Method::GET,
            "/tasks",                       // prefijo + ruta, normalizada (RF-051)
            ::rdd::http::StatusCode::OK,    // estado base según verbo/unidad (RF-053)
            ::std::vec![],                  // #[middleware] de la ruta, en orden (§11.3)
            |__rdd_ctx: ::rdd::http::Ctx| async move {
                // RF-057: un `let` por parámetro, sin límite de aridad.
                let svc = ::rdd::api::extract::<TaskService>(&__rdd_ctx, ::rdd::http::Bind::none()).await?;
                TaskController::list(svc).await
            },
        )
    }

    /// RF-056: el único código público generado además de los handlers.
    pub fn routes() -> ::std::vec::Vec<::rdd::http::RouteDef> {
        ::std::vec![TaskController::__rdd_route_list()]
    }
}

// Registro con el que `module!` y `App::controller` montan el controller (§6.2).
impl ::rdd::Controller for TaskController {
    const NAME: &'static str = "TaskController";
    fn register(__rdd_router: &mut ::rdd::api::Router) {
        __rdd_router.push(TaskController::__rdd_route_list());
    }
}

impl ::rdd::ModuleMember for TaskController {
    fn register(__rdd_builder: ::rdd::ModuleBuilder) -> ::rdd::ModuleBuilder {
        __rdd_builder.controller::<TaskController>()
    }
}
```

Tres detalles frente a los borradores de esta sección (registro de cambios 0.2.1):

- `Ctx` es **propietario** (`Ctx::of(req)`), no un borrow: los extractores devuelven
  datos con vida propia y el futuro del closure debe poder enviarse a otro task
  (RF-073). `ctx.request()` da el borrow cuando se necesita.
- El estado base es un `StatusCode` que `route_def` aplica solo en `Ok`; un `Err`
  se materializa en Problem Details con el estado del error (§10.3, RP-004).
- `TaskService` como extractor llega con `#[service]` (§6.3, fase 0.2). En fase 0.1
  la misma forma aplica a `Json<T>`, `Path<T>`, `Query<T>`, `Header<T>` y `Ext<T>`,
  donde `Bind` lleva el nombre del parámetro de ruta o de la cabecera.

### 8.6 Restricciones

| ID | Requisito |
|---|---|
| RN-010 | Las macros NO DEBEN requerir `nightly`. |
| RN-011 | Las macros NO DEBEN usar `unsafe`. |
| RN-012 | El código generado DEBE usar rutas absolutas (`::rdd::...`) para evitar colisiones de nombres. |
| RN-013 | Las macros DEBERÍAN poder inspeccionarse con `cargo expand` y el resultado DEBE coincidir con §8.5. |

### 8.7 Catálogo de diagnósticos

| Código | Causa | Mensaje (resumen) |
|---|---|---|
| RDD0101 | Aggregate sin `#[id]` | "`#[aggregate]` necesita un campo marcado con `#[id]`" |
| RDD0102 | Más de un `#[id]` | "solo un campo puede ser `#[id]`" |
| RDD0201 | `#[service]` con campo de tipo no inyectable | "el campo `x: T` no puede inyectarse; registra `T` con `.provide()` o conviértelo en `#[service]`" |
| RDD0301 | Método de controller sin atributo de verbo | "añade `#[get]`, `#[post]`... o elimina el método del bloque `#[controller]`" |
| RDD0302 | Método con `self` | "los handlers son funciones asociadas, quita `self`" |
| RDD0303 | Ruta con sintaxis inválida | "la ruta debe empezar por `/`" |
| RDD0304 | Dos handlers con mismo verbo y ruta | "ruta duplicada: `GET /tasks`" |
| RDD0305 | Tipo de retorno no es `Result<T>` | "los handlers deben devolver `rdd::Result<T>`" |
| RDD0401 | `#[middleware]` con expresión que no implementa `Middleware` | "`X` no implementa `rdd::Middleware`" |
| RDD0501 | Tipo o firma no soportada en un campo GraphQL (tipo fuera de §10.9, `i64`/`u64`, lifetime, método sin `&GraphqlContext` o retorno sin `rdd::Result<T>`) | "el campo `x` no puede publicarse en GraphQL: …" |
| RDD0502 | Nombre duplicado o reservado en el esquema GraphQL (dos campos, tipo o raíz con el mismo nombre, o un nombre que empieza por `__`) | "nombre duplicado en el esquema GraphQL: `Task.title`" |

Cada diagnóstico DEBE señalar el span exacto y, cuando aplique, sugerir la corrección (`help:`).

---

## 9. Configuración tipada

| ID | Requisito |
|---|---|
| RF-060 | `Config<T>` donde `T: Deserialize` DEBE cargarse de `rdd.toml` (sección `[app.config]`) con sobreescritura por variables de entorno. |
| RF-061 | Precedencia: **variable de entorno > `rdd.toml` > valor por defecto**. |
| RF-062 | Variables de entorno con prefijo `RDD_` y separador `__` (ej. `RDD_DATABASE__URL`). |
| RF-063 | Los secretos NO DEBEN guardarse en `rdd.toml`; el scaffold añade `.env` a `.gitignore`. Con `--database sqlite` DEBE excluir además `*.db`, `*.db-shm` y `*.db-wal`: `rdd migrate` crea esa base en la raíz del proyecto (RF-192) y guarda cuentas y tareas, así que versionarla sería publicar datos de usuario. Con PostgreSQL no hay archivo local que excluir. |

---

## 10. Capa HTTP

### 10.1 Contratos

| ID | Requisito |
|---|---|
| RF-070 | Todas las respuestas de éxito con cuerpo son `application/json`. |
| RF-071 | Los nombres de campos JSON siguen el nombre del campo Rust (snake_case) salvo que el usuario use `#[serde(rename_all = "camelCase")]`. |

### 10.2 Sintaxis de parámetros de ruta

El framework expone **siempre** la sintaxis `/:id` (RP-003). Cada plataforma la traduce a la de su router (por ejemplo, las versiones recientes de Axum usan llaves). La traducción es interna a la plataforma, el código de usuario no cambia al actualizar ni al cambiar de plataforma, y la suite de conformidad la verifica (C-04). ⚠️ V1.

### 10.3 Formato de errores (RFC 9457, Problem Details)

Todas las respuestas de error DEBEN usar `Content-Type: application/problem+json`:

```json
{
  "type": "about:blank",
  "title": "Unprocessable Entity",
  "status": 422,
  "detail": "el título no puede estar vacío",
  "instance": "/tasks"
}
```

| `Error` | HTTP |
|---|---|
| `BadRequest` | 400 |
| `Unauthorized` | 401 |
| `Forbidden` | 403 |
| `NotFound` | 404 |
| `Conflict` | 409 |
| `Invalid` | 422 |
| `Internal` | 500 (con `detail` genérico) |

| ID | Requisito |
|---|---|
| RF-072 | Rutas inexistentes DEBEN responder 404 en este formato; métodos no permitidos, 405 con cabecera `Allow`. |
| RF-073 | Un `panic` en un handler DEBE capturarse y devolver 500 sin tumbar el servidor. |

### 10.4 Canal de actualización (WebSocket)

Una conexión WebSocket no cabe en el contrato HTTP del núcleo: `Request`/`Response`
son cuerpos en memoria (RP-002, ADR-12) y la plataforma nunca debe decidir
semántica. Meter Axum en `rdd-core` rompería RA-011. La solución es la misma que
`DbAdapter` y las plataformas: **un puerto mínimo en el núcleo y el transporte en
la plataforma** (ADR-19). El núcleo decide el handshake y entrega al handler un
canal abstracto; la plataforma solo traduce tramas.

```rust
// rdd-core::socket
pub enum SocketMessage {
    Text(String),
    Binary(Bytes),
    Ping(Bytes),
    Pong(Bytes),
    Close(Option<u16>, String),
}

pub trait SocketConnection: Send + 'static {
    /// `None` cuando el par cerró o el canal ya está cerrado (RF-197).
    fn recv(&mut self) -> BoxFuture<'_, Option<Result<SocketMessage>>>;
    /// Espera capacidad en la cola de salida; `Err` si el canal ya no sirve (RF-196).
    fn send(&mut self, msg: SocketMessage) -> BoxFuture<'_, Result<()>>;
    /// Cierra con código y motivo; idempotente (RF-199).
    fn close(self: Box<Self>, code: u16, reason: String) -> BoxFuture<'static, ()>;
}

pub struct SocketContext {
    pub path: String,                    // normalizado (RF-018)
    pub params: Vec<(String, String)>,   // misma forma que PathParams (RP-003)
    pub container: Arc<Container>,       // el mismo de la app (RF-022)
    pub extensions: http::Extensions,    // identidad dejada por los globales (RF-083)
}

pub trait SocketHandler: Send + Sync + 'static {
    /// Antes del 101; un `Err` se materializa en Problem Details (RF-198).
    fn authorize(&self, _ctx: &SocketContext) -> Result<()> { Ok(()) }

    /// Vive mientras la conexión vive; al volver, el canal cierra con 1000 (RF-199).
    fn handle(
        &self,
        ctx: SocketContext,
        conn: Box<dyn SocketConnection>,
    ) -> BoxFuture<'static, Result<()>>;
}

pub struct UpgradeDef {
    pub path: String,                    // "/:nombre" (RP-003), normalizado (RF-018)
    pub handler: Arc<dyn SocketHandler>,
}

/// Handshake aceptado: el handler y el contexto que ya lleva la identidad.
pub struct Handshake {
    pub context: SocketContext,
    pub handler: Arc<dyn SocketHandler>,
}

pub enum Negotiation {
    Accept(Handshake),   // la plataforma completa el 101 y llama a `handle`
    Reject(Response),    // 401/403/429/404 en Problem Details (RP-024)
}
```

**Handshake, paso a paso.** (1) La plataforma reconoce una petición de upgrade
(`GET` + cabeceras `Upgrade`/`Connection`) dirigida a un `path` registrado y llama a
`HttpApp::negotiate`. (2) El núcleo busca el `UpgradeDef`, captura los parámetros y
ejecuta la **cadena global completa** con el contenedor inyectado, igual que una
ruta HTTP; un middleware puede cortocircuitar con 401, 403 o 429 (RF-082). (3) Si la
cadena termina, `authorize` decide con la identidad ya en `ctx.extensions` (RF-198).
(4) Solo entonces la plataforma responde `101 Switching Protocols` y llama a
`handle` con el canal. Cualquier rechazo es una respuesta HTTP normal, **sin**
cambiar de protocolo.

```rust
App::new()
    .middleware(Cors::from_config()?)                // CORS primero (RF-085)
    .middleware(JwtMiddleware::new(keys))            // identifica, no rechaza (§26)
    .middleware(RateLimit::new(60, Duration::from_secs(60), rate_key)?)  // handshake (RF-109)
    .module(tasks::module())
    .socket("/ws/tasks", TaskFeed::new())            // fase 0.8
    .run("0.0.0.0:3000").await?;
```

```rust
// Autorización por canal: la identidad la puso el middleware global; aquí se exige.
impl SocketHandler for TaskFeed {
    fn authorize(&self, ctx: &SocketContext) -> Result<()> {
        ctx.extensions.get::<Session>().map(|_| ()).ok_or(Error::Unauthorized)
    }

    fn handle(
        &self,
        _ctx: SocketContext,
        mut conn: Box<dyn SocketConnection>,
    ) -> BoxFuture<'static, Result<()>> {
        Box::pin(async move {
            let mut sub = self.hub.subscribe("tasks");
            loop {
                tokio::select! {
                    incoming = conn.recv() => match incoming {
                        Some(Ok(SocketMessage::Text(text))) => {
                            self.hub.broadcast("tasks", text).await;
                        }
                        Some(Ok(_)) | None => break,
                        Some(Err(err)) => return Err(err),
                    },
                    event = sub.recv() => match event {
                        Ok(payload) => {
                            let msg = match payload {
                                Payload::Text(text) => SocketMessage::Text(text),
                                Payload::Json(value) => SocketMessage::Text(value.to_string()),
                                Payload::Binary(bytes) => SocketMessage::Binary(bytes),
                            };
                            conn.send(msg).await?;
                        }
                        Err(Lagged(_)) => {   // cliente lento: 1013, no mensajes perdidos en silencio
                            conn.close(1013, "cliente lento".to_owned()).await;
                            return Ok(());
                        }
                    },
                }
            }
            Ok(())
        })
    }
}
```

| ID | Requisito |
|---|---|
| RF-194 | `App::socket(path, handler)` DEBE registrar un canal en `HttpApp::upgrades`. La ruta usa `/:nombre` (RP-003), se normaliza como RF-018 y **no** participa del 404/405 del `fallback`. Los canales se declaran en `App`, no en módulos, y esta fase no aplica prefijo de módulo. |
| RF-195 | `SocketHandler` DEBE recibir `SocketContext` con `path`, `params`, `container` y `extensions`; `params` tiene la forma de `PathParams` (RP-003) y `container` es el contenedor de la app (RF-022). Un `Err` de `handle` se registra y el canal cierra con 1011. |
| RF-196 | `Limits` gana `socket_message_limit_bytes` (**1 MiB** por defecto) y `socket_outbound_queue` (**64** por defecto). Un mensaje entrante mayor que el límite DEBE cerrarse con **1009** sin entregarse al handler; un cliente que no drena la cola de salida DEBE cerrarse con **1013** y `send` DEBE devolver `Err`. |
| RF-197 | `SocketMessage` DEBE cubrir texto, binario, ping, pong y cierre, y la plataforma NO DEBE inventar mensajes: responde los `Ping` con `Pong` y entrega lo demás. `recv` devuelve `None` con el canal cerrado; `send` después del cierre devuelve `Err`. |
| RF-198 | `authorize` DEBE correr **antes** del 101 con la identidad que dejaron los middlewares globales en `extensions` (RF-083); un `Err` se materializa como Problem Details (401/403) y **no** hay cambio de protocolo. |
| RF-199 | Cierres: `handle` termina en `Ok` → **1000**; error o `panic` → **1011** (el `panic` se aísla por conexión y no tumba el servidor, RF-073); `ShutdownSignal` → **1001** dentro de `shutdown_grace` (RP-026). |
| RF-200 | `rdd_socket::Hub` DEBE ofrecer salas por nombre: `subscribe(topic)` devuelve una `Subscription` con `recv()`; `broadcast(topic, payload)` entrega a todas las suscripciones vivas y devuelve cuántas recibieron; `broadcast` NO DEBE bloquear al emisor. |
| RF-201 | La presencia DEBE ser el conjunto de suscripciones vivas: soltar la `Subscription` (fin de `handle`, error o desconexión) elimina al miembro y `members(topic)` lo refleja. El hub vive en el proceso: sin persistencia, sin reconexión automática y sin coordinación entre procesos (§2.2). |

### 10.5 Hub de tiempo real (`rdd-socket`)

`rdd-core` solo conoce el puerto. Las salas, la presencia y el reparto del mensaje
viven en `rdd-socket`, un crate opcional de la fachada (feature `socket`) que
depende solo de `rdd-core` y de crates neutrales (RA-017).

```rust
// rdd-socket
pub struct Hub { /* salas: nombre → canal de difusión acotado */ }

impl Hub {
    pub fn new() -> Self;
    /// Suscripción viva mientras se sostenga; soltarla es salir de la sala (RF-201).
    pub fn subscribe(&self, topic: &str) -> Subscription;
    /// Difunde a la sala y devuelve cuántas suscripciones recibieron (RF-200).
    pub async fn broadcast(&self, topic: &str, msg: impl Into<Payload>) -> usize;
    /// Presencia: miembros vivos de la sala (RF-201).
    pub fn members(&self, topic: &str) -> Vec<String>;
}
```

`Subscription::recv()` devuelve `Result<Payload, Lagged>`: un suscriptor que se
atrasa más de `socket_outbound_queue` mensajes recibe `Lagged` en vez de perder
eventos en silencio, y el handler decide (el ejemplo de §10.4 cierra con 1013). El
hub se registra como singleton en el contenedor, así que un handler de §10.4 lo
obtiene por `ctx.container` o por inyección, igual que un service.

| ID | Requisito |
|---|---|
| RF-202 | `Hub` DEBE ser seguro para compartirse entre tareas (`Send + Sync`) y su `broadcast` NO DEBE serializar la entrega: una suscripción lenta no retrasa a las demás. |
| RF-203 | El hub NO DEBE conservar mensajes: una sala vacía no guarda historial y una `Subscription` nueva solo ve lo emitido a partir de su creación. La persistencia de eventos es de la aplicación, no del framework. |
| RF-204 | `rdd-socket` DEBE publicar `Payload` con las variantes `Text`, `Json` y `Binary`, con `From<String>`, `From<&str>` y `From<serde_json::Value>`, para que el handler no construya JSON a mano ni el hub conozca el protocolo. |

**Lo que este hub no es.** No reemplaza a un bus de eventos ni a pub/sub entre
instancias: si la app corre en varios procesos, cada uno tiene su propio hub y un
cliente conectado a uno no ve lo del otro (§2.2). Esa limitación es explícita a
propósito: el caso de una instancia queda resuelto sin añadir infraestructura, y la
vía de extensión (Redis pub/sub) no exige tocar el puerto de §10.4.

### 10.6 Servidor MCP: protocolo (`rdd-mcp`)

**MCP** (Model Context Protocol) es el protocolo con el que un cliente de LLM
—Claude Desktop, un IDE o el MCP Inspector— descubre y ejecuta *tools* de un
proceso. `rdd-mcp` es un crate **opcional** de la fachada (feature `mcp`) que
implementa JSON-RPC 2.0 a mano y expone las tools de un módulo (§2.1). Una tool es
otro **adaptador de entrada**, como el controller: traduce argumentos, llama al
caso de uso y devuelve contenido; no decide reglas de negocio (§5.1, RA-019,
ADR-22).

El protocolo no conoce el transporte (ADR-22): `McpServer` convierte mensajes en
respuestas y notificaciones; §10.7 los escribe por stdio y §10.8 los sirve por
HTTP en `/mcp`. Esta fase implementa `initialize`, `ping`, `tools/list` y
`tools/call`; `resources/*`, `prompts/*` y las capacidades de sampling quedan
fuera (§2.2).

```rust
// rdd-mcp — API pública
pub trait Tool: Send + Sync + 'static {
    fn name(&self) -> &str;
    fn description(&self) -> &str;
    /// JSON Schema del objeto `arguments`; se publica tal cual en tools/list.
    fn input_schema(&self) -> serde_json::Value;
    fn call(
        &self,
        args: serde_json::Value,
        ctx: ToolContext,
    ) -> rdd_core::http::BoxFuture<'static, rdd::Result<CallToolResult>>;
}

pub struct McpServer { /* serverInfo + registro de tools */ }

impl McpServer {
    pub fn new(name: &str, version: &str) -> Self;
    /// Valida nombre y duplicados al construir, nunca en tiempo de petición (RF-208).
    pub fn tool<T: Tool>(self, tool: T) -> Result<Self>;
}

impl ToolContext {
    /// `notifications/progress` si la petición trajo `_meta.progressToken` (RF-211).
    pub fn progress(&self, advance: f64, total: Option<f64>) -> Result<()>;
    /// `true` cuando el cliente canceló esta petición (RF-212).
    pub fn is_cancelled(&self) -> bool;
    /// Completa al cancelarse; se usa con `tokio::select!`.
    pub fn cancelled(&self) -> impl Future<Output = ()> + Send + '_;
    /// Valor que dejó el transporte en las extensiones de la petición (RF-228).
    /// Por stdio son las de `serve_stdio_with`; por HTTP, las de los globales.
    pub fn ext<T: Clone + Send + Sync + 'static>(&self) -> Option<T>;
    /// Servicio del contenedor que dejó la petición (RF-084, RF-228), igual que
    /// `Request::resolve`. Es lo que evita guardar servicios en la tool.
    pub fn resolve<T: rdd_core::http::FromContainer>(&self) -> Result<T>;
}

pub struct CallToolResult { pub content: Vec<Content>, pub is_error: bool }

impl CallToolResult {
    pub fn text(text: impl Into<String>) -> Self;
    pub fn json(value: serde_json::Value) -> Self;   // contenido de tipo texto
    pub fn error(text: impl Into<String>) -> Self;   // isError = true
}
```

`Content` solo tiene la variante de texto en 0.7; imagen, audio y recursos quedan
para cuando entren las capacidades correspondientes (§2.2). Un resultado de tool
viaja como `{"content":[{"type":"text","text":"..."}],"isError":false}`.

**Versiones y capacidades.** Se aceptan `2025-11-25`, `2025-06-18`, `2025-03-26` y
`2024-11-05`. `initialize` responde con la versión del cliente si está en esa
lista, o con la más reciente soportada si no. El servidor declara solo
`{"tools":{"listChanged":false}}`: el registro es fijo y no envía
`notifications/tools/list_changed`.

| Método | Tipo | Comportamiento |
|---|---|---|
| `initialize` | request | Negocia versión, capacidades y `serverInfo` (RF-205). |
| `notifications/initialized` | notification | Marca la sesión lista; nunca tiene respuesta (RF-206). |
| `ping` | request | Responde `result: {}`; permitido antes del handshake (RF-206). |
| `tools/list` | request | Registro fijo con `name`, `description` e `inputSchema` (RF-208). |
| `tools/call` | request | Ejecuta una tool y devuelve contenido o error de tool (RF-209). |
| `notifications/cancelled` | notification | Cancela la petición en vuelo con ese id (RF-212). |
| Cualquier otro request | request | `-32601` (RF-206). |
| Cualquier otra notification | notification | Se ignora; las notificaciones no se responden (RF-207). |

| ID | Requisito |
|---|---|
| RF-205 | El servidor DEBE negociar la versión en `initialize` como se describe arriba y DEBE publicar `capabilities` y `serverInfo` con el nombre y la versión que recibió `McpServer::new`. Antes del handshake solo se atienden `initialize` y `ping`; otro request recibe `-32600`. Un segundo `initialize` recibe `-32600`. |
| RF-206 | Los únicos métodos soportados son los de la tabla; un request desconocido recibe `-32601` y una notificación desconocida se ignora. `notifications/initialized` no altera el resultado de los demás métodos más allá de cerrar el handshake. |
| RF-207 | El servidor DEBE validar JSON-RPC 2.0: línea ilegible → `-32700` con `id: null`; mensaje sin `jsonrpc`/`method` o con tipos inválidos → `-32600`; `id` se repite **exactamente** (número o cadena) en la respuesta; una petición sin `id` es una notificación y nunca genera respuesta. |
| RF-208 | `tools/list` DEBE devolver, en orden de registro, `{tools:[{name, description, inputSchema}]}`. El nombre DEBE cumplir `[A-Za-z0-9_-]{1,64}` y ser único; un duplicado o un nombre inválido es error de construcción de `McpServer`, no de petición. `inputSchema` DEBE ser un objeto JSON Schema con `"type":"object"`. |
| RF-209 | `tools/call` recibe `{name, arguments}`: `arguments` ausente equivale a `{}` y debe ser objeto; nombre desconocido o argumentos no-objeto → `-32602` nombrando la tool. El `Ok` de la tool se devuelve como `{content, isError}`; un `Error` del dominio se devuelve como `isError: true` con su mensaje público, nunca como error JSON-RPC. |
| RF-210 | Un `panic` dentro de una tool NO DEBE tumbar el proceso: se aísla en su tarea y la petición recibe `-32603`; el servidor sigue atendiendo. Un `Error::Internal` se presenta como `isError: true` con un mensaje genérico y el detalle va a `stderr` (RN-030, RF-103). |
| RF-211 | Si `params._meta.progressToken` existe (cadena o número), `ToolContext::progress` DEBE emitir `notifications/progress` con ese token, `progress` y, si se indicó, `total`; sin token es un no-op exitoso. Las notificaciones se emiten antes del resultado de la tool que las origina. |
| RF-212 | `notifications/cancelled` con `{requestId, reason?}` DEBE cancelar la `tools/call` en vuelo con ese id: `ToolContext::is_cancelled` pasa a `true`, la petición cancelada **no** recibe respuesta y un id desconocido se ignora. El servidor sigue atendiendo el resto. |
| RF-213 | El servidor NO DEBE iniciar peticiones al cliente. Las únicas notificaciones que emite son `notifications/progress` (RF-211); no declara `logging` ni `tools/listChanged`, así que los logs van a `stderr`/`tracing` (§10.7, RF-219). |

### 10.7 Transporte stdio (`rdd-mcp`)

El cliente MCP lanza el proceso y habla con él por tuberías: `stdin` recibe
peticiones y `stdout` solo devuelve protocolo. Es el transporte que usan los
clientes locales sin abrir un puerto ni gestionar sesiones (ADR-21); el transporte
HTTP de §10.8 comparte el mismo `McpServer` y añade sesiones, pero no cambia los
métodos ni el formato de los mensajes.

```rust
// rdd-mcp
/// Proceso real: lee `stdin`, escribe `stdout`. Cada tool ve extensiones vacías.
pub async fn serve_stdio(server: McpServer) -> Result<()>;

/// Igual, sembrando las extensiones de cada `ToolContext` (RF-228). Es lo que
/// usa el demo para inyectar la identidad del proceso sin tocar las tools.
pub async fn serve_stdio_with(
    server: McpServer,
    ext: http::Extensions,
) -> Result<()>;

/// Mismo bucle sobre cualquier par lector/escritor; es lo que usan los tests.
pub async fn serve_io<R, W>(server: McpServer, reader: R, writer: W) -> Result<()>
where
    R: tokio::io::AsyncRead + Unpin,
    W: tokio::io::AsyncWrite + Unpin + Send + 'static;

/// `serve_io` con extensiones (RF-228).
pub async fn serve_io_with<R, W>(
    server: McpServer,
    reader: R,
    writer: W,
    ext: http::Extensions,
) -> Result<()>
where
    R: tokio::io::AsyncRead + Unpin,
    W: tokio::io::AsyncWrite + Unpin + Send + 'static;
```

```bash
# el cliente MCP arranca el binario con la bandera de la app (§26.7)
todo-app --mcp
```

| ID | Requisito |
|---|---|
| RF-214 | Cada mensaje DEBE ocupar una línea: JSON compacto en UTF-8, terminado en `\n`, sin BOM y sin saltos internos (van escapados en las cadenas). Una línea mayor a `MAX_LINE_BYTES` (8 MiB) se descarta y se responde `-32700` con `id: null`, sin matar el proceso. |
| RF-215 | Al cerrarse `stdin` (EOF) el servidor DEBE dejar de leer, cancelar las tools en vuelo, escribir lo que ya esté encolado y terminar con éxito; un `stdout` roto (cliente que se fue) también termina con éxito. El apagado no DEBE tardar más de 2 s. |
| RF-216 | Todas las escrituras DEBEN pasar por una única tarea escritora: las líneas nunca se intercalan y cada una se vacía al escribirse. Las respuestas concurrentes pueden llegar en cualquier orden; el `id` es lo que las empareja. El resultado de `initialize` se escribe antes de despachar el resto. |
| RF-217 | Cada `tools/call` corre en su propia tarea: una tool lenta NO DEBE bloquear `ping`, `tools/list`, `notifications/cancelled` ni otra tool. Como máximo hay 64 en vuelo; por encima se responde `-32603` sin ejecutar. |
| RF-218 | `serve_stdio` DEBE ser la única puerta del proceso y `serve_io` la de las pruebas; `McpServer` NO conoce `App` ni el contenedor: la app resuelve sus services y construye las tools, igual que un controller (ADR-22). |
| RF-219 | `stdout` es exclusivamente protocolo. Trazas, avisos y errores van a `stderr` con `tracing` (RN-040); una línea de log en `stdout` rompería el cliente. |

### 10.8 Transporte MCP sobre HTTP (`/mcp`)

La fase 0.7 dejó el protocolo separado del transporte (ADR-22) y solo stdio. Esta
sección añade el **Streamable HTTP** de MCP en una única ruta `/mcp`: un IDE en
otra máquina o un agente alojado usan las mismas tools que ya expone `rdd-mcp`.
Los métodos y códigos de §10.6 no cambian; lo que cambia es cómo viajan los
mensajes, cómo se identifica una sesión y cómo se entrega el progreso.

El transporte se parte en dos piezas para no romper RA-018 (ADR-23):

| Pieza | Dónde | Qué hace |
|---|---|---|
| `McpHttp` | `rdd-mcp` | Semántica del transporte sin servidor: sesiones, cabeceras, versiones, JSON vs SSE, cancelación entre POSTs y guardián de entrada. Habla `rdd_core::http::{Request, Response}` y una cola de `Bytes`. |
| Montaje `/mcp` | `rdd-axum`, feature `mcp-http` | Lee el cuerpo con límite, ejecuta `HttpApp::prepare` (RP-028), llama a `McpHttp::handle` y vuelca la cola SSE en el cuerpo con `Body::from_stream` (RP-029). |

```rust
// rdd-mcp — transporte HTTP neutral
pub struct McpHttpConfig { /* ruta, orígenes, sesiones, guardián */ }

impl McpHttpConfig {
    /// `/mcp`, ningún `Origin` permitido, 1024 sesiones, 30 min y 64 en vuelo.
    pub fn new() -> Self;
    /// Ruta del montaje; por defecto `/mcp` (RF-222).
    pub fn path(self, path: impl Into<String>) -> Self;
    /// Orígenes de navegador aceptados; vacío = solo peticiones sin `Origin`.
    pub fn allowed_origins<I, S>(self, origins: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>;
    pub fn max_sessions(self, max: usize) -> Self;
    pub fn session_ttl(self, ttl: std::time::Duration) -> Self;
    pub fn max_in_flight(self, max: usize) -> Self;
    /// Se ejecuta después de los globales; `Err` se responde como Problem Details.
    pub fn authorize<F>(self, f: F) -> Self
    where
        F: Fn(&rdd_core::http::Request) -> rdd_core::Result<()> + Send + Sync + 'static;
}

impl McpHttp {
    pub fn new(server: McpServer) -> Self;
    pub fn config(self, config: McpHttpConfig) -> Self;
    /// `req` ya pasó por `HttpApp::prepare` (RP-028).
    pub async fn handle(&self, req: rdd_core::http::Request) -> McpHttpResponse;
    /// Cancela lo que esté en vuelo y olvida las sesiones (RF-229).
    pub async fn shutdown(&self);
}

pub enum McpHttpResponse {
    Json(rdd_core::http::Response), // 200 con JSON-RPC, o 4xx del protocolo
    Accepted,                       // 202: era una notificación
    NoContent,                      // 204: DELETE o tools/call cancelada
    Sse(SseStream),                 // 200 text/event-stream
}

/// Eventos ya enmarcados en SSE; la plataforma solo los bombea al cuerpo.
pub struct SseStream { /* receptor de `Bytes` */ }
impl SseStream {
    pub fn into_receiver(self) -> tokio::sync::mpsc::Receiver<bytes::Bytes>;
}
```

```rust
// rdd-axum, feature `mcp-http`
impl AxumPlatform {
    /// Monta el `McpHttp` en su ruta (RP-029). Un choque con una ruta HTTP o un
    /// canal impide arrancar (RF-222).
    pub fn mcp(self, mcp: rdd_mcp::McpHttp) -> Self;
}
```

```rust
// main.rs del usuario — el mismo `McpServer` de stdio, ahora sobre el router
let mcp = McpHttp::new(server).config(
    McpHttpConfig::new()
        .allowed_origins(["https://app.example.com"])
        .authorize(require_session),
);
App::new()
    .module(tasks::module())
    .run_on(AxumPlatform::new().mcp(mcp), "0.0.0.0:3000")
    .await
```

**Versiones.** Por HTTP se sirven `2025-11-25` y `2025-06-18`. Las otras dos que
acepta stdio no se sirven aquí: `2025-03-26` permitía *batching* y `2024-11-05`
usa el transporte SSE heredado de dos extremos (ADR-24). Un `initialize` que pide
una versión no servida responde con la más reciente soportada, como manda §10.6.

| Situación | HTTP | Cuerpo |
|---|---|---|
| `initialize` correcto | 200 | JSON-RPC + `Mcp-Session-Id` |
| Request correcto sin progreso | 200 | JSON-RPC |
| Request con `progressToken` y SSE aceptado | 200 | `text/event-stream` |
| Notificación válida | 202 | vacío |
| `DELETE` con sesión | 204 | vacío |
| POST original de una tool cancelada | 204 / flujo SSE cerrado | vacío |
| Sin `Mcp-Session-Id` fuera de `initialize` | 400 | Problem Details |
| Sesión desconocida o expirada | 404 | Problem Details |
| Versión no servida o distinta de la sesión | 400 | Problem Details |
| `Origin` de navegador no permitido | 403 | Problem Details |
| `authorize` o un global rechazan | 401/403 | Problem Details |
| `Content-Type` distinto de `application/json` | 415 | Problem Details |
| Cuerpo mayor a `limits.body_limit_bytes` | 413 | Problem Details (RP-006) |
| `Accept` sin JSON ni SSE | 406 | Problem Details |
| Límite global de `RateLimit` | 429 | Problem Details (RF-107) |
| Arreglo (batching) en el cuerpo | 400 | JSON-RPC `-32600` con `id: null` |
| JSON ilegible | 400 | JSON-RPC `-32700` con `id: null` |
| Método HTTP distinto de POST/DELETE | 405 | Problem Details + `Allow` |
| Alta de sesión sobre `max_sessions` | 503 | Problem Details |

| ID | Requisito |
|---|---|
| RF-222 | Con la feature `mcp-http`, `AxumPlatform::mcp(mcp)` DEBE montar el `McpHttp` en su ruta (por defecto `/mcp`) sobre **todos** los métodos, para que la cadena global (CORS, JWT, RateLimit) se ejecute antes de decidir (RP-028). La ruta participa de RP-008 (`/mcp` y `/mcp/`). Un `path` inválido, duplicado o que colisiona con una ruta HTTP o un canal de §10.4 DEBE impedir el arranque con un `PlatformError` que nombre la ruta. Sin la feature o sin `.mcp(...)` el router no cambia; `HttpApp::dispatch` no sirve `/mcp` y una petición ahí recibe el 404 del `fallback` (§4.5). |
| RF-223 | `initialize` sin `Mcp-Session-Id` DEBE crear una sesión con id UUID v4, devolverla en la cabecera `Mcp-Session-Id` de esa respuesta y fijar la versión negociada. Las demás peticiones DEBEN traer una sesión viva: sin cabecera → 400; id desconocido o expirado → 404, para que el cliente reinicialice; un segundo `initialize` dentro de una sesión viva recibe `-32600` (RF-205). Las sesiones viven en memoria del proceso, caducan tras `session_ttl` sin uso y el alta que supera `max_sessions` recibe 503. `DELETE /mcp` con sesión responde 204 y la elimina; sin sesión → 400; desconocida → 404. |
| RF-224 | `POST /mcp` DEBE llevar `Content-Type: application/json` (415 si no) y **un solo** mensaje JSON-RPC: un arreglo se rechaza con 400 y `-32600` (ADR-24). El cuerpo se limita con `limits.body_limit_bytes` y, por encima, se responde 413 en Problem Details sin ejecutar la tool (RP-006). `Accept` DEBE incluir `application/json` o `text/event-stream`; si no, 406. Una notificación válida responde **202 sin cuerpo**; un request, **200** con el mensaje de §10.6, salvo el caso SSE de RF-226. Un JSON ilegible es 400 con `-32700`; los demás errores del protocolo viajan con HTTP 200 y su código de §10.6. `initialize` responde siempre JSON, aunque el cliente acepte SSE. |
| RF-225 | Por HTTP se sirven `2025-11-25` y `2025-06-18`. `initialize` negocia solo entre esas dos: repite la pedida si está soportada y, si no, devuelve la más reciente (RF-205). Las peticiones posteriores usan la versión de la sesión: sin `MCP-Protocol-Version` se asume la de la sesión; una cabecera que no coincida, o una versión no servida por HTTP (`2025-03-26`, `2024-11-05`), responde 400 nombrando las soportadas. La respuesta repite `MCP-Protocol-Version` con la versión de la sesión. Esas dos versiones siguen disponibles por stdio (§10.7). |
| RF-226 | Un request con `params._meta.progressToken` y `Accept: text/event-stream` DEBE responderse como `text/event-stream` con `Cache-Control: no-store`: un evento por mensaje (`event: message` + `data:` con el JSON compacto en una línea + línea en blanco), las `notifications/progress` de RF-211 antes del mensaje final, y el flujo **termina** al escribir la respuesta. No hay `id:` ni reanudación: `Last-Event-ID` se ignora (ADR-24). Un `progressToken` sin SSE aceptado → 406. Si el cliente cierra la conexión, el envío falla, se cancela la tool en vuelo (RF-227) y no queda trabajo huérfano. |
| RF-227 | Las peticiones en vuelo se registran **por sesión**, no por conexión, así que `notifications/cancelled` puede llegar en otro POST. La notificación responde 202 y cancela el `tools/call` con ese id: `ToolContext::is_cancelled` pasa a `true`, la tool deja de esperar y su POST original no entrega mensaje (204 en JSON, flujo cerrado sin evento en SSE). Un id desconocido se ignora y la sesión sigue atendiendo. |
| RF-228 | `McpHttpConfig::allowed_origins` DEBE validar `Origin` antes de atender: vacío (por defecto) acepta solo peticiones sin `Origin` (clientes no navegador) y una petición de navegador con origen no listado recibe 403 en Problem Details sin ejecutar tools. Tras los globales, `authorize(&Request)` decide la autorización del punto de entrada, como `SocketHandler::authorize` (RP-024): `Ok` continúa y `Err` se responde con el mapeo del núcleo. `McpHttp` DEBE poner las extensiones de la petición preparada —incluido el `Arc<Container>` de RF-084— en cada `ToolContext`, para que una tool lea la identidad con `ctx.ext::<Session>()` y el service con `ctx.resolve()` (ADR-25); `serve_stdio_with`/`serve_io_with` hacen lo mismo con las suyas y `serve_stdio`/`serve_io` usan unas vacías. |
| RF-229 | Cada sesión admite `max_in_flight` (64) `tools/call` simultáneas, como stdio (RF-217); por encima se responde `-32603` sin ejecutar. Las tools de una misma sesión y de sesiones distintas no se bloquean entre sí. Al completarse `ShutdownSignal`, el montaje DEBE llamar a `McpHttp::shutdown()` para cancelar lo que esté en vuelo, cerrar los flujos SSE y olvidar las sesiones dentro de `shutdown_grace` (RP-009); un cliente que reconecta recibe 404 y reinicializa. |
| RF-230 | Todas las respuestas de `/mcp` DEBEN llevar `Cache-Control: no-store`. El id de sesión es una credencial y NO DEBE aparecer en los logs (RN-032); se registran método, tool y resultado con `tracing` (RN-040), nunca en `stdout` (RF-219). |
| RF-231 | `example/todo-app --mcp-http` DEBE montar `/mcp` sobre el mismo servidor REST y el mismo contenedor, protegerlo con la receta JWT de §26.3 y dejar que las tools lean `Session` del contexto. Sin `Bearer` → 401; con token, `create_task`, `list_tasks` y `complete_task` operan sobre las tareas del dueño del token, y el filtro del caso de uso (§26.5) sigue devolviendo 404 para recursos ajenos. |
| RF-232 | Los casos M-10 a M-15 DEBEN cubrir §10.8 contra un `AxumPlatform` real en un puerto efímero, y M-16 el demo con dos usuarios (§20, §26.8). |

### 10.9 GraphQL (`/graphql`)

La fase 0.10 añade GraphQL como **entrada opcional** sobre el mismo `HttpApp` y el
mismo contenedor: consultas, mutaciones y suscripciones, más un explorer
profesional embebido.
No sustituye a REST (§2.1): es otra forma de entrar a los casos de uso, con las
mismas reglas de identidad y los mismos globales.

El motor es propio y se parte en dos piezas, por la misma razón que MCP (ADR-23):

| Pieza | Dónde | Qué hace |
|---|---|---|
| `Schema`, parser, ejecutor, introspección, `GraphqlHttp` y explorer | `rdd-graphql` | Semántica sin servidor: documento, variables, validación, ejecución, formato SSE y HTML. Habla `rdd_core::http::{Request, Response}` y una cola de `Bytes`. |
| Montaje `/graphql` | `rdd-axum`, feature `graphql` | Lee el cuerpo con límite, ejecuta `HttpApp::prepare` (RP-028), llama a `GraphqlHttp::handle` y vuelca el `SseStream` o el HTML con `Body::from_stream` (RP-030, RP-031). |

```rust
// rdd-graphql — motor y entrada neutral
pub struct Schema { /* raíces y tipos, inmutable */ }

impl Schema {
    pub fn builder() -> SchemaBuilder;
    /// Ejecuta una operación de consulta o mutación y devuelve `{"data", "errors"}`.
    pub async fn execute(&self, ctx: &GraphqlContext, req: GraphqlRequest) -> serde_json::Value;
    /// ¿La operación seleccionada (por `operation_name`) es una suscripción?
    pub fn is_subscription(&self, req: &GraphqlRequest) -> bool;
    /// Arranca la suscripción: cada elemento es un payload `{"data"|"errors"}`.
    pub async fn subscribe(
        &self,
        ctx: &GraphqlContext,
        req: GraphqlRequest,
    ) -> rdd_core::Result<GraphqlStream<serde_json::Value>>;
}

#[derive(Default)]
pub struct SchemaBuilder { /* … */ }

impl SchemaBuilder {
    pub fn query<R: GraphqlRoot>(self) -> Self;
    pub fn mutation<R: GraphqlRoot>(self) -> Self;
    pub fn subscription<R: GraphqlRoot>(self) -> Self;
    /// Valida nombres y tipos; un esquema inválido es error de arranque (RF-244).
    pub fn build(self) -> rdd_core::Result<Schema>;
}

#[derive(Clone)]
pub struct GraphqlContext { /* Arc<Container> + extensiones de la petición */ }

impl GraphqlContext {
    /// Identidad puesta por los globales, p. ej. `ctx.ext::<Session>()` (RF-239).
    pub fn ext<T: Clone + Send + Sync + 'static>(&self) -> Option<T>;
    /// Recurso registrado en el contenedor, sin `FromContainer`.
    pub fn get<T: Clone + Send + Sync + 'static>(&self) -> Option<T>;
    /// Provider construido por el contenedor (`#[service]`, §6.3).
    pub fn resolve<T: FromContainer>(&self) -> rdd_core::Result<T>;
}

pub struct GraphqlRequest {
    pub query: String,
    pub operation_name: Option<String>,
    pub variables: Option<serde_json::Value>, // objeto, o `None`
}

/// Lo que devuelve un campo de suscripción (RF-240).
pub struct GraphqlStream<T> { /* mpsc::Receiver<T> */ }

impl<T> GraphqlStream<T> {
    pub fn new(receiver: tokio::sync::mpsc::Receiver<T>) -> Self;
}

pub struct GraphqlHttpConfig { /* ruta, explorer, profundidad, guardián */ }

impl GraphqlHttpConfig {
    /// `/graphql`, explorer activo, profundidad máxima 16.
    pub fn new() -> Self;
    pub fn path(self, path: impl Into<String>) -> Self;
    /// GET sin `query` sirve el explorer; `false` responde 404 (RF-241).
    pub fn explorer(self, enabled: bool) -> Self;
    /// Si es `true`, el documento del explorer se sirve sin ejecutar `authorize`;
    /// las operaciones siguen exigiendo el guardián (RF-239, RF-242).
    pub fn public_explorer(self, enabled: bool) -> Self;
    /// Anidamiento máximo de conjuntos de selección (RF-235, RF-242).
    pub fn max_depth(self, max: usize) -> Self;
    /// Se ejecuta después de los globales; `Err` se responde como Problem Details.
    pub fn authorize<F>(self, f: F) -> Self
    where
        F: Fn(&rdd_core::http::Request) -> rdd_core::Result<()> + Send + Sync + 'static;
}

impl GraphqlHttp {
    pub fn new(schema: Schema) -> Self;
    pub fn config(self, config: GraphqlHttpConfig) -> Self;
    /// `req` ya pasó por `HttpApp::prepare` (RP-028).
    pub async fn handle(&self, req: rdd_core::http::Request) -> GraphqlHttpResponse;
    /// Cancela las suscripciones en vuelo al apagar (RF-238).
    pub async fn shutdown(&self);
}

pub enum GraphqlHttpResponse {
    Json(rdd_core::http::Response), // 200 con `{data, errors}`, o 4xx de transporte
    Html(rdd_core::http::Response), // 200 text/html: explorer
    Sse(SseStream),                 // 200 text/event-stream: suscripción
}

/// Eventos ya enmarcados en SSE; la plataforma solo los bombea al cuerpo (RP-031).
pub struct SseStream { /* receptor de `Bytes` */ }

impl SseStream {
    pub fn into_receiver(self) -> tokio::sync::mpsc::Receiver<bytes::Bytes>;
}
```

```rust
// rdd-axum, feature `graphql`
impl AxumPlatform {
    /// Monta el `GraphqlHttp` en su ruta (RP-030). Un choque con una ruta HTTP,
    /// un canal, `/mcp` u otro `/graphql` impide arrancar (RF-233).
    pub fn graphql(self, graphql: rdd_graphql::GraphqlHttp) -> Self;
}
```

```rust
// main.rs del usuario — esquema, guardián JWT y montaje
let schema = Schema::builder()
    .query(Query)
    .mutation(Mutation)
    .subscription(Subscription)
    .build()?;
let graphql = GraphqlHttp::new(schema).config(
    GraphqlHttpConfig::new().authorize(require_session),
);
App::new()
    .module(tasks::module())
    .run_on(AxumPlatform::new().graphql(graphql), "0.0.0.0:3000")
    .await
```

**El esquema es el tipo Rust (ADR-27).** No hay SDL aparte ni codegen en build:

```rust
// tasks/presentation/task_graphql.rs
#[derive(GraphqlObject)]
pub struct Task {
    pub id: Uuid,          // se expone como `ID`
    pub title: String,
    pub done: bool,
    #[graphql(skip)]
    pub owner_id: Uuid,    // no viaja al cliente
}

#[derive(GraphqlInput)]
pub struct CreateTaskInput {
    pub title: String,
}

#[graphql_object(query)]
impl Query {
    /// Tareas del usuario del token.
    async fn tasks(&self, ctx: &GraphqlContext) -> Result<Vec<Task>> { /* … */ }

    async fn task(&self, ctx: &GraphqlContext, id: Uuid) -> Result<Option<Task>> { /* … */ }
}

#[graphql_object(mutation)]
impl Mutation {
    async fn create_task(&self, ctx: &GraphqlContext, input: CreateTaskInput) -> Result<Task> { /* … */ }
}

#[graphql_object(subscription)]
impl Subscription {
    /// Cambios de tareas del usuario del token.
    async fn task_changed(&self, ctx: &GraphqlContext) -> Result<GraphqlStream<Task>> { /* … */ }
}
```

Los campos de salida admiten `String`, `bool`, `i32`, `f64`, `Uuid` (como `ID`),
structs con `#[derive(GraphqlObject)]`, `Option<T>` y `Vec<T>`. Los de entrada
admiten además `#[derive(GraphqlInput)]` y las mismas composiciones. Cualquier
otro tipo —incluidos `i64`, `u64` y campos con lifetime— es un diagnóstico de
compilación (RDD0501). Los nombres de campo pasan de `snake_case` a `camelCase`,
salvo que `#[graphql(name = "…")]` —en el tipo o en el campo— publique otro
nombre; `#[graphql(skip)]` excluye el campo,
y el doc comment es la `description` que publica la introspección.

**Documento aceptado.** El subconjunto es acotado y suficiente para un cliente
normal (Apollo, graphiql, urql):

- Operaciones `query`, `mutation` y `subscription`, con nombre opcional; sin
  nombre y con varias operaciones en el documento, `operationName` es obligatorio.
- Variables `$id: ID!` con tipos nullable, lista y no-null, y valor por defecto
  opcional; los valores de argumento pueden ser literales o variables.
- Aliases (`alias: field`), fragmentos con nombre y fragmentos inline `... on T`;
  como no hay interfaces ni uniones, la condición debe ser el tipo actual.
- Directivas `@skip(if: …)` y `@include(if: …)`. Cualquier otra directiva, un
  valor de enum o una definición de tipo en el documento son errores de validación.
- `__typename` en cualquier selección, y la introspección de RF-237.
- Anidamiento de conjuntos de selección hasta `max_depth` (16 por defecto); al
  superarlo se responde error de validación sin ejecutar resolutor alguno.

**Formato de errores.** Los errores de documento, validación y ejecución viajan
con **HTTP 200** en `errors`, como manda la especificación de GraphQL:

```json
{
  "data": null,
  "errors": [
    { "message": "campo desconocido `titel` en `Task`", "locations": [{ "line": 1, "column": 9 }], "path": ["task", "titel"] }
  ]
}
```

`message` nunca incluye el detalle interno de un `Error`: se registra con
`tracing` (RN-040) y el cliente recibe un texto genérico (RF-244). Un error en un
campo nullable deja `null` en ese campo y conserva el resto de `data`; en un
campo no-null el `null` burbujea hasta el primer ancestro nullable.

**Suscripciones por SSE.** Igual que `/mcp` (RF-226), la respuesta es
`text/event-stream` con `Cache-Control: no-store`, pero con el formato
`graphql-sse`, que es lo que hablan los clientes de GraphQL sobre HTTP:

```
event: next
data: {"data":{"taskChanged":{"id":"…","title":"…","done":false}}}

: ping

event: complete
data: {}
```

Un error de ejecución en una suscripción se entrega como `event: next` con
`{"errors":[…]}`; el flujo termina después con `event: complete`. No hay
reanudación (`Last-Event-ID` se ignora) y no se abre ningún WebSocket (ADR-28).
La suscripción exige un único campo raíz.

| Situación | HTTP | Cuerpo |
|---|---|---|
| POST con consulta o mutación válida | 200 | JSON `{data, errors?}` |
| Error de documento, validación o ejecución | 200 | JSON `{data?, errors}` |
| POST de una suscripción con `Accept: text/event-stream` | 200 | `text/event-stream` |
| POST de una suscripción sin SSE aceptado | 406 | Problem Details |
| GET sin `query` (explorer activo) | 200 | `text/html` |
| GET sin `query` (explorer desactivado) | 404 | Problem Details |
| GET con consulta | 200 | JSON `{data, errors?}` |
| GET con mutación o suscripción | 405 | Problem Details + `Allow: POST` |
| Método distinto de GET y POST | 405 | Problem Details + `Allow: GET, POST` |
| `Content-Type` distinto de `application/json` en POST | 415 | Problem Details |
| Cuerpo mayor a `limits.body_limit_bytes` | 413 | Problem Details (RP-006) |
| JSON ilegible, `variables` no es objeto o falta `query` | 400 | Problem Details |
| `Origin` de navegador no permitido por CORS | 403 | Problem Details (RF-090) |
| `authorize` o un global rechazan | 401/403 | Problem Details |
| Límite global de `RateLimit` | 429 | Problem Details (RF-107) |

`authorize` corre en todos los casos menos uno: con `public_explorer(true)`, el
`GET` sin `query` que sirve el documento del explorer queda exento para que un
navegador pueda abrirlo; cualquier operación (POST, GET con `query` y
suscripción) sigue pasando por el guardián (RF-239, RF-242). La CSP y el
`Cache-Control: no-store` no cambian.

| ID | Requisito |
|---|---|
| RF-233 | Con la feature `graphql`, `AxumPlatform::graphql(graphql)` DEBE montar el `GraphqlHttp` en su ruta (por defecto `/graphql`) sobre **todos** los métodos, para que la cadena global (CORS, JWT, RateLimit) se ejecute antes de decidir (RP-028); el método final lo juzga `GraphqlHttp` (GET y POST; el resto, 405 con `Allow`). La ruta participa de RP-008 (`/graphql` y `/graphql/`). Un `path` inválido, duplicado o que colisiona con una ruta HTTP, un canal de §10.4, un montaje `/mcp` u otro `/graphql` DEBE impedir el arranque con un `PlatformError` que nombre la ruta. Sin la feature o sin `.graphql(...)` el router no cambia; `HttpApp::dispatch` no sirve `/graphql` y una petición ahí recibe el 404 del `fallback` (§4.5). |
| RF-234 | `POST /graphql` DEBE aceptar `Content-Type: application/json` (415 si no) con un objeto `{query, operationName?, variables?}`; `query` es obligatoria y `variables`, si viene, DEBE ser objeto (400 en Problem Details). El cuerpo se limita con `limits.body_limit_bytes` (413 sin ejecutar nada, RP-006). `GET /graphql?query=…&operationName=…&variables=…` DEBE aceptar solo consultas e introspección: una mutación o una suscripción recibe 405 con `Allow: POST`, y `variables` viaja como JSON codificado en la URL. Si el documento tiene varias operaciones y no se indica `operationName` (o el nombre no existe), se responde **200** con `errors`. Cualquier método distinto de GET y POST recibe 405 con `Allow: GET, POST`. Todas las respuestas de `/graphql` DEBEN llevar `Cache-Control: no-store`, y el documento y las variables NO DEBEN aparecer en los logs; se registran operación, campos raíz y resultado con `tracing` (RN-040), nunca en `stdout`. |
| RF-235 | El documento DEBE aceptar operaciones `query`, `mutation` y `subscription`, variables con tipo nullable, lista y no-null y valor por defecto opcional, aliases, fragmentos con nombre, fragmentos inline sobre el tipo actual, `__typename`, valores literales (String, Int, Float, Boolean, null, lista y objeto) y las directivas `@skip` y `@include`. NO DEBE aceptar definiciones de tipo, valores de enum, interfaces, uniones, `@defer`, `@stream` ni otras directivas: se responden como error de validación. El anidamiento de conjuntos de selección se limita a `max_depth` y, al superarse, se responde error de validación sin ejecutar resolutores. |
| RF-236 | La ejecución DEBE validar el documento antes de resolver: campo o argumento desconocido, argumento obligatorio ausente, variable no declarada o de tipo incompatible, coerción de entrada fallida, selección vacía, fragmento desconocido o cíclico, y suscripción con más de un campo raíz producen entradas de `errors` con `message`, `locations` y, cuando exista, `path`. Los errores de documento, validación y ejecución viajan con HTTP 200; solo los errores de transporte son 4xx (RF-234). Un campo nullable que falla se entrega como `null` y el resto de `data` se conserva; un `null` en un campo no-null burbujea hasta el primer ancestro nullable y, si llega a la raíz, `data` es `null`. Los resolutores DEBEN ejecutarse sin bloquear el runtime y un `panic` en uno se captura y se convierte en error del campo. |
| RF-237 | La introspección DEBE cubrir el subconjunto que usan graphiql y los clientes de código: `__typename`, `__schema` con `queryType`, `mutationType`, `subscriptionType` y `types`, y `__type(name:)`, con `kind`, `name`, `description`, `fields(includeDeprecated:)` (con `name`, `description`, `args` y `type`), `inputFields` (con `name`, `description`, `type`, `defaultValue`) y la cadena `ofType` completa. Los escalares publicados son `Int`, `Float`, `String`, `Boolean` e `ID`; no se publican directivas, enums, interfaces ni uniones. Un `__type` con nombre desconocido devuelve `null`. |
| RF-238 | Una operación de suscripción DEBE responderse como `text/event-stream` con `Cache-Control: no-store` solo si `Accept` incluye `text/event-stream`; si no, 406 en Problem Details. El flujo emite un `event: next` con `data:` (payload `{"data"|"errors"}` en una línea), comentarios `: ping` como latido y un `event: complete` al cerrarse; no usa `id:` ni reanudación y `Last-Event-ID` se ignora. Si el cliente desconecta, la suscripción se cancela al cerrarse la cola y no queda tarea huérfana. Al completarse `ShutdownSignal`, el montaje DEBE llamar a `GraphqlHttp::shutdown()` para cerrar los flujos dentro de `shutdown_grace` (RP-009). No se ofrece transporte WebSocket para suscripciones (ADR-28). |
| RF-239 | `GraphqlHttpConfig::authorize(&Request)` DEBE ejecutarse después de los globales y antes de parsear o ejecutar: `Ok` continúa y `Err` se responde con el mapeo del núcleo a Problem Details, igual que `SocketHandler::authorize` (RP-024). El guardián DEBE cubrir las operaciones y las suscripciones; el documento del explorer también pasa por él salvo que `public_explorer(true)` esté activo, en cuyo caso solo el `GET` sin `query` queda exento. `GraphqlHttp` DEBE construir el `GraphqlContext` de cada operación con las extensiones de la petición preparada —incluido el `Arc<Container>` de RF-084— para que un resolutor lea la identidad con `ctx.ext::<Session>()`, un recurso con `ctx.get::<T>()` y un provider con `ctx.resolve()`. |
| RF-240 | Las macros DEBEN generar el esquema a partir del código: `#[derive(GraphqlObject)]` y `#[derive(GraphqlInput)]` publican los campos (con `snake_case` → `camelCase`, doc comment como `description`, `#[graphql(name = "…")]` en el tipo o en el campo, y `#[graphql(skip)]`), y `#[graphql_object(query \| mutation \| subscription)]` sobre un `impl` publica sus métodos como campos raíz. En un `impl` de raíz, cada método DEBE ser `async`, recibir `&GraphqlContext` y devolver `rdd::Result<T>`; en `subscription` el retorno es `rdd::Result<GraphqlStream<T>>`. Un tipo o firma no soportada es el diagnóstico RDD0501 y un nombre duplicado o reservado (`__`) es RDD0502, ambos con span exacto y `help:`. Las rutas absolutas de RN-012 se conservan. |
| RF-241 | El explorer DEBE servirse en `GET /graphql` sin `query` como `text/html; charset=utf-8`, autocontenido y embebido en el binario con `include_str!`: sin CDN, sin peticiones a terceros y sin recursos externos. La interfaz es una app Vue 3 + TypeScript + Tailwind + shadcn-vue compilada con Vite a un único HTML con JS y CSS inline; el artefacto se commitea y se regenera con un comando reproducible (`npm ci && npm run build`). DEBE ofrecer editor CodeMirror 6 con resaltado y autocompletado GraphQL al estilo VS Code —sugerencias al escribir y con Ctrl+Espacio, Tab indenta la selección o la línea y, con el desplegable abierto, Tab acepta la sugerencia activa—, árbol de esquema y documentación generados desde `__schema`, pestañas de variables y cabeceras (incluido `Authorization`), ejecución con estado, errores, tiempo y respuesta JSON, suscripción SSE leyendo el cuerpo de un POST con `fetch` (no `EventSource`, que no admite POST) con botón de detener, e historial local de operaciones. Usa el sistema de diseño «oxide forge» del sitio público (neutros cálidos, óxido, ámbar y verde ácido; tipografías Space Grotesk, Inter y JetBrains Mono con degradación a fuentes del sistema, sin descargas externas) con tema oscuro por defecto y variante clara. DEBE enviar `Content-Security-Policy: default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; connect-src 'self'` y `X-Content-Type-Options: nosniff`; la CSP no se relaja y el bundle no usa `eval`. Con `.explorer(false)` la ruta responde 404 en Problem Details. |
| RF-242 | `GraphqlHttpConfig` DEBE exponer `path` (por defecto `/graphql`), `explorer` (por defecto `true`), `public_explorer` (por defecto `false`) y `max_depth` (por defecto 16); un `max_depth` de 0 o un `path` vacío o sin `/` inicial DEBE fallar el arranque con un mensaje que nombre el campo. Los límites de cuerpo y de tiempo de apagado vienen de `Limits` y no se duplican (RF-017, RP-009). |
| RF-243 | La fachada DEBE declarar `graphql = ["dep:rdd-graphql", "rdd-axum/graphql"]` y reexportar `rdd_graphql` como `rdd::graphql` con `Schema`, `SchemaBuilder`, `GraphqlContext`, `GraphqlRequest`, `GraphqlStream`, `GraphqlHttp`, `GraphqlHttpConfig`, `GraphqlHttpResponse`, `SseStream` y las macros; `rdd-axum` DEBE declarar `graphql = ["dep:rdd-graphql"]`. Activar `graphql` sin `axum` es un error de compilación claro (RP-012) y `rdd-graphql` no aparece en el árbol de `rdd-core` ni de `rdd-hyper` (RA-021). |
| RF-244 | `SchemaBuilder::build` DEBE validar el esquema y fallar al arrancar si dos raíces publican un campo con el mismo nombre, si un tipo aparece dos veces con definiciones distintas, si un nombre empieza por `__`, o si una raíz declarada no expone ningún campo: el mensaje DEBE nombrar el tipo y el campo. Un `panic` o un `Error` interno de un resolutor NO DEBE tumbar la petición ni el servidor: se registra con `tracing` (RN-040) y el cliente recibe `errors[{message: "error interno"}]` con `path`, sin detalle interno. |

### 10.10 Documentación OpenAPI (`/api-docs`)

El documento OpenAPI es otra **entrada** de la app, no una fuente de rutas: lo
compone el usuario y el framework lo publica. Se parte en dos piezas por la
misma razón que MCP y GraphQL: el modelo, el builder, la validación y el HTML
viven en `rdd-openapi`, que solo usa los tipos neutros de `rdd_core::http`; el
montaje —leer el cuerpo con límite, ejecutar `prepare` y traducir la respuesta—
lo hace `rdd-axum` con la feature `openapi` (§4.4, RP-032). El documento se
embebe en la UI al construir `OpenApiHttp`, así que el HTML y el JSON salen del
mismo binario y no hay lecturas en tiempo de petición.

```rust
// openapi/mod.rs — el documento lo compone la app (§26.10)
use rdd::openapi::{OpenApi, OpenApiBuilder, Operation, Server, Tag};

pub fn document() -> OpenApi {
    OpenApiBuilder::new("todo-app", env!("CARGO_PKG_VERSION"))
        .description("API del demo autenticado")
        .server(Server::new("/"))
        .tag(Tag::new("tasks").description("Tareas del dueño del token"))
        .operation(
            "get",
            "/tasks",
            Operation::new("listTasks", "Lista las tareas del token")
                .tag("tasks")
                .bearer()
                .json_response(200, "Tareas", serde_json::json!({ "type": "array" })),
        )
        .build()
}
```

```rust
// main.rs — montaje (§26.10)
let docs = OpenApiHttp::new(openapi::document()).config(
    OpenApiHttpConfig::new()
        .path("/api-docs")
        .aliases(["/docs", "/swagger"])
        .docs(true)
        .public_docs(false)
        .strict_routes(true)
        .authorize(require_session),
);
app.run_on(AxumPlatform::new().openapi(docs), &addr).await;
```

El documento se valida **al montar**, antes de abrir el socket (RF-248): una
operación documentada que no exista, una ruta montada sin documentar con
`strict_routes(true)`, un `operationId` repetido o una ruta de la documentación
que choque con otra ruta impiden arrancar. La comparación normaliza `{id}` a
`:id` y la barra final, y el mensaje nombra método y ruta en vez de un conteo.

| Petición | Respuesta |
|---|---|
| `GET /api-docs` (o un alias) con `docs(true)` y autorizado | 200 `text/html; charset=utf-8` con la UI embebida |
| `GET /api-docs/openapi.json` | 200 `application/json; charset=utf-8` con el documento |
| Método distinto de GET | 405 Problem Details + `Allow: GET` |
| `docs(false)` | 404 Problem Details, después de autorizar |
| `authorize` rechaza | 401/403 Problem Details (salvo `public_docs(true)`) |
| Ruta desconocida bajo el montaje | 404 Problem Details |
| Cuerpo mayor a `limits.body_limit_bytes` | 413 Problem Details (RP-006) |

Todas las respuestas de `/api-docs` llevan `Cache-Control: no-store`; el HTML y
el JSON llevan `X-Content-Type-Options: nosniff`, y el HTML además la misma CSP
que el explorer: `default-src 'none'; script-src 'unsafe-inline';
style-src 'unsafe-inline'; connect-src 'self'`. La UI no se relaja: no hay CDN,
`eval` ni peticiones a terceros, y el «probar» usa `fetch` al mismo origen.

| ID | Requisito |
|---|---|
| RF-245 | `rdd-openapi` DEBE modelar OpenAPI 3.1 con tipos propios sobre `serde`: `OpenApi`, `Info`, `Server`, `Tag`, `PathItem`, `Operation`, `Parameter`, `ParameterLocation`, `RequestBody`, `MediaType`, `ApiResponse` y `Components`, serializados con la clave `openapi` igual a una versión `3.x`. `OpenApiBuilder::new(title, version)` DEBE encadenar `description`, `server`, `tag`, `schema` y `operation(method, path, operation)`; `Operation` DEBE ofrecer `tag`, `description`, `parameter`, `json_body`, `response`, `json_response`, `bearer` y `deprecated`, y publicar `components.securitySchemes.bearerAuth` en cuanto una operación use `bearer()`. `OpenApi::validate` DEBE rechazar una versión que no empiece por `3.`, `info.title` o `info.version` vacíos, una ruta sin `/` inicial, una ruta sin operaciones, un método fuera de GET/POST/PUT/PATCH/DELETE/HEAD/OPTIONS/TRACE, una operación sin respuestas y un `operationId` repetido, nombrando el método y la ruta. |
| RF-246 | Con la feature `openapi`, `AxumPlatform::openapi(openapi)` DEBE montar `OpenApiHttp` en su ruta (por defecto `/api-docs`) sobre **todos** los métodos, para que la cadena global corra antes de decidir (RP-028, RP-032); el método final lo juzga `OpenApiHttp`. Los alias (por defecto `/docs` y `/swagger`) y la ruta del JSON (`{path}/openapi.json`) se montan igual y participan de RP-008. Un `path`, alias o ruta de JSON inválido, duplicado o que colisione con una ruta HTTP, un canal de §10.4, un montaje `/mcp`, un `/graphql` u otro montaje OpenAPI DEBE impedir el arranque con un `PlatformError` que nombre la ruta. Sin la feature o sin `.openapi(...)` el router no cambia; `HttpApp::dispatch` no sirve la documentación y una petición ahí recibe el 404 del `fallback` (§4.5). |
| RF-247 | La documentación DEBE responder solo a `GET`: cualquier otro método recibe 405 en Problem Details con `Allow: GET`, incluso con `docs(false)`. Con `docs(false)` las rutas autorizadas responden 404; una ruta desconocida bajo el montaje responde 404. Todo cuerpo se limita con `limits.body_limit_bytes` y por encima se responde 413 sin ejecutar nada (RP-006, RP-032). Toda respuesta DEBE llevar `Cache-Control: no-store`; el HTML `text/html; charset=utf-8` y el JSON `application/json; charset=utf-8` llevan `X-Content-Type-Options: nosniff`. El documento no se registra en `stdout`; se registra el método, la ruta y el estado con `tracing` (RN-040). |
| RF-248 | Al montar, `AxumPlatform` DEBE validar el documento con `OpenApi::validate` y compararlo con `HttpApp.routes` con `OpenApi::check_routes`, normalizando `{id}`→`:id`, el método a mayúsculas y la barra final: una operación documentada sin ruta montada DEBE impedir el arranque siempre, y una ruta montada sin documentar solo cuando `strict_routes` es `true` (por defecto). El mensaje DEBE listar `MÉTODO /ruta`. Las rutas del propio montaje no se comparan consigo mismas, pero sí se comprueba que no choquen con una operación ni con otra ruta (RF-246). |
| RF-249 | `OpenApiHttpConfig::authorize(&Request)` DEBE ejecutarse después de los globales y antes de decidir ruta o método: `Ok` continúa y `Err` se responde con el mapeo del núcleo a Problem Details (§10.3). El guardián DEBE cubrir la UI, los alias y el JSON; con `public_docs(true)` toda la documentación se sirve sin ejecutar `authorize`. `authorize` recibe la petición preparada, con las extensiones que dejó la cadena global —incluido el `Arc<Container>` de RF-084—, para que la app decida con la identidad de `JwtMiddleware`. |
| RF-250 | `OpenApiHttpConfig` DEBE exponer `path` (`/api-docs`), `docs` (`true`), `public_docs` (`false`), `aliases` (`/docs` y `/swagger`) y `strict_routes` (`true`). `validate` DEBE aceptar solo rutas literales —con `/` inicial, distintas de `/` y sin `:`, `*`, `{`, `}`, `?` ni espacios—, rechazar duplicados y un JSON que choque con otra ruta, y un valor inválido DEBE fallar el arranque nombrando la ruta. Los límites de cuerpo y de apagado vienen de `Limits` y no se duplican (RF-017, RP-009). |
| RF-251 | La UI DEBE ser una app Vue 3 con TypeScript estricto, Tailwind y componentes shadcn-vue, compilada con Vite a un único HTML con JS y CSS inline, embebido con `include_str!` y commiteado; el build DEBE ser reproducible (`npm ci && npm run build`) y un paso de finalización DEBE rechazar recursos externos, `eval` y hojas de estilo enlazadas. Usa el tema «oxide forge» del sitio público —mismos neutros cálidos, óxido, ámbar, verde ácido, arco y magenta; tipografías del sistema con degradación— con tema oscuro por defecto y variante clara, y DEBE agrupar las operaciones por etiqueta, mostrar parámetros, cuerpo de ejemplo y respuestas con sus esquemas, copiar un `cURL`, y ejecutar la operación contra el mismo origen con cabeceras —incluido `Authorization`— y el cuerpo editables; el cuerpo se edita con CodeMirror —resaltado de JSON e indentación automática y con `Tab`/`Shift-Tab`, como el explorer de §10.9—. El documento se embebe como `<script type="application/json">` y la CSP de RF-247 no se relaja. |
| RF-252 | La fachada DEBE declarar `openapi = ["dep:rdd-openapi", "rdd-axum/openapi"]` y reexportar `rdd_openapi` como `rdd::openapi` con el documento, el builder, `OpenApiHttp`, `OpenApiHttpConfig` y `OpenApiHttpResponse`; `rdd-axum` DEBE declarar `openapi = ["dep:rdd-openapi"]`. Activar `openapi` sin `axum` es un error de compilación claro (RP-012) y `rdd-openapi` no aparece en el árbol de `rdd-core` ni de `rdd-hyper` (RA-022). |

### 10.11 Archivos estáticos (`rdd-static`)

Servir un directorio del disco es otra **entrada** de la app y sigue el mismo
reparto que MCP, GraphQL y OpenAPI: la resolución, la seguridad de rutas, el
MIME, la caché y el SPA viven en `rdd-static`, que solo usa `rdd_core::http` y el
sistema de archivos; el montaje —leer el cuerpo con límite, ejecutar `prepare` y
traducir la respuesta— lo hace `rdd-axum` con la feature `static-files` (§4.4,
RP-033). No hay *hot reload*: el archivo se lee en cada petición y el servidor
sirve lo que hay en el disco, sin vigilar el directorio, sin reiniciar y sin
empaquetar los archivos en el binario (§2.2, ADR-32).

```rust
// main.rs — montaje (§26.11)
use rdd::{StaticFiles, StaticFilesConfig};

let files = StaticFiles::new("client")?.config(
    StaticFilesConfig::new()
        .mount("/site")
        .spa(true)
        .public(true)
        .authorize(require_session),
)?;
app.run_on(AxumPlatform::new().static_files(files), &addr).await;
```

La raíz se canonicaliza al construir `StaticFiles`: un directorio inexistente o
que no sea una carpeta es un error de arranque, no un 404 por petición. La
configuración se valida antes de abrir el socket y un prefijo, índice o prefijo
inmutable mal formado impide arrancar nombrando el valor. El montaje registra el
prefijo sobre **todos** los métodos, para que CORS, JWT y RateLimit decidan antes
que el disco; las rutas literales del núcleo (`/health`, `/tasks`) conservan
prioridad sobre el subárbol. Un choque exacto con una ruta HTTP, un canal de
§10.4, `/mcp`, `/graphql`, la documentación `/api-docs` o su JSON, o un
solapamiento entre dos montajes estáticos, también impide arrancar.

**Resolución y seguridad.** La ruta pedida se decodifica (`%XX`) **antes** de
dividir en segmentos, así que `%2e%2e%2f` cuenta como `../`. Ningún segmento
puede ser vacío, `.` o `..`, ni contener `\`, `:`, `*`, `?`, `"`, `<`, `>`, `|`
o caracteres de control; los que empiezan por punto solo pasan con
`dotfiles(true)`. El candidato se canonicaliza y se exige que siga bajo la raíz
canonizada, de modo que un enlace simbólico que escape tampoco se sirve. Un
fallo de resolución no inventa un 403: `handle` devuelve `None` y la plataforma
responde el **404 canónico** del núcleo, sin repetir la cadena global (ya corrió
en `prepare`).

| Petición | Respuesta |
|---|---|
| `GET` de un archivo existente | 200 con `Content-Type`, `Content-Length`, `ETag`, `Cache-Control` y `X-Content-Type-Options: nosniff` |
| `GET`/`HEAD` de un directorio | 200 con el índice (`index.html` por defecto), también en la raíz del montaje |
| `HEAD` | Las mismas cabeceras que `GET`, sin cuerpo y con `Content-Length` real |
| `If-None-Match` coincide con el `ETag` (incluye `W/` y `*`) | 304 sin cuerpo con `ETag`, `Cache-Control` y `nosniff` |
| Método distinto de `GET`/`HEAD` | 405 Problem Details con `Allow: GET, HEAD` |
| Ruta ausente, traversal, archivo oculto o enlace que escapa | 404 Problem Details canónico |
| `spa(true)` y ruta sin extensión con `Accept: text/html` | 200 con el índice de la raíz |
| `authorize` rechaza (y `public(false)`) | 401/403 Problem Details, antes de tocar el disco |
| Cuerpo mayor a `limits.body_limit_bytes` | 413 Problem Details (RP-006) |

El `Content-Type` sale de la extensión con `mime_guess`; los tipos textuales
(`text/*`, `+json`, `+xml`, `application/json`, `application/javascript`,
`image/svg+xml`) llevan `charset=utf-8`. El índice y los archivos fuera de los
prefijos inmutables usan `Cache-Control: no-cache`; un archivo bajo un prefijo de
`immutable` (por defecto `/assets`) usa `public, max-age=31536000, immutable`.
El `ETag` es fuerte y se deriva de tamaño y fecha de modificación, así que un
cambio en disco se refleja en la petición siguiente sin reiniciar nada. El
fallback de SPA solo se aplica a rutas **sin extensión** y con `Accept:
text/html`: nunca convierte una petición de API o de asset en `index.html`.

| ID | Requisito |
|---|---|
| RF-255 | `StaticFiles::new(root)` DEBE canonicalizar la raíz al construir y fallar si no existe o no es una carpeta; `StaticFilesConfig::new()` DEBE partir de `mount` `/`, `index` `index.html`, `spa` `false`, `public` `false`, `dotfiles` `false` e `immutable` `/assets`, y ofrecer `mount`, `index`, `spa`, `public`, `dotfiles`, `immutable` y `authorize`. `validate` DEBE aceptar solo un prefijo literal (con `/` inicial, normalizado y sin `:`, `*`, `{`, `}`, `?`, `#`, `\` ni espacios), un índice que sea un nombre (no vacío, distinto de `.` y `..`, sin separadores ni comodines) y prefijos inmutables literales; un valor inválido DEBE impedir el arranque nombrando el valor. |
| RF-256 | El montaje DEBE servir solo `GET` y `HEAD`; cualquier otro método DEBE responder 405 en Problem Details con `Allow: GET, HEAD`. `GET` y `HEAD` de un archivo DEBEN responder 200 con `Content-Type`, `Content-Length`, `ETag`, `Cache-Control` y `X-Content-Type-Options: nosniff`; `HEAD` NO DEBE llevar cuerpo pero sí la longitud real. Un `If-None-Match` que coincida con el `ETag` (incluidas la forma débil `W/` y `*`) DEBE responder 304 sin cuerpo con el `ETag` y la caché. El cuerpo se limita con `limits.body_limit_bytes` y por encima se responde 413 sin tocar el disco (RP-006). |
| RF-257 | Con la feature `static-files`, `AxumPlatform::static_files(files)` DEBE montar el prefijo sobre **todos** los métodos para que la cadena global corra antes (RP-028, RP-033), cubriendo el prefijo exacto, su barra final y su subárbol; las rutas literales del núcleo DEBEN conservar prioridad. Un prefijo inválido, dos montajes iguales o solapados (uno cuelga del otro o alguno es `/`), o un choque exacto con una ruta HTTP, un canal de §10.4, `/mcp`, `/graphql`, la ruta o alias de `/api-docs` o su JSON DEBE impedir el arranque con un `PlatformError` que nombre el prefijo. Sin la feature o sin `.static_files(...)` el router no cambia; `HttpApp::dispatch` no sirve el directorio y una petición ahí recibe el 404 del `fallback` (§4.5). |
| RF-258 | La ruta DEBE decodificarse (`%XX`) antes de dividirse en segmentos; ningún segmento puede ser vacío, `.` o `..` ni contener `\`, `:`, `*`, `?`, `"`, `<`, `>`, `|` o caracteres de control, y los que empiezan por punto solo se sirven con `dotfiles(true)`. El candidato DEBE canonicalizarse y su ruta real DEBE seguir bajo la raíz canonicalizada; un enlace simbólico que escape NO DEBE servirse. Una ruta que no resuelve DEBE producir el 404 canónico del núcleo, nunca un 403 que revele si el archivo existe. |
| RF-259 | El `Content-Type` DEBE salir de la extensión con `mime_guess`, con `charset=utf-8` para los tipos textuales. Un directorio (incluida la raíz del montaje) DEBE servirse con el índice configurado, y con `spa(true)` una ruta sin extensión y con `Accept: text/html` DEBE devolver el índice de la raíz; una ruta con extensión o sin `Accept: text/html` NO DEBE recibir el fallback. La caché DEBE ser `no-cache` para el índice y para los archivos fuera de los prefijos inmutables, y `public, max-age=31536000, immutable` bajo un prefijo inmutable. El `ETag` DEBE ser fuerte y derivarse de tamaño y fecha de modificación, de modo que un cambio en disco se vea en la petición siguiente sin reiniciar el servidor. |
| RF-260 | `authorize(&Request)` DEBE ejecutarse después de los globales y antes de resolver la ruta; `Err` se responde con el mapeo del núcleo a Problem Details (§10.3) y con `public(true)` se omite. La fachada DEBE declarar `static-files = ["dep:rdd-static", "rdd-axum/static-files"]` y reexportar `StaticFiles`, `StaticFilesConfig`, `AuthorizeFn`, `DEFAULT_MOUNT` y `DEFAULT_INDEX` (también como `rdd::static_files`); `rdd-axum` DEBE declarar `static-files = ["dep:rdd-static"]` y `rdd-hyper` NO DEBE arrastrarlo (RA-023). Activar `static-files` sin `axum` es un error de compilación claro (RP-012). La suite S-01 a S-08 (§20) DEBE cubrirlo y NO DEBE existir vigilancia de archivos, recarga en caliente ni empaquetado de los archivos en el binario. |

### 10.12 Trabajos en segundo plano (`rdd-jobs`)

Una cola de trabajos no es una entrada HTTP, pero sigue el mismo reparto que las
demás capacidades: la semántica vive en un crate neutral y el motor solo
persiste. `rdd-jobs` define el puerto `Queue`, el contrato `Job`, el `Worker` y
una `InMemoryQueue` para pruebas y desarrollo; `rdd-sqlite` implementa
`SqliteQueue` con la feature `jobs` (§4.2, RA-024). La app compone el `Worker`
con sus handlers y lo ejecuta junto al servidor con el mismo `ShutdownSignal`
(RF-013); ni el router ni `HttpApp` saben que existe una cola. **SQLite primero**:
la fase 0.14 no trae Redis ni brokers, y un adaptador Redis entra después por el
mismo puerto sin tocar `Worker`, los handlers ni la app (ADR-33).

```rust
// rdd-jobs — puerto neutral (§10.12)
pub trait Job: serde::Serialize + serde::de::DeserializeOwned + Send + 'static {
    const KIND: &'static str;
}

pub struct JobId(pub Uuid);
pub struct NewJob { /* kind, payload, run_at, max_attempts, idempotency_key */ }
pub struct ReservedJob { /* id, kind, payload, attempt, max_attempts */ }
pub struct JobRecord { /* id, kind, payload, attempt, last_error, run_at */ }

pub trait Queue: Send + Sync + 'static {
    fn enqueue(&self, job: NewJob) -> BoxFuture<'_, rdd_core::Result<JobId>>;
    fn reserve(&self, lease: Duration) -> BoxFuture<'_, rdd_core::Result<Option<ReservedJob>>>;
    fn renew(&self, id: JobId, lease: Duration) -> BoxFuture<'_, rdd_core::Result<()>>;
    fn complete(&self, id: JobId) -> BoxFuture<'_, rdd_core::Result<()>>;
    fn fail(&self, id: JobId, error: String, retry_at: Option<SystemTime>)
        -> BoxFuture<'_, rdd_core::Result<()>>;
    fn dead_letters(&self, limit: usize) -> BoxFuture<'_, rdd_core::Result<Vec<JobRecord>>>;
    fn requeue(&self, id: JobId) -> BoxFuture<'_, rdd_core::Result<()>>;
}

pub trait JobHandler<J: Job>: Send + Sync + 'static {
    fn handle(&self, job: J, ctx: JobContext) -> BoxFuture<'static, rdd_core::Result<()>>;
}

impl JobContext {
    pub fn id(&self) -> JobId;
    pub fn attempt(&self) -> u32;
    pub fn resolve<T: Send + Sync + 'static>(&self) -> rdd_core::Result<Arc<T>>;
}
```

El handler es un adaptador de entrada más, como el controller, la tool MCP o el
resolver GraphQL: llama al caso de uso y resuelve sus dependencias del mismo
contenedor (`ctx.resolve::<T>()`). La identidad no viaja por extensiones HTTP
porque no hay petición: el payload del trabajo lleva el `owner_id` y el handler
lo pasa al caso de uso, de modo que el filtro por dueño de §26.5 sigue vigente.

```rust
// main.rs — la app compone el worker junto al servidor
let queue = SqliteQueue::connect(&database_url).await?;
let worker = Worker::new(queue)
    .register::<CompleteTask>(CompleteTaskHandler)
    .config(
        WorkerConfig::new()
            .concurrency(4)
            .lease(Duration::from_secs(30))
            .max_attempts(3)
            .backoff(Duration::from_millis(500))
            .shutdown_grace(Duration::from_secs(30)),
    );
tokio::spawn(worker.run(shutdown.clone()));
```

**Semántica.** La entrega es **at-least-once**: un *lease* vencido, un proceso
caído o un reinicio pueden volver a entregar un trabajo. No hay exactly-once y el
framework no lo simula; el handler debe ser idempotente y la `idempotency_key`
solo deduplica el **encolado**.

| Situación | Comportamiento |
|---|---|
| `enqueue` | Estado `pending` con `run_at`, `max_attempts` e `idempotency_key` opcional; devuelve el `JobId` |
| `enqueue` con una clave ya registrada | Devuelve el `JobId` existente sin crear otra fila ni reiniciar sus intentos |
| `reserve` | Atómico: elige un `pending` elegible, incrementa `attempt` y fija `lease_until = now + lease` |
| `renew` | Extiende el lease de un trabajo en curso |
| `complete` | Estado terminal; repetirlo es idempotente |
| `fail` con `attempt < max_attempts` | Vuelve a `pending` con `run_at = now + base × 2^(attempt-1)`, limitado por `max_backoff` |
| `fail` con `attempt ≥ max_attempts` | Pasa a `dead`; se lista con `dead_letters` y vuelve con `requeue(id)` |
| Lease vencido sin `complete` | El trabajo vuelve a ser elegible; puede ejecutarse otra vez |
| `KIND` sin handler registrado | Se trata como fallo y termina en `dead` con el error; el worker sigue |
| `Err` o `panic` del handler | Se trata como fallo; el worker y el servidor siguen vivos |
| `ShutdownSignal` | El worker deja de reservar, espera lo en curso hasta `shutdown_grace` y lo no terminado vuelve por vencimiento del lease |

No hay orden garantizado entre trabajos elegibles, ni prioridad, ni cron, ni
cancelación: solo trabajos de una ejecución con `run_at`, que es lo que necesitan
los reintentos. La `InMemoryQueue` usa `tokio::sync::Mutex` y `tokio::time`, de
modo que las pruebas pueden congelar el reloj con `tokio::time::pause` para
verificar leases y esperas sin dormir.

**SQLite.** `SqliteQueue::connect(url)` abre la conexión con WAL y
`busy_timeout`, comprueba que la tabla existe y falla al arrancar nombrando la
migración que falta si no; **no crea ni migra tablas**. El DDL se publica como
`SqliteQueue::SCHEMA` para que el proyecto lo versione con `rdd migrate` (el
servidor no migra al arrancar, §13). La reserva es una sola sentencia
`UPDATE … RETURNING`, así que dos procesos sobre la misma base no entregan el
mismo trabajo por una carrera; el índice único de `idempotency_key` lo aplica el
motor. Los tiempos se guardan como milisegundos desde `UNIX_EPOCH`.

```sql
-- migrations/0003_jobs.sql — DDL publicado por SqliteQueue::SCHEMA
CREATE TABLE rdd_jobs (
    id              TEXT PRIMARY KEY,
    kind            TEXT NOT NULL,
    payload         TEXT NOT NULL,
    state           TEXT NOT NULL DEFAULT 'pending',
    attempt         INTEGER NOT NULL DEFAULT 0,
    max_attempts    INTEGER NOT NULL,
    run_at          INTEGER NOT NULL,
    lease_until     INTEGER,
    idempotency_key TEXT UNIQUE,
    last_error      TEXT
);
CREATE INDEX rdd_jobs_ready ON rdd_jobs (state, run_at, lease_until);
```

```sql
-- reserva atómica (RF-266)
UPDATE rdd_jobs
SET attempt = attempt + 1, lease_until = ?2
WHERE id = (
    SELECT id FROM rdd_jobs
    WHERE state = 'pending' AND run_at <= ?1
      AND (lease_until IS NULL OR lease_until <= ?1)
    ORDER BY run_at, id
    LIMIT 1
)
RETURNING id, kind, payload, attempt, max_attempts;
```

| ID | Requisito |
|---|---|
| RF-261 | El crate `rdd-jobs` DEBE exponer `Job`, `JobId`, `Queue`, `Worker`, `WorkerConfig`, `JobContext`, `JobState` e `InMemoryQueue`, y NO DEBE depender de plataformas, Tower, drivers de BD ni `rdd-sqlite` (RA-024). `Job` DEBE asociar `KIND` a un payload `serde`; `JobContext` DEBE dar `id`, `attempt` y `resolve::<T>()` desde el contenedor de la app, como `ToolContext` y `GraphqlContext`. |
| RF-262 | `Queue::enqueue(NewJob)` DEBE persistir el trabajo en estado `pending` con `run_at`, `max_attempts` (por defecto 3) e `idempotency_key` opcional, y devolver `JobId`. Con una clave ya registrada DEBE devolver el `JobId` existente sin crear otra fila ni reiniciar sus intentos. `InMemoryQueue` y `SqliteQueue` DEBEN compartir esa semántica y NO DEBEN prometer orden entre trabajos elegibles. |
| RF-263 | `reserve` DEBE ser atómico: elige un trabajo `pending` con `run_at <= now` cuyo `lease_until` sea nulo o haya vencido, incrementa `attempt` y fija `lease_until = now + lease`, devolviendo `ReservedJob` o `None`. `renew` DEBE extender el lease de un trabajo en curso y `complete` DEBE dejarlo en estado terminal de forma idempotente. Un lease vencido sin `complete` DEBE volver a ser elegible: la entrega es **at-least-once** y el framework NO DEBE prometer exactly-once. |
| RF-264 | Un `Err` del handler, un `panic` o un `KIND` sin handler registrado DEBEN contar como fallo. Si `attempt < max_attempts`, el trabajo DEBE volver a `pending` con `run_at = now + base × 2^(attempt-1)` limitado por `max_backoff`; si no, DEBE pasar a `dead`. `dead_letters(limit)` DEBE listar los muertos con su último error y `requeue(id)` DEBE devolver uno a `pending` reiniciando `attempt`. NO DEBE haber cron, recurrencia, prioridad ni cancelación en esta fase. |
| RF-265 | `Worker` DEBE registrar handlers por `KIND` con `register::<J>(handler)`, ejecutar hasta `concurrency` trabajos a la vez, renovar el lease de los trabajos en curso y llamar `complete` o `fail` según el resultado. Un `panic` NO DEBE tumbar el worker ni el servidor. Ante `ShutdownSignal` DEBE dejar de reservar, esperar los trabajos en curso hasta `shutdown_grace` y dejar que los no terminados vuelvan por vencimiento del lease; pasado el plazo DEBE abortar y salir. `run(shutdown)` DEBE devolver `Ok` al cerrar ordenadamente. |
| RF-266 | Con la feature `jobs`, `rdd-sqlite` DEBE exponer `SqliteQueue` con `connect(url)`, `SCHEMA`, `dead_letters` y `requeue`. `connect` DEBE abrir la conexión con WAL y `busy_timeout`, comprobar que la tabla existe y fallar al arrancar nombrando la migración que falta si no; NO DEBE crear ni migrar tablas. La reserva DEBE ser una sola sentencia `UPDATE … RETURNING` (o una transacción equivalente) para que dos procesos sobre la misma base no entreguen el mismo trabajo por una carrera, y el índice único de `idempotency_key` DEBE aplicarlo el motor. La durabilidad DEBE sobrevivir al cierre abrupto del proceso. |
| RF-267 | La fachada DEBE declarar `jobs = ["dep:rdd-jobs"]` y `jobs-sqlite = ["jobs", "sqlite", "rdd-sqlite/jobs"]`, y reexportar `rdd_jobs` como `rdd::jobs` con `Job`, `JobId`, `Queue`, `Worker`, `WorkerConfig`, `JobContext`, `JobState` e `InMemoryQueue`; con `jobs-sqlite` DEBE añadir `SqliteQueue`. La cola NO DEBE montarse en el router ni registrarse en `run_main`: la app compone el worker y lo ejecuta con el mismo `ShutdownSignal` del servidor (RF-013, RA-024). |
| RF-268 | `example/todo-app --worker` DEBE ejecutar un worker sobre la misma base SQLite del demo: `PUT /tasks/:id/complete` DEBE validar la tarea, encolar `tasks.complete` con `owner_id` en el payload, usar `complete:<task_id>` como `idempotency_key` y responder 202 con el `JobId`; el handler DEBE aplicar el caso de uso, respetar el dueño y ser idempotente. Sin `--worker` la ruta sigue siendo síncrona. La suite J-01 a J-08 (§20) DEBE cubrirlo y NO DEBE existir adaptador Redis, broker, cron ni exactly-once en esta fase. |

---

### 10.13 Subida de archivos (`rdd-upload`)

Guardar archivos no es una entrada HTTP ni una tabla: es una **dependencia de
salida** que la app usa desde sus services. `rdd-upload` define el puerto, la
política de claves y un `MemoryStorage`, y trae cuatro adaptadores REST sobre un
mismo cliente HTTP con TLS. La app decide qué controlador recibe el archivo y qué
clave le asigna; el framework no monta ninguna ruta ni conoce credenciales
(ADR-34).

```rust
// rdd-upload — puerto neutral (§10.13)
pub struct ObjectKey(String);
pub struct ObjectMeta { /* key, size, content_type, etag, last_modified */ }
pub struct PutOptions { /* content_type, cache_control, metadata */ }
pub struct StoredObject { /* meta, body: Bytes */ }
pub struct Secret(String);       // Debug y Display redactados
pub struct Credentials { /* access_key, secret: Secret, session_token: Option<Secret> */ }
pub type BoxFuture<'a, T> =
    std::pin::Pin<Box<dyn std::future::Future<Output = T> + Send + 'a>>;

pub trait ObjectStorage: Send + Sync + 'static {
    fn put(&self, key: &ObjectKey, body: Bytes, opts: PutOptions)
        -> BoxFuture<'_, rdd_core::Result<ObjectMeta>>;
    fn get(&self, key: &ObjectKey)
        -> BoxFuture<'_, rdd_core::Result<Option<StoredObject>>>;
    fn head(&self, key: &ObjectKey)
        -> BoxFuture<'_, rdd_core::Result<Option<ObjectMeta>>>;
    fn delete(&self, key: &ObjectKey) -> BoxFuture<'_, rdd_core::Result<()>>;
}
```

`get` y `head` devuelven `None` cuando la clave no existe y `delete` es
idempotente —un 404 del proveedor no es error—, así que los cuatro adaptadores y
`MemoryStorage` comparten la misma semántica. Los cuerpos viajan en memoria
(ADR-12): el adaptador rechaza un objeto mayor que `max_object_bytes` (64 MiB por
defecto) antes de enviarlo, y en HTTP el límite de cuerpo de la app corre primero
(RF-017). No hay multiparte, reanudación, listado, URLs prefirmadas ni streaming
saliente en esta fase (§2.2).

**Claves.** `ObjectKey::parse` acepta de 1 a 1024 bytes UTF-8 sin `/` inicial, sin
segmentos vacíos, `.` o `..`, sin `\` y sin caracteres de control; cada segmento
se codifica con `percent-encoding` y `/` se conserva como separador. Un adaptador
solo recibe un `ObjectKey` ya validado, así que la ruta firmada nunca interpola
texto del cliente sin codificar.

**Configuración por constructor o por entorno.** Cada adaptador tiene su
`*Config` y su `from_env()`. Un valor fijado en el constructor gana sobre su
variable; una variable ausente con defecto no secreto usa el defecto; un secreto
ausente es error de arranque que **nombra la variable**. Los secretos, las firmas
y la cabecera `Authorization` nunca se registran ni aparecen en `Debug`.

```rust
// rdd-upload — uso típico (§10.13)
use rdd::upload::{Credentials, ObjectStorage, S3Config, S3Storage};

let storage: std::sync::Arc<dyn ObjectStorage> = std::sync::Arc::new(
    S3Storage::new(
        S3Config::new("mi-bucket", Credentials::new(access_key, secret_key))
            .region("eu-west-1")
            .endpoint("http://127.0.0.1:9000") // MinIO; ausente = AWS
            .force_path_style(true),
    )?,
);
// O todo desde el entorno:
let storage = S3Storage::from_env()?;
```

| Proveedor | Tipo | Variables |
|---|---|---|
| AWS S3 | `S3Storage` / `S3Config` | `AWS_ACCESS_KEY_ID`, `AWS_SECRET_ACCESS_KEY`, `AWS_SESSION_TOKEN` (opcional), `AWS_REGION` (`us-east-1`), `AWS_S3_BUCKET`, `AWS_ENDPOINT_URL` (AWS), `AWS_S3_FORCE_PATH_STYLE` (`true` con endpoint, `false` sin él), `AWS_MAX_OBJECT_BYTES` (`67108864`) |
| Azure Blob | `AzureBlobStorage` / `AzureBlobConfig` | `AZURE_STORAGE_ACCOUNT`, `AZURE_STORAGE_ACCESS_KEY`, `AZURE_STORAGE_CONTAINER`, `AZURE_STORAGE_ENDPOINT` (`https://{account}.blob.core.windows.net`), `AZURE_STORAGE_MAX_OBJECT_BYTES` (`67108864`) |
| Google Cloud Storage | `GcsStorage` / `GcsConfig` | `GCS_HMAC_ACCESS_ID`, `GCS_HMAC_SECRET`, `GCS_BUCKET`, `GCS_ENDPOINT` (`https://storage.googleapis.com`), `GCS_MAX_OBJECT_BYTES` (`67108864`) |
| Cloudflare R2 | `R2Storage` / `R2Config` | `R2_ACCESS_KEY_ID`, `R2_SECRET_ACCESS_KEY`, `R2_SESSION_TOKEN` (opcional), `R2_BUCKET`, `R2_ACCOUNT_ID` (compone `https://{cuenta}.r2.cloudflarestorage.com`), `R2_ENDPOINT_URL` (gana sobre la cuenta), `R2_REGION` (`us-east-1`), `R2_FORCE_PATH_STYLE` (`true`), `R2_MAX_OBJECT_BYTES` (`67108864`) |

**Protocolo.** S3 usa SigV4 con la región configurada, `x-amz-content-sha256`
con el SHA-256 del cuerpo y `x-amz-security-token` cuando hay token; por defecto
usa estilo virtual-host y, con `endpoint` o `force_path_style(true)`, usa
`/{bucket}/{key}`. Azure firma con `SharedKey`: la firma canónica cubre verbo,
`Content-Length`, `Content-Type`, `x-ms-date`, `x-ms-version` y la parte
canonicalizada del recurso, y `put` envía `x-ms-blob-type: BlockBlob`. GCS usa la
API XML con una clave HMAC de interoperabilidad y V4: algoritmo
`GOOG4-HMAC-SHA256`, ámbito `{fecha}/auto/storage/goog4_request`, cabeceras
`x-goog-date` y `x-goog-content-sha256`, y estilo path `/{bucket}/{key}` para que
el mismo código sirva contra `storage.googleapis.com` y un emulador. R2 reutiliza
SigV4 de S3 (servicio `s3`, región de firma `us-east-1` por defecto) porque su API
es compatible, pero el host es propio de cada cuenta,
`https://{cuenta}.r2.cloudflarestorage.com`, compuesto desde `R2_ACCOUNT_ID` o
`R2_ENDPOINT_URL`, y usa path `/{bucket}/{key}`. Ninguno de los cuatro reintenta,
cambia de región ni de proveedor; un fallo se devuelve como
`Error::internal` con el estado y el código del proveedor, sin secretos
(RF-275).

| Operación | S3 | Azure Blob | GCS | R2 |
|---|---|---|---|---|
| `put` | `PUT /{key}` firmado | `PUT /{container}/{key}` + `BlockBlob` | `PUT /{bucket}/{key}` firmado V4 | `PUT /{bucket}/{key}` firmado SigV4 |
| `get` | `GET`; 404 → `None` | `GET`; 404 → `None` | `GET`; 404 → `None` | `GET`; 404 → `None` |
| `head` | `HEAD`; 404 → `None` | `HEAD`; 404 → `None` | `HEAD`; 404 → `None` | `HEAD`; 404 → `None` |
| `delete` | `DELETE`; 404/204 → `Ok` | `DELETE`; 404 → `Ok` | `DELETE`; 404 → `Ok` | `DELETE`; 404/204 → `Ok` |

| ID | Requisito |
|---|---|
| RF-269 | El crate `rdd-upload` DEBE exponer `ObjectStorage`, `ObjectKey`, `ObjectMeta`, `PutOptions`, `StoredObject`, `Secret`, `Credentials`, `BoxFuture`, `MemoryStorage` y `UploadConfigError`, y NO DEBE depender de plataformas, Tower, drivers de BD ni SDK de nube (RA-025). `ObjectStorage` DEBE ser object-safe con las cuatro operaciones de §10.13 y devolver `BoxFuture`; `Secret` NO DEBE revelar su valor en `Debug` ni en `Display`. |
| RF-270 | `ObjectKey::parse` DEBE aceptar solo claves de 1 a 1024 bytes UTF-8 sin `/` inicial, sin segmentos vacíos, `.` o `..`, sin `\` y sin caracteres de control, y DEBE codificar cada segmento con `percent-encoding` conservando `/`. Un adaptador NO DEBE aceptar una clave construida fuera de esa validación, y la ruta firmada NO DEBE interpolar texto sin codificar. |
| RF-271 | `MemoryStorage` DEBE implementar la misma semántica que los adaptadores: `put` guarda y sobrescribe devolviendo `ObjectMeta`, `get` devuelve una copia del cuerpo y las opciones, `head` devuelve solo la metadata, `delete` es idempotente y el acceso concurrente DEBE ser seguro. `with_max_bytes(n)` DEBE rechazar un cuerpo mayor antes de guardarlo y el `etag` es opaco: el framework NO DEBE prometer un formato común entre proveedores. |
| RF-272 | `S3Storage` DEBE firmar con SigV4 (`AWS4-HMAC-SHA256`) incluyendo el SHA-256 del cuerpo, `x-amz-date`, la región, el `host` y `x-amz-security-token` cuando haya token; DEBE usar `/{bucket}/{key}` con `endpoint` o `force_path_style(true)` y estilo virtual-host en caso contrario; 404 en `get`/`head` DEBE ser `None` y 404 en `delete` DEBE ser `Ok`. NO DEBE implementar multiparte ni reintentos. |
| RF-273 | `AzureBlobStorage` DEBE firmar con `SharedKey` sobre la cadena canónica de §10.13, enviar `x-ms-date` y `x-ms-version` y usar `x-ms-blob-type: BlockBlob` en `put`; DEBE resolver el endpoint por defecto `https://{account}.blob.core.windows.net` o el configurado (Azurite admite `http://127.0.0.1:10000/{account}`). 404 en `get`/`head` DEBE ser `None` y en `delete` DEBE ser `Ok`. |
| RF-274 | `GcsStorage` DEBE usar la API XML de GCS con clave HMAC de interoperabilidad y V4 (`GOOG4-HMAC-SHA256`, ámbito `{fecha}/auto/storage/goog4_request`, `x-goog-date` y `x-goog-content-sha256`) y estilo path `/{bucket}/{key}`; DEBE aceptar un endpoint alternativo y 404 en `get`/`head` DEBE ser `None` y en `delete` DEBE ser `Ok`. NO DEBE implementar OAuth2, cuenta de servicio JSON ni ADC. |
| RF-275 | Cada `*Config` DEBE poder construirse por constructor o por `from_env()`, con precedencia **constructor > entorno > defecto no secreto**; un secreto ausente DEBE fallar el arranque nombrando la variable y un endpoint DEBE validarse (solo `https`, salvo `http` explícito para un emulador). Los adaptadores NO DEBEN registrar credenciales, firmas ni `Authorization`, y NO DEBEN reintentar ni ocultar el estado o el código del proveedor en el error. |
| RF-276 | La fachada DEBE declarar `upload = ["dep:rdd-upload"]`, `upload-aws = ["upload", "rdd-upload/aws"]`, `upload-azure = ["upload", "rdd-upload/azure"]`, `upload-gcs = ["upload", "rdd-upload/gcp"]` y `upload-r2 = ["upload", "rdd-upload/r2"]`, y reexportar el puerto, `ObjectKey`, `ObjectMeta`, `PutOptions`, `StoredObject`, `Secret`, `Credentials`, `BoxFuture`, `MemoryStorage` y `UploadConfigError` como `rdd::upload`; cada feature de nube añade su `*Storage` y su `*Config`. `rdd-upload` NO DEBE montarse en el router ni registrarse en `run_main` (RA-025). |
| RF-277 | `example/todo-app --upload` DEBE montar `POST /files`, `GET /files/:id` y `DELETE /files/:id` sobre el puerto, usando `UPLOAD_DRIVER` (`memory` por defecto, o `aws`/`azure`/`gcs`/`r2`) y `UPLOAD_MAX_BYTES` (8 MiB por defecto); `POST` recibe el cuerpo con el extractor `Bytes` y un nombre por cabecera, `GET` devuelve la **metadata** en JSON (no los bytes: la respuesta binaria queda fuera de esta fase) y `DELETE` responde 204. La clave DEBE ser `files/{owner_id}/{id}` construida desde la sesión, de modo que un usuario no lea ni borre archivos ajenos (404) y una clave del cliente no llegue nunca al adaptador. La suite U-01 a U-08 (§20) DEBE cubrirlo. |

### 10.14 Captura de errores (`rdd-catch`)

Capturar errores es una **dependencia transversal**: la app llama a
`rdd::catch(&err)` donde ya conoce el `Error`, el framework añade un gancho de
pánicos y el dashboard lee del mismo store. `rdd-catch` replica la funcionalidad
esencial de Sentry —DSN, `scope`, `tags`, `environment`, `release`, breadcrumbs y
stack trace— con un modelo y una ingesta propios, sin el SDK ni el servidor de
Sentry (ADR-35). El crate es neutral: define el modelo, el puerto `CatchStore`,
los stores de memoria y Redis, la captura y la respuesta HTTP del dashboard; el
montaje en `/rdd-catch` lo hace `rdd-axum` con la feature `catch` (RA-026,
RP-034).

```rust
// rdd-catch — API neutral (§10.14)
pub struct Dsn { /* scheme, host, port, project_id, public_key */ }
pub struct CatchConfig { /* dsn, environment, release, server_name, tags, sample_rate, max_breadcrumbs, capture_panics */ }
pub struct Scope { /* user, tags, extra, request, breadcrumbs */ }
pub struct Event { /* id, timestamp, level, message, exception, tags, extra, breadcrumbs, user, request, environment, release, server_name, handled, fingerprint */ }
pub struct Exception { /* kind, value, frames */ }
pub struct StackFrame { /* symbol, file, line, column, in_app */ }
pub struct Breadcrumb { /* timestamp, category, message, level, data */ }
pub struct RequestInfo { /* method, path, headers (redactadas), request_id */ }
pub struct EventFilter { /* from, to, level, environment, release, tag, search, limit, offset */ }
pub enum Level { Fatal, Error, Warning, Info, Debug }
pub struct EventId(Uuid);
pub type BoxFuture<'a, T> =
    std::pin::Pin<Box<dyn std::future::Future<Output = T> + Send + 'a>>;

pub trait CatchStore: Send + Sync + 'static {
    fn append(&self, event: Event) -> BoxFuture<'_, rdd_core::Result<()>>;
    fn query(&self, filter: EventFilter) -> BoxFuture<'_, rdd_core::Result<Vec<Event>>>;
    fn get(&self, id: EventId) -> BoxFuture<'_, rdd_core::Result<Option<Event>>>;
    fn prune(&self, before_ms: i64) -> BoxFuture<'_, rdd_core::Result<u64>>;
    fn settings(&self) -> BoxFuture<'_, rdd_core::Result<CatchSettings>>;
    fn set_settings(&self, settings: CatchSettings) -> BoxFuture<'_, rdd_core::Result<()>>;
}

pub trait CatchTransport: Send + Sync + 'static {
    fn send(&self, event: Event) -> BoxFuture<'_, rdd_core::Result<()>>;
}

impl Catch {
    pub fn with_store(config: CatchConfig, store: Arc<dyn CatchStore>) -> Arc<Self>;
    pub fn with_dsn(config: CatchConfig) -> rdd_core::Result<Arc<Self>>; // feature http
    pub fn scope<R>(&self, f: impl FnOnce(&mut Scope) -> R) -> R;
    pub fn in_scope<F: Future>(&self, f: F) -> impl Future<Output = F::Output>;
    pub fn capture<E: std::error::Error + 'static>(&self, error: &E) -> EventId;
    pub fn capture_err(&self, error: &anyhow::Error) -> EventId;
    pub fn capture_message(&self, level: Level, message: &str) -> EventId;
    pub fn capture_event(&self, event: Event) -> EventId;
    pub fn install_panic_hook(self: &Arc<Self>);
}
pub fn init(config: CatchConfig, store: Arc<dyn CatchStore>) -> rdd_core::Result<()>;
pub fn catch<E: std::error::Error + 'static>(error: &E) -> EventId; // hub global
pub fn catch_err(error: &anyhow::Error) -> EventId;
pub fn capture_message(level: Level, message: &str) -> EventId;
pub fn scope<R>(f: impl FnOnce(&mut Scope) -> R) -> R;
pub fn install_panic_hook();

impl CatchConfig {
    pub fn from_env() -> Result<Self, CatchConfigError>;
    pub fn dsn(self, dsn: Dsn) -> Self;
    pub fn environment(self, environment: impl Into<String>) -> Self;
    pub fn release(self, release: impl Into<String>) -> Self;
    pub fn tag(self, key: impl Into<String>, value: impl Into<String>) -> Self;
    pub fn sample_rate(self, rate: f64) -> Self;
}

impl Scope {
    pub fn set_user(&mut self, id: impl Into<String>, email: Option<String>);
    pub fn set_tag(&mut self, key: impl Into<String>, value: impl Into<String>);
    pub fn set_extra(&mut self, key: impl Into<String>, value: serde_json::Value);
    pub fn set_request(&mut self, request: RequestInfo);
    pub fn add_breadcrumb(&mut self, breadcrumb: Breadcrumb);
}

impl Breadcrumb {
    pub fn new(category: impl Into<String>, message: impl Into<String>) -> Self;
    pub fn level(self, level: Level) -> Self;
    pub fn data(self, key: impl Into<String>, value: impl Into<String>) -> Self;
}

impl SqlCatchStore {
    pub fn new(adapter: Arc<dyn rdd_core::db::DbAdapter>) -> Self;
    pub fn max_events(self, max: usize) -> Self;
    pub const SCHEMA: &'static str;
}

impl CatchHttpConfig {
    pub fn new() -> Self;
    pub fn path(self, path: impl Into<String>) -> Self;
    pub fn ui(self, ui: bool) -> Self;
    pub fn public(self, public: bool) -> Self;
    pub fn retention_hours(self, hours: u32) -> Self;
    /// Clave pública y proyecto de la ingesta cuando no hay DSN en el hub.
    pub fn ingest_key(self, public_key: impl Into<String>, project_id: impl Into<String>) -> Self;
    /// Se ejecuta después de los globales; `Err` se responde como Problem Details.
    pub fn authorize<F>(self, f: F) -> Self
    where
        F: Fn(&rdd_core::http::Request) -> rdd_core::Result<()> + Send + Sync + 'static;
}
```

`rdd::catch(&err)` y `rdd::catch::catch(&err)` son la misma función: la fachada
reexporta la función en la raíz, así que módulo y función conviven en espacios
de nombres distintos. `capture` es genérica sobre el tipo concreto del error
porque la huella depende de su nombre: recibir un `&dyn Error` borraría el tipo y
todos los fallos acabarían en la misma incidencia. Un `anyhow::Error` no
implementa `std::error::Error`, así que se captura con `catch_err`, que usa
`"Error"` como tipo. Rust no tiene excepciones: la captura es explícita y el
operador `?` no captura nada por su cuenta; el gancho de pánicos cubre lo que se
escapa (§2.2).

**No bloquea ni tumba la petición.** `catch` construye el evento
(`Backtrace::force_capture`, scope, tags, `environment`, `release`), lo entrega
al transporte en una tarea de Tokio y devuelve el `EventId` sin esperar la red
ni el store. Un fallo del transporte o del webhook se registra con `tracing` y
nunca se propaga. Sin `init`, las funciones globales son un no-op que devuelve
`EventId::nil()` y no entra en pánico.

**DSN.** `Dsn::parse` acepta `https://<public_key>@<host>[:puerto]/<ruta>/<project_id>`
con ruta opcional; `http://` solo se acepta para un host local. La clave pública
identifica la ingesta y se compara con el proyecto en tiempo constante. `Debug` y
`Display` del DSN y de `Secret` redactan la clave. Con DSN, el transporte HTTP
envía `POST {base}/api/{project_id}/store` con
`x-rdd-catch-auth: RddCatch key=<public_key>`; sin DSN, el mismo proceso escribe
en el store local.

**Scope y precedencia.** Los tags se combinan `evento > scope > configuración`;
el usuario, el `extra`, la petición y las breadcrumbs salen del scope. Las
breadcrumbs se guardan en un anillo acotado (`max_breadcrumbs`, 32 por defecto).
`in_scope` usa `tokio::task_local!`, de modo que dos peticiones concurrentes no
comparten scope; `scope` restaura el valor anterior al salir del cierre.

**Stack y agrupación.** El stack se captura con `std::backtrace::Backtrace`; una
trama es `in_app` salvo que su archivo venga de `/.cargo/registry/`, `rustc/` o
`library/`. La huella es el SHA-256 de `tipo|símbolo|culprit` recortado a 16
hexadecimales, donde `culprit` es `archivo:línea` de la primera trama `in_app` o
el mensaje si no hay tramas: dos ejecuciones del mismo error caen en la misma
incidencia y dos errores distintos no.

**Stores.** `SqlCatchStore::new(adapter)` es el store por defecto y trabaja sobre
el puerto `DbAdapter` de §12, así que el mismo crate sirve con SQLite, PostgreSQL,
MySQL, SQL Server o un backend documental/KV sin acoplarse a un driver. Usa dos
tablas, `rdd_catch_events` y `rdd_catch_settings`, declara su DDL portable en
`SqlCatchStore::SCHEMA` y guarda cada evento como JSON en `payload` más las
columnas de diagnóstico (`occurred_at`, `level`, `environment`, `release`,
`fingerprint`), que dejan la puerta abierta a una consulta nativa futura; `query`
y `prune` leen la tabla y filtran/ordenan en memoria, y
una fila ilegible se omite con `tracing` en vez de tumbar el dashboard. El tope
de 10 000 eventos se controla al escribir y al podar; el DDL se aplica como
migración del proyecto (`rdd migrate`), nunca al arrancar el servidor (RF-117).
El DDL es el de `SqlCatchStore::SCHEMA`:

```sql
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
```

Las columnas que el store escribe como texto se declaran `TEXT` y no
`VARCHAR(n)`: el codec de SQLite reconoce el tipo declarado por su nombre
completo y `VARCHAR(64)` no está entre los admitidos, así que con precisión la
tabla sería ilegible (RF-292).

`MemoryCatchStore::new(max_events)` guarda como máximo 10 000 eventos por
defecto, ordena por fecha descendente y aplica los filtros de `EventFilter`; es el
store de los tests del crate y la referencia de semántica, sin persistencia.
`RedisCatchStore` (feature `redis`)
habla RESP2 sobre `tokio::net::TcpStream` y
acepta `redis://[:contraseña@]host:puerto[/db]` con `AUTH` y `SELECT` opcionales.
Los eventos viven en el ZSET `rddcatch:events` (miembro = evento JSON, score =
milisegundos) y los ajustes en el HASH `rddcatch:settings`; usa `ZADD`,
`ZRANGEBYSCORE` con `REV`/`LIMIT`, `ZCARD`, `ZREMRANGEBYSCORE`, `HGET`/`HSET` y
`PING`. Comparte una conexión tras un `Mutex` y reintenta una vez por operación
si la conexión cae. No hay clúster, Sentinel ni `rediss://` (§2.2).

**Webhooks.** Los ajustes del store contienen `CatchSettings { webhooks,
retention_hours }` y cada `Webhook` guarda `url`, `secret`, `enabled`,
`min_level` y `environments`. Tras guardar un evento, cada webhook habilitado
recibe un `POST` JSON con `x-rdd-catch-event` y
`x-rdd-catch-signature: sha256=<HMAC-SHA256 del cuerpo>`; el tiempo límite es de
5 s, sin reintentos ni cola durable, y un fallo solo se registra. La prueba del
dashboard envía un evento sintético. `GET` de ajustes nunca devuelve el secreto:
informa `has_secret` y un `PUT` con secreto vacío conserva el anterior.

**Dashboard.** `CatchHttp::new(store, config)` recibe `CatchHttpConfig { path,
ui, public, authorize, retention_hours }`; `authorize` protege el HTML y la API
—por defecto cerrado— y la ingesta se autentica con el DSN. `AxumPlatform::catch`
(feature `catch`) registra el subárbol con el mismo montaje fuera de tabla que
`/mcp`, `/graphql` y `/api-docs` (RP-034). La UI es una app Vue
3 + TypeScript + Tailwind + shadcn-vue + Lucide con el tema «oxide forge»,
compilada con Vite a un único HTML embebido, sin CDN ni `eval` (ADR-35).

| Método y ruta | Respuesta |
|---|---|
| `GET {path}` | HTML del dashboard; un Bearer pegado en el panel de conexión viaja en las llamadas de la API |
| `GET {path}/api/overview?range=&environment=&release=` | Métricas agregadas: totales, incidencias únicas, usuarios afectados, proporción de errores/fatales, serie temporal por intervalo, niveles, top de incidencias, tags, entornos, releases y culprits |
| `GET {path}/api/issues?range=&level=&environment=&release=&tag=&q=&limit=&offset=` | Incidencias agrupadas por huella con conteo, usuarios, primer/último evento y nivel |
| `GET {path}/api/issues/:fingerprint` | Detalle: eventos del grupo, stack, breadcrumbs, tags, `extra`, petición y usuario |
| `GET {path}/api/events/:id` | Evento completo |
| `GET {path}/api/settings` · `PUT {path}/api/settings` | Webhooks y retención, con el secreto enmascarado |
| `POST {path}/api/settings/webhooks/test` | Envía un evento de prueba a un webhook |
| `POST {path}/api/:project_id/store` | Ingesta con `x-rdd-catch-auth`; responde `{"id": "..."}` |

Cualquier otra ruta del subárbol responde 404 y un método no permitido 405 con
`Allow`, ambos en Problem Details; el cuerpo se lee con el límite de la app
(RF-017, RP-006). La UI tiene vistas de Resumen, Incidencias, Detalle, Webhooks y
Ajustes, gráficos SVG en línea (área de eventos, barras por nivel y top de
incidencias) y filtros por rango, entorno, release, nivel y texto.

| ID | Requisito |
|---|---|
| RF-279 | El crate `rdd-catch` DEBE exponer `Catch`, `CatchConfig`, `Dsn`, `Scope`, `Event`, `Exception`, `StackFrame`, `Breadcrumb`, `RequestInfo`, `EventFilter`, `Level`, `EventId`, `CatchStore`, `CatchTransport`, `SqlCatchStore`, `MemoryCatchStore`, `CatchSettings`, `Webhook`, `CatchHttp`, `CatchHttpConfig` y `CatchConfigError`, y NO DEBE depender de plataformas, Tower, drivers de BD, del crate `redis` ni del SDK `sentry` (RA-026). `Secret` y el DSN NO DEBEN revelar la clave en `Debug` ni en `Display`. |
| RF-280 | `Dsn::parse` DEBE aceptar `https://<public_key>@<host>[:puerto]/<ruta>/<project_id>` y `http://` solo para un host local; un DSN mal formado DEBE fallar el arranque con un error que no repita la clave. `CatchConfig` DEBE poder construirse por constructor o desde el entorno (`RDD_CATCH_DSN`, `RDD_CATCH_ENVIRONMENT`, `RDD_CATCH_RELEASE`, `RDD_CATCH_TAGS`, `RDD_CATCH_SAMPLE_RATE`), con precedencia **constructor > entorno > defecto no secreto**; sin DSN la captura escribe en el store local y con DSN envía a `POST {base}/api/{project_id}/store`. |
| RF-281 | El `Scope` DEBE acumular usuario, tags, `extra`, `RequestInfo` y breadcrumbs, y `in_scope` DEBE aislarlo por tarea de Tokio sin filtrar valores entre peticiones concurrentes. Los tags del evento ganan sobre los del scope y estos sobre los de la configuración; el anillo de breadcrumbs respeta `max_breadcrumbs`; `environment` y `release` viajan en todos los eventos. |
| RF-282 | `Catch::capture`, `capture_message` y `capture_event` DEBEN construir el evento y entregarlo al transporte **sin bloquear** al llamador ni propagar un error del transporte. Las funciones globales (`rdd::catch`, `catch_err`, `capture_message`, `scope`, `install_panic_hook`) DEBEN usar el hub inicializado con `init`; sin inicializar, DEBEN ser un no-op que devuelve `EventId::nil()` y no entra en pánico. `sample_rate` DEBE descartar eventos de forma determinista por semilla. |
| RF-283 | El evento DEBE incluir un stack capturado con `Backtrace::force_capture`, marcar `in_app` las tramas de la app y calcular una huella estable de 16 hexadecimales sobre `tipo|símbolo|culprit`, de modo que el mismo error agrupe en la misma incidencia y errores distintos no se mezclen. La captura NO DEBE incluir cabeceras sensibles (`authorization`, `cookie`, `set-cookie`, `x-api-key`). |
| RF-284 | `install_panic_hook` DEBE encadenar el gancho anterior, capturar un evento `Fatal` con el mensaje y el stack del pánico y dejar que el proceso siga el comportamiento del gancho previo; instalarlo dos veces NO DEBE duplicar eventos. |
| RF-285 | `MemoryCatchStore` DEBE implementar `append`, `query`, `get`, `prune`, `settings` y `set_settings` con acceso concurrente seguro, tope de eventos (10 000 por defecto), orden descendente y los filtros de `EventFilter`; `prune` DEBE borrar por fecha y devolver cuántos quitó. |
| RF-286 | `RedisCatchStore` (feature `redis`) DEBE conectar por `redis://[:contraseña@]host:puerto[/db]`, autenticar y seleccionar la base cuando el URL lo pida, guardar los eventos en el ZSET `rddcatch:events` y los ajustes en `rddcatch:settings`, aplicar los filtros con `ZRANGEBYSCORE`, podar con `ZREMRANGEBYSCORE` y reintentar una vez por operación ante un fallo de conexión. NO DEBE prometer clúster, Sentinel ni TLS, y DEBE poder compartir un `RedisClient` entre stores. |
| RF-287 | El despacho de webhooks DEBE enviar un `POST` JSON por webhook habilitado tras guardar el evento, con `x-rdd-catch-event` y `x-rdd-catch-signature: sha256=<HMAC-SHA256>`, tiempo límite de 5 s y un solo intento; un fallo solo se registra. `GET` de ajustes NO DEBE devolver el secreto y un `PUT` con secreto vacío DEBE conservar el anterior; la prueba DEBE enviar un evento sintético. |
| RF-288 | `CatchHttp` DEBE servir las rutas de §10.14 bajo `CatchHttpConfig::path` (por defecto `/rdd-catch`), ejecutar `prepare` y `authorize` con el mismo mapeo a Problem Details que los handlers, autenticar la ingesta con `x-rdd-catch-auth` comparando clave y proyecto en tiempo constante, responder 404/405 en Problem Details y respetar el límite de cuerpo (413). La plataforma NO DEBE interpretar el evento ni las métricas (RP-034). |
| RF-289 | La UI del dashboard DEBE ser una app Vue 3 + TypeScript estricto + Tailwind + shadcn-vue + Lucide con el tema «oxide forge», compilada con Vite a un único HTML embebido con `include_str!`, sin CDN, `eval`, peticiones externas ni fuentes descargadas. DEBE ofrecer Resumen (totales, incidencias, usuarios, proporción de errores, serie temporal, niveles, top de incidencias y tags), Incidencias con filtros, Detalle con stack y breadcrumbs, Webhooks y Ajustes, con gráficos SVG en línea y el Bearer en `sessionStorage`. |
| RF-290 | La fachada DEBE declarar `catch = ["dep:rdd-catch", "rdd-axum/catch"]`, `catch-redis = ["catch", "rdd-catch/redis"]` y `catch-webhook = ["catch", "rdd-catch/webhook"]`, y reexportar el modelo y el montaje como `rdd::catch`; la función `catch` DEBE reexportarse también en la raíz (`rdd::catch(&err)`). Activar `catch` sin `axum` DEBE ser un error de compilación claro (RP-012), y `rdd-catch` NO DEBE registrarse en `run_main` (RA-026). |
| RF-291 | `example/todo-app --catch` DEBE inicializar el hub con `SqlCatchStore` sobre el adaptador de BD del demo (SQLite por defecto, o el motor de `DATABASE_URL`) y cambiar a `RedisCatchStore` solo cuando exista `REDIS_URL`; con `RDD_MEMORY` usa el `MemoryBackend` como adaptador. DEBE montar `/rdd-catch` protegido con el JWT de administración, añadir una breadcrumb por petición, capturar el error de `POST /catch-demo/fail` y documentar esa ruta en OpenAPI solo cuando `--catch` y `--openapi` estén activos. La suite K-01 a K-11 (§20) DEBE cubrirlo. |
| RF-292 | `SqlCatchStore` DEBE implementar `CatchStore` sobre `Arc<dyn DbAdapter>` sin depender de ningún driver (RA-026), con las tablas de `SqlCatchStore::SCHEMA`, el evento serializado en `payload` y las columnas de filtro; `append` respeta el tope, `query` filtra, ordena y pagina, `get` devuelve el evento, `prune` borra por fecha y devuelve el conteo, y `settings`/`set_settings` usan la fila `default`. Una fila ilegible DEBE omitirse con `tracing` sin fallar la consulta. El mismo store DEBE funcionar con SQLite, PostgreSQL y los demás motores de §12 sin cambiar el crate. |

---

## 11. Sistema de middlewares

### 11.1 Modelo

Un middleware es una función asíncrona sobre los tipos del núcleo (`Request`, `Next`, `Response`) que devuelve una respuesta o un `Error`. El núcleo **compone la cadena completa** antes de entregar el handler a la plataforma (RP-005), por lo que el orden y la semántica son idénticos en cualquier plataforma.

```rust
pub trait Middleware: Send + Sync + 'static {
    fn handle(&self, req: Request, next: Next)
        -> impl Future<Output = Result<Response>> + Send;
}
```

**Compatibilidad con Tower:** el trait `Middleware` NO depende de Tower. Las capas Tower existentes se pueden usar **solo** con `AxumPlatform` y envuelven por fuera toda la cadena de `rdd` (RF-089).

### 11.2 Formas de registro

```rust
// A. Global
App::new()
    .middleware(Cors::permissive())
    .middleware(Logger::default())

// B. Función (sin trait ni boilerplate)
.middleware(fn_middleware(|req, next| async move {
    tracing::info!("{} {}", req.method(), req.uri());
    next.run(req).await
}))

// C. Capa Tower: es una opción de la plataforma Axum, no de App (RF-089)
//    .run_on(AxumPlatform::new().layer(CompressionLayer::new()), addr)

// D. Por controller o por ruta
#[controller("/tasks")]
#[middleware(Authenticated)]
impl TaskController {
    #[delete("/:id")]
    #[middleware(RequireRole::new("admin"))]
    async fn remove(svc: TaskService, id: Path<Uuid>) -> Result<()> { svc.remove(*id).await }
}
```

### 11.3 Orden de ejecución

El primer middleware registrado es el **más externo**.

```
Request ─► [globales en orden de registro] ─► [de módulo] ─► [de controller] ─► [de ruta] ─► handler
Response ◄──────────────────────────── (el mismo camino a la inversa) ◄─────────────────────────┘
```

| ID | Requisito |
|---|---|
| RF-080 | El orden anterior DEBE respetarse y estar cubierto por un test (§21). |
| RF-081 | Los middlewares globales DEBEN envolver también las respuestas 404/405 (fallback), para que CORS y logging cubran rutas inexistentes. |
| RF-082 | Un middleware PUEDE cortocircuitar devolviendo `Err(Error::...)` o una `Response` sin llamar a `next`. |
| RF-083 | Un middleware PUEDE pasar datos a los handlers con `req.extensions_mut().insert(valor)`; el handler los lee con `Ext<T>`. |
| RF-084 | Un middleware PUEDE obtener servicios con `req.resolve::<T>()` (usa el contenedor, §6.3). |
| RF-085 | `CORS` DEBE registrarse primero. Debe responder el preflight `OPTIONS` antes de cualquier autenticación. |
| RF-089 | Las capas Tower se configuran en la plataforma (`AxumPlatform::new().layer(...)`), envuelven por fuera toda la cadena de middlewares de `rdd` y NO pueden aplicarse por módulo, controller ni ruta. Las demás plataformas NO están obligadas a soportarlas. |

### 11.4 `#[middleware(expr)]`

| ID | Requisito |
|---|---|
| RF-086 | `expr` es cualquier expresión Rust que produzca un valor `impl Middleware`. |
| RF-087 | Múltiples `#[middleware]` en el mismo elemento se aplican en el orden en que aparecen (el primero es el más externo). |
| RF-088 | Un middleware de ruta NO DEBE ejecutarse si la ruta no hace match (no afecta a 404). |

### 11.5 Crate `rdd-cors`

Implementación **propia** sobre el trait `Middleware` del núcleo (sin Tower), de modo que funciona igual en cualquier plataforma. Sigue el protocolo CORS del estándar Fetch.

```rust
// Desarrollo: cualquier origen. Infallible, pero avisa en release (RF-091).
Cors::permissive()

// Seguro por defecto: el builder acumula y `build()` valida (RF-090, RF-092).
Cors::new()
    .allow_origin("https://miapp.com")
    .allow_methods([Method::GET, Method::POST, Method::PUT, Method::DELETE])
    .allow_headers([header::CONTENT_TYPE, header::AUTHORIZATION])
    .expose_headers(["x-request-id", "ratelimit-remaining"])
    .allow_credentials(true)
    .max_age(Duration::from_secs(3600))
    .build()?

// Lee la sección [cors] del rdd.toml del directorio actual (§15, RF-093).
Cors::from_config()?
```

Dos tipos, no uno: `Cors::new()` devuelve un **builder** que acumula sin validar,
y su `build()` devuelve `Result<Cors, CorsConfigError>`. `Cors` es el middleware ya
validado y lo único que `App::middleware` acepta. Separarlos permite encadenar los
setters sin un `?` por línea y, a la vez, rechazar en la construcción una
combinación que el estándar prohíbe (RF-092). `allow_origin` se puede llamar
varias veces: cada llamada añade un origen a la lista. `permissive()` devuelve
`Cors` directamente y `from_config()` devuelve `Result<Cors, CorsConfigError>`,
porque en un caso no hay nada que validar y en el otro los valores vienen de un
archivo.

`from_config()` lee el `rdd.toml` del directorio actual (§15). Sin sección
`[cors]` equivale a `Cors::new().build()`: deniega todo origen cruzado (RF-090),
nunca abre por omisión. Un `rdd.toml` que no existe se trata igual que uno sin la
sección; uno que existe pero no parsea es un error, porque ahí sí hay una
intención de configurar que no se puede cumplir. Un método o una cabecera que no
parsea produce error nombrando el valor inválido. La configuración CORS es una
decisión de seguridad: no puede fallar en silencio ni resolverse en la primera
petición.

Tres detalles que el builder tiene que resolver para no dejar huecos:

- **Sin `allow_methods`**, el preflight anuncia los métodos safelisted del
  estándar Fetch: `GET, HEAD, POST`. **Sin `allow_headers`** anuncia
  `accept, accept-language, content-language, content-type`, que son las
  cabeceras safelisted. RF-096 exige que ambas cabeceras estén presentes, así que
  omitirlas no es una opción; anunciar la lista safelisted es el mínimo honesto.
- **`Vary: Origin` se añade también al origen denegado.** No es una cabecera
  `Access-Control-*` ni concede nada: sin ella una caché intermedia podría servir
  la respuesta denegada a un origen que sí estaba permitido.
- **Una petición normal con credenciales** lleva `Access-Control-Allow-Credentials:
  true` además del origen reflejado; sin esa cabecera el navegador descarta la
  respuesta aunque el origen esté en la lista.

| ID | Requisito |
|---|---|
| RF-090 | `Cors::new().build()` sin configuración DEBE denegar todo origen cruzado (seguro por defecto). |
| RF-091 | `Cors::permissive()` DEBE emitir un `tracing::warn!` en perfil `release`. |
| RF-092 | `allow_credentials(true)` combinado con origen comodín (`*`) DEBE rechazarse en `build()` y en `from_config()` con error claro (la especificación CORS lo prohíbe). |
| RF-093 | `from_config()` lee `allow_origins`, `allow_methods`, `allow_headers`, `expose_headers`, `allow_credentials`, `max_age_secs` de la sección `[cors]`. Sin la sección, el resultado es el de RF-090. |
| RF-094 | El preflight `OPTIONS` DEBE responder 204 sin ejecutar middlewares internos ni handlers. |
| RF-095 | `rdd-cors` NO DEBE depender de ninguna plataforma ni de Tower; entre los crates del framework, solo de `rdd-core` (RA-011, ADR-13). `http`, `bytes`, `serde`, `thiserror`, `toml` y `tracing` están permitidos por §4.2. |
| RF-096 | **Preflight** = `OPTIONS` con cabeceras `Origin` y `Access-Control-Request-Method`. Si el origen está permitido, DEBE responder 204 con `Access-Control-Allow-Origin`, `Access-Control-Allow-Methods`, `Access-Control-Allow-Headers`, `Access-Control-Max-Age` (y `Access-Control-Allow-Credentials` si aplica), más `Vary: Origin, Access-Control-Request-Method, Access-Control-Request-Headers`. Sin `allow_methods`/`allow_headers` configurados, anuncia las listas safelisted de §11.5. |
| RF-097 | **Petición normal** con origen permitido: DEBE añadir `Access-Control-Allow-Origin` (el origen reflejado, o `*` solo si no hay credenciales), `Vary: Origin`, `Access-Control-Allow-Credentials: true` si hay credenciales y, si está configurado, `Access-Control-Expose-Headers`. |
| RF-098 | **Origen no permitido:** NO DEBE añadir ninguna cabecera `Access-Control-*` ni bloquear la petición (el bloqueo lo ejecuta el navegador). Un preflight de origen no permitido responde 204 sin cabeceras CORS. `Vary: Origin` sí se añade, por la razón de caché de §11.5. |
| RF-099 | Las peticiones sin cabecera `Origin` no son CORS y DEBEN pasar intactas. |

### 11.6 Crate `rdd-logger`

| ID | Requisito |
|---|---|
| RF-100 | Por cada petición DEBE emitir un evento `tracing` con: método, ruta, estado, latencia en ms y `request_id`. |
| RF-101 | DEBE generar `x-request-id` (UUID) si la petición no lo trae, propagarlo a la respuesta y añadirlo al span. |
| RF-102 | El nivel DEBE ser `INFO` para 2xx/3xx, `WARN` para 4xx y `ERROR` para 5xx. |
| RF-103 | NO DEBE registrar cuerpos ni cabeceras `Authorization`/`Cookie`. |
| RF-104 | Formato configurable: `Logger::default()` (legible) o `Logger::json()`. |

### 11.7 Rate limiting

El núcleo incluye `RateLimit`, un middleware de ventana fija que puede
registrarse globalmente, por módulo, controller o ruta. La aplicación provee
una función que obtiene la clave de cada petición; el núcleo no presupone que
una cabecera de proxy identifique al cliente de forma confiable.

```rust
struct AuthenticatedUser {
    id: u64,
}

let limiter = RateLimit::new(60, Duration::from_secs(60), |req| {
    req.extensions()
        .get::<AuthenticatedUser>()
        .map(|user| format!("user:{}", user.id))
        .unwrap_or_else(|| "anonymous".to_owned())
})?;

App::new().middleware(limiter);
```

El middleware de autenticación debe validar las credenciales e insertar la
identidad en las extensiones de la petición antes de ejecutar el limitador.

| ID | Requisito |
|---|---|
| RF-105 | `RateLimit::new` DEBE rechazar límites cero o ventanas de duración cero. El contador DEBE ser independiente por clave y reiniciarse al terminar la ventana fija. |
| RF-106 | Las peticiones dentro del límite DEBEN continuar por la cadena y llevar `RateLimit-Limit`, `RateLimit-Remaining` y `RateLimit-Reset`. |
| RF-107 | Una petición sobre el límite DEBE cortocircuitarse con `429 Too Many Requests`, cuerpo Problem Details y cabeceras `Retry-After` y `RateLimit-*`. |
| RF-108 | El almacenamiento del middleware es local al proceso y acotado (10 000 claves por defecto). Si se alcanza la capacidad sin claves expiradas que liberar, DEBE responder `503 Service Unavailable` y emitir un aviso `tracing`; `with_max_keys` permite ajustar la capacidad. |
| RF-109 | La función de clave DEBE ser proporcionada por la aplicación. No se debe confiar en `X-Forwarded-For` u otras cabeceras de identidad si el proxy que las establece no es confiable. El middleware no coordina límites entre réplicas; para ello se requiere un proxy o almacenamiento compartido. |

---

## 12. Persistencia

La persistencia es **multi-motor vía adaptadores**, con el mismo contrato que las
plataformas de §4.4: el núcleo define el puerto y cada motor lo implementa en su
propio crate. ADR-16 sustituye a ADR-10.

### 12.1 El puerto `DbAdapter` y `Repo<T>`

`Repo<T>` no cambia de cara al usuario: es un handle con los seis métodos.

```rust
impl<T: Aggregate + Persist> Repo<T>
where
    T::Id: Into<Value>,
{
    pub fn new(adapter: Arc<dyn DbAdapter>) -> Self;
    pub async fn get(&self, id: T::Id) -> Result<T>;               // NotFound si no existe
    pub async fn find(&self, id: T::Id) -> Result<Option<T>>;
    pub async fn all(&self) -> Result<Vec<T>>;
    pub async fn save(&self, aggregate: &T) -> Result<()>;         // upsert por id
    pub async fn delete(&self, id: T::Id) -> Result<()>;           // NotFound si no existe
    pub async fn exists(&self, id: T::Id) -> Result<bool>;
}
```

La cota `T::Id: Into<Value>` es necesaria porque `Aggregate::Id` (§7.1) es un tipo
asociado libre y el puerto solo habla `Value`. El núcleo provee `From` para `Uuid`,
`String`, `&str`, `bool`, `i64` e `i32`; un identificador exótico necesita su propio
`From`. `Repo<T>` implementa `FromContainer` (§6.3), así que `#[service]` lo inyecta
sin registro por agregado: lee el valor `Db` que `App::build()` deja en el contenedor.

```rust
/// Adaptador activo, inyectable por tipo (RF-022). Lo registra `App::build()`.
pub struct Db(pub Arc<dyn DbAdapter>);
```

Por debajo habla con un puerto object-safe. El núcleo no conoce ningún driver
(RA-014): solo este trait, un valor neutro y una fila neutra.

```rust
// rdd-core
pub enum Value {
    Null, Bool(bool), I64(i64), F64(f64),
    Text(String), Bytes(Vec<u8>), Uuid(uuid::Uuid), Json(serde_json::Value),
}

/// Fila neutra: columna → valor. Conserva el orden de inserción, pero el orden no
/// es contractual: `from_row` lee por nombre.
pub struct Row { /* … */ }

pub trait DbAdapter: Send + Sync + 'static {
    fn name(&self) -> &'static str;
    fn get<'a>(&'a self, table: &'a str, id_column: &'a str, id: &'a Value)
        -> BoxFuture<'a, Result<Option<Row>>>;
    fn all<'a>(&'a self, table: &'a str) -> BoxFuture<'a, Result<Vec<Row>>>;
    fn save<'a>(&'a self, table: &'a str, columns: &'a [&'a str], values: &'a [Value])
        -> BoxFuture<'a, Result<()>>;
    fn delete<'a>(&'a self, table: &'a str, id_column: &'a str, id: &'a Value)
        -> BoxFuture<'a, Result<bool>>;
}
```

La vida `'a` es explícita y común a todos los argumentos: con `BoxFuture<'_>` el
elisión la ata solo a `&self`, y el `async move` del adaptador no podría capturar
`table` ni `id`. Sigue siendo object-safe.

`id_column` va explícito en `get` y `delete` porque un motor SQL necesita el nombre
de la columna para el `WHERE` y no puede adivinarlo: `Persist::COLUMNS[0]` puede
llamarse `task_id`, no `id`. `Repo<T>` lo pasa desde `T::COLUMNS[0]`; los motores
documentales y KV lo ignoran (usan `_id` o la clave). `all` no recibe columnas y
hace `SELECT *`, así que **el orden de `Row` no es contractual**: `from_row` lee
por nombre y las columnas de más se ignoran.

El puerto tiene **cuatro** operaciones, no seis: `find`/`get` se distinguen en
`Repo<T>` (una devuelve `Option`, la otra `NotFound`) y `exists` se resuelve con
`get`. Así cada motor implementa menos y hay menos superficie que portar.

En `save`, `columns[0]` y `values[0]` SON el identificador; es la convención que
permite el upsert sin firmar un método por motor.

| ID | Requisito |
|---|---|
| RF-110 | `Repo<T>` es un **handle** sobre `Arc<dyn DbAdapter>`. `MemoryBackend` vive en el núcleo (no arrastra driver); cada motor vive en su crate. |
| RF-111 | El adaptador se elige al arrancar por el **esquema de la URL**: `sqlite://`, `postgres://`/`postgresql://`, `mysql://`/`mariadb://`, `mongodb://`, `redis://`, `sqlserver://`. SQLite se incluye por defecto en la fachada `rdd`; `.in_memory()` fuerza memoria. Un esquema cuyo adaptador no está instalado DEBE fallar **al arrancar** diciendo qué crate añadir, nunca en tiempo de petición. |
| RF-112 | `save` DEBE ser un upsert atómico en una sola operación nativa del motor (§12.5). |
| RF-113 | Toda consulta DEBE usar parámetros enlazados; NO DEBE interpolarse texto del usuario. En motores sin parámetros (Redis) la clave se compone solo con el identificador saneado. |
| RF-114 | Los identificadores DEBEN entrecomillarse con la convención del motor (§12.5). El usuario nunca escribe comillas de SQL a mano. |
| RF-115 | Para consultas especiales un service PUEDE inyectar el handle nativo del adaptador (`Db`, p. ej. `sqlx::PgPool`) y usar el cliente directamente. Ese código es específico del motor y no portable. |
| RF-116 | El pool DEBE configurarse en `rdd.toml` (`max_connections`, `acquire_timeout_secs`). Los motores sin pool propio (MSSQL) lo añaden dentro de su adaptador. |
| RF-117 | `.run()` NO DEBE aplicar migraciones automáticamente. Las migraciones son un paso explícito (`rdd db migrate deploy`). |

### 12.2 `Persist`

Neutro: ya no recibe una fila de PostgreSQL.

```rust
pub trait Persist: Aggregate + Sized {
    const TABLE: &'static str;
    const COLUMNS: &'static [&'static str];
    fn to_values(&self) -> Vec<Value>;
    fn from_row(row: &Row) -> Result<Self>;
}
```

Lo implementa `#[aggregate(table = ...)]` (RF-032) o, con `row = ...`, el código
generado en `src/generated/` (§13.6). `COLUMNS` y `to_values` DEBEN tener la misma
longitud y el mismo orden, con el identificador primero.

Los motores documentales y KV no consultan por columnas: serializan el agregado
completo con `serde`. `Persist` sigue siendo el contrato común porque `TABLE`
(colección o prefijo de clave) y el identificador son universales.

### 12.3 Transacciones y concurrencia

Fuera de alcance en 0.x. Cada `save` es autocommit. La concurrencia optimista
(columna `version`) y `#[transactional]` son candidatos posteriores. El puerto NO
expone transacciones: exigirlas obligaría a todos los motores a soportarlas, y
Redis no las ofrece como un SQL.

### 12.4 Suite de conformidad (`rdd-db-tests`)

Mismo razonamiento que ADR-15 para las plataformas: sin una suite compartida, el
puerto acaba copiando la forma del primer adaptador escrito.

| ID | Requisito |
|---|---|
| RF-180 | Todo adaptador DEBE pasar `rdd-db-tests`: los seis métodos de `Repo<T>`, upsert que actualiza sin duplicar, `NotFound` en `get`/`delete` de un id inexistente, `all` con tabla vacía, y round-trip de cada variante de `Value` que el motor soporte. |
| RF-181 | La suite DEBE poder correr contra memoria sin servidor, y contra cada motor real cuando haya instancia. CI DEBE distinguirlas: un fallo de conexión no es un fallo de conformidad. |
| RF-182 | Un motor que no soporte una variante de `Value` DEBE declararlo en su adaptador, y la suite DEBE saltar ese caso con razón explícita, nunca pasar en silencio. |

El test de integración de cada adaptador se activa con `RDD_TEST_<MOTOR>_URL`
(`RDD_TEST_POSTGRES_URL`, `RDD_TEST_MYSQL_URL`, …). Sin la variable el test se
salta anunciándolo; con ella, un fallo de conexión es un fallo del test, no un
salto: así CI distingue «no hay servidor» de «el motor no cumple el contrato»
(RF-181). El crate del motor crea y destruye su propia tabla de sonda con su
cliente nativo, porque el puerto no tiene DDL (RF-117).

### 12.5 Semántica por motor

| Motor | Crate | Upsert (RF-112) | Identificadores (RF-114) | Notas |
|---|---|---|---|---|
| Memoria | `rdd-core` | reemplazo por id | — | Sin driver. Backend de tests y de `rdd run --memory` (RF-015). |
| SQLite | `rdd-sqlite` | `INSERT … ON CONFLICT (id) DO UPDATE` | `"tabla"."columna"` | `sqlx`. Adaptador predeterminado; crea el archivo local si no existe. Las columnas UUID y JSON se declaran `UUID` y `JSON` para conservar sus variantes. |
| PostgreSQL | `rdd-postgres` | `INSERT … ON CONFLICT (id) DO UPDATE` | `"tabla"."columna"` | `sqlx`. Referencia del puerto. Solo decodifica tipos con variante simétrica en `Value` (RF-187). |
| MySQL/MariaDB | `rdd-mysql` | `INSERT … ON DUPLICATE KEY UPDATE` | `` `tabla`.`columna` `` | `sqlx`. Exige clave primaria o única en `id`. |
| MongoDB | `rdd-mongodb` | `replaceOne` con `upsert: true` | no aplica | Documento completo por `_id`. `all` = `find({})`. |
| Redis | `rdd-redis` | `SET clave valor` | no aplica | KV. `all` = `SCAN`: **O(N), no apto para producción** con muchas claves. Sin consultas por campo. |
| SQL Server | `rdd-mssql` | `MERGE` | `[tabla].[columna]` | `tiberius-ng` + `bb8`. Necesita servidor real (RA-016). |

Redis tiene además un papel que no es el de repositorio: caché, sesiones y rate
limiting en `infrastructure/cache/` (§5.1). Son dos usos del mismo crate, no dos
crates.

| ID | Requisito |
|---|---|
| RF-183 | `rdd-redis` DEBE documentar que `all()` es un `SCAN` y NO DEBE presentarse como equivalente a un `SELECT` sin límites. |
| RF-184 | El adaptador de Redis para agregados y la API de caché (TTL, sesiones) DEBEN ser distinguibles en la API; un `Repo<T>` sobre Redis no aplica TTL implícito. |
| RF-185 | Añadir un motor nuevo NO DEBE requerir cambios en `rdd-core` ni en los demás adaptadores. Si los requiere, el puerto está mal diseñado. |
| RF-186 | Prisma (§13) sigue generando solo para PostgreSQL. Un proyecto sobre otro motor DEBE poder usar `Repo<T>` sin `schema.prisma`, y `rdd db generate` DEBE avisar de que no aplica a ese motor en vez de generar código inválido. |
| RF-187 | Cada adaptador DEBE limitar la decodificación a los tipos nativos con variante equivalente en `Value`, de modo que leer y volver a guardar sea simétrico. Un tipo fuera de esa lista (en PostgreSQL: `TIMESTAMPTZ`, `TIMESTAMP`, `DATE`, `NUMERIC`) DEBE producir un error que nombre la columna y el tipo y remita a **V15**, nunca convertirse a texto ni perderse en silencio: ligar un `String` envía el OID de `TEXT` y la columna lo rechaza al guardar. |

### 12.6 Registro de adaptadores y arranque

RA-014 prohíbe al núcleo conocer un driver, así que el núcleo tampoco puede saber
qué crate implementa `mongodb://`. La solución es la misma que RP-012 usa para la
plataforma por defecto: **un registro global en el núcleo que la fachada puebla**.

```rust
// rdd-core::db
pub type AdapterFactory = fn(String) -> BoxFuture<'static, Result<Arc<dyn DbAdapter>>>;

/// Declara un motor conocido aunque no esté instalado: da el mensaje de RF-111.
pub fn declare(schemes: &[&'static str], crate_name: &'static str, feature: &'static str);
/// Instala la factoría de un motor compilado en la fachada.
pub fn install(scheme: &str, factory: AdapterFactory);
/// Resuelve el esquema de la URL; error de arranque si no hay factoría.
pub fn factory_for(url: &str) -> Result<AdapterFactory>;
```

`declare` la llama la fachada para los seis motores, con o sin feature; `install`
solo para los compilados. Así el mensaje de un esquema no instalado nombra crate y
feature exactos, y **añadir un motor nuevo no toca el núcleo** (RF-185): basta su
crate y una línea en la fachada.

Las features de la fachada son `axum` y `sqlite` por defecto, más una por motor
opcional (`postgres`, y las que se añadan con cada crate), `socket` para
`rdd-socket` (§10.5), `mcp` para `rdd-mcp` (§10.6), `mcp-http` para el montaje
`/mcp` (§10.8), `graphql` para `rdd-graphql` y el montaje `/graphql` (§10.9),
`openapi` para `rdd-openapi` y la documentación `/api-docs` (§10.10) y
`static-files` para `rdd-static` y el montaje de archivos estáticos (§10.11).
Activar la feature de un motor trae el crate como dependencia
`optional`, re-exporta su adaptador y hace que `rdd::run_main` llame a su
`register()`; `socket` activa `rdd-socket` y la feature `ws` de `rdd-axum`, y
re-exporta el hub, porque el hub no necesita registro; `mcp` trae `rdd-mcp` y
re-exporta `McpServer`, `Tool`, `serve_stdio` y `serve_stdio_with` (más
`Extensions` y `ToolContext`) por el mismo motivo: no hay nada que registrar ni
conectar; `mcp-http` activa `mcp` y `rdd-axum/mcp-http` y re-exporta `McpHttp`,
`McpHttpConfig` y `McpHttpResponse` (RA-020); `graphql` activa `rdd-graphql` y
`rdd-axum/graphql` y re-exporta `rdd_graphql` como `rdd::graphql` con su motor y
sus macros (RF-243), sin nada que registrar; `openapi` activa `rdd-openapi` y
`rdd-axum/openapi` y re-exporta el documento, el builder y el montaje como
`rdd::openapi` (RF-252), tampoco hay nada que registrar ni conectar;
`static-files` activa `rdd-static` y `rdd-axum/static-files` y re-exporta
`StaticFiles`, `StaticFilesConfig`, `AuthorizeFn`, `DEFAULT_MOUNT` y
`DEFAULT_INDEX` (también como `rdd::static_files`, RF-260), sin nada que
registrar; `jobs` activa `rdd-jobs` y reexporta el puerto, `Job`, `JobId`,
`Worker`, `WorkerConfig`, `JobContext`, `JobState` e `InMemoryQueue` como
`rdd::jobs`; `jobs-sqlite` activa `jobs`, `sqlite` y `rdd-sqlite/jobs` y añade
`SqliteQueue` al mismo reexport (RF-267). La cola no se monta en el router ni se
registra en `run_main`: la app compone el `Worker` y lo ejecuta junto al servidor
(§10.12). `upload` activa `rdd-upload` y reexporta el puerto, `ObjectKey`,
`ObjectMeta`, `PutOptions`, `StoredObject`, `Secret`, `MemoryStorage` y
`UploadConfigError` como `rdd::upload`; `upload-aws`, `upload-azure`,
`upload-gcs` y `upload-r2` activan la feature homónima del crate y añaden
`S3Storage`, `AzureBlobStorage`, `GcsStorage` y `R2Storage` con sus
configuraciones (RF-276, RA-025). El
storage tampoco se monta ni se registra: la app lo usa desde sus services. Es
`run_main` —el código que expande `#[rdd::main]`— y no un
inicializador global, porque la fachada solo puede ejecutar código en el camino
que ella misma genera, igual que RP-012 con la plataforma. `catch` activa
`rdd-catch` y `rdd-axum/catch`, y reexporta el modelo, `SqlCatchStore`,
`MemoryCatchStore`, el hub, la función `catch` y el montaje como `rdd::catch`
(RF-290); `catch-redis` añade `RedisCatchStore`/`RedisClient` y `catch-webhook`
añade el despacho de webhooks con su cliente HTTP. `init` se llama desde la app,
no desde `run_main`, porque necesita el store y la configuración que elige la
app; el montaje `/rdd-catch` sí vive en `rdd-axum` (RP-034, RA-026).
`register()` es idempotente y hace ambas cosas: `declare` para sus esquemas e
`install` de su factoría.

| ID | Requisito |
|---|---|
| RF-118 | `App::build()` DEBE seguir siendo **síncrono**: compone rutas, middlewares y contenedor sin I/O (RF-012). Con una URL pendiente de conectar DEBE fallar diciendo que se llame a `App::connect().await` o se use `.run()`. |
| RF-119 | `App::connect(self) -> Result<Self>` DEBE resolver la URL por el registro, conectar y dejar el adaptador en el builder. `.run()`/`.run_on()` lo llaman antes de componer, así que un esquema sin adaptador o una conexión rechazada fallan **antes** de abrir el socket (RF-111). `.adapter(Arc<dyn DbAdapter>)` inyecta uno ya conectado y salta el registro. |
| RF-191 | `rdd::run_main` DEBE poblar el registro antes de ejecutar el `main` del usuario: `declare` para los seis esquemas de RF-111 estén o no compilados, e `install` para cada motor cuya feature esté activa. Sin esto el registro llega vacío a `App::connect()` y todo esquema falla, incluido `sqlite://` (RF-111, RF-119). |

---

## 13. Integración con Prisma

### 13.1 Decisión

El cliente `prisma-client-rust` **no se usa**: su repositorio principal indica que no recibe mantenimiento y su última versión soportada de Prisma es antigua. Se usa **Prisma únicamente como herramienta de esquema y migraciones**, y el adaptador del motor como cliente en tiempo de ejecución (ADR-03, ADR-16).

**Prisma sigue siendo solo PostgreSQL** (RF-186). El parser (§13.4), el mapeo de
tipos (§13.5) y los enums (§13.6) están escritos para PostgreSQL. Un proyecto
sobre MySQL, MongoDB, Redis o MSSQL usa `Repo<T>` sin `schema.prisma` y crea el
esquema con la herramienta nativa de su motor; unificar migraciones multi-motor
es una fase aparte, no un subproducto de los adaptadores.

```
schema.prisma ──► prisma migrate ──► prisma/migrations/*.sql        (Prisma CLI)
      │
      └────────► rdd db generate ──► src/generated/*.rs             (rdd-prisma)
                                      structs de fila + impl Persist neutro (§12.2)
```

### 13.2 Requisitos de entorno

| ID | Requisito |
|---|---|
| RN-020 | La CLI de Prisma DEBE ejecutarse con una **versión fijada** en `rdd.toml` (`[prisma] cli_version`), invocada vía `npx prisma@<versión>`. |
| RN-021 | Node.js es requisito **solo de desarrollo**. El binario de producción NO DEBE depender de Node ni de Prisma. |
| RN-022 | `rdd doctor` DEBE verificar: Node disponible, Prisma CLI resoluble, `DATABASE_URL` definida, conexión a la base de datos. |

⚠️ Las versiones recientes de Prisma han movido ciertos ajustes (como la URL de conexión) a un archivo de configuración propio (`prisma.config.ts`). Al iniciar la fase 0.4 se DEBE verificar qué estructura exige la versión fijada y reflejarlo en la plantilla de `rdd new`.

### 13.3 Comandos

| Comando `rdd` | Ejecuta |
|---|---|
| `rdd db migrate dev --name <n>` | `prisma migrate dev --name <n>`, y luego `rdd db generate`. |
| `rdd db migrate deploy` | `prisma migrate deploy` (producción/CI). |
| `rdd db migrate status` | `prisma migrate status`. |
| `rdd db reset` | `prisma migrate reset` (pide confirmación; rechaza ejecutarse si `RDD_ENV=production`). |
| `rdd db generate` | Parsea `schema.prisma` y emite `src/generated/`. |
| `rdd db check` | Comprueba que `src/generated/` está al día y que los aggregates coinciden con el esquema (§13.7). |

### 13.4 Gramática soportada de `schema.prisma` (subconjunto)

| ID | Requisito |
|---|---|
| RF-120 | El parser DEBE soportar: bloques `datasource`, `generator` (se ignoran), `model` y `enum`. |
| RF-121 | Campos con tipos escalares: `String`, `Boolean`, `Int`, `BigInt`, `Float`, `Decimal`, `DateTime`, `Json`, `Bytes`, y tipos `enum` declarados. |
| RF-122 | Modificadores de tipo: opcional `?` y lista `[]`. |
| RF-123 | Atributos de campo: `@id`, `@default(...)`, `@unique`, `@map("...")`, `@updatedAt`, `@db.Uuid` (y otros `@db.*` que afecten al tipo Rust). |
| RF-124 | Atributos de modelo: `@@map("...")`, `@@id([...])`, `@@unique([...])`, `@@index([...])`. |
| RF-125 | Relaciones (`@relation`): en 0.4 se reconocen para **leer la clave foránea** (campo escalar) pero NO se generan métodos de carga relacional. |
| RF-126 | Cualquier construcción no soportada DEBE producir error con archivo, línea y columna, nunca ignorarse en silencio; salvo bloques/atributos de la lista de ignorados. |
| RF-127 | Los comentarios `//` y `///` DEBEN ignorarse. |

### 13.5 Mapeo de tipos (PostgreSQL)

| Prisma | Rust | Notas |
|---|---|---|
| `String` | `String` | |
| `String @db.Uuid` | `uuid::Uuid` | Recomendado para ids. |
| `Boolean` | `bool` | |
| `Int` | `i32` | |
| `BigInt` | `i64` | |
| `Float` | `f64` | |
| `Decimal` | `rust_decimal::Decimal` | Requiere la feature correspondiente de SQLx. |
| `DateTime` | `chrono::DateTime<Utc>` | |
| `Json` | `serde_json::Value` | |
| `Bytes` | `Vec<u8>` | |
| `enum X` | `enum X` con `sqlx::Type` | |
| `T?` | `Option<T>` | |
| `T[]` | `Vec<T>` | Solo escalares/enums soportados por PostgreSQL. |

### 13.6 Código generado

⚠️ Pendiente de reconciliar al iniciar la fase 0.4: el ejemplo usa `sqlx::FromRow`
y `::rdd::Table`, mientras que §12.2 fija `Persist` y RA-014 prohíbe el driver en el
código del usuario; y lleva `created_at`, que RF-187 rechaza hasta que **V15** se
resuelva. Se corrige junto con la decisión de Prisma, no antes.

Para cada `model` se genera en `src/generated/rows.rs`:

```rust
// Generado por `rdd db generate`. NO EDITAR.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct TaskRow {
    pub id: Uuid,
    pub title: String,
    pub done: bool,
    pub created_at: DateTime<Utc>,
}

impl ::rdd::Table for TaskRow {
    const TABLE: &'static str = "tasks";
    const COLUMNS: &'static [&'static str] = &["id", "title", "done", "created_at"];
}
```

| ID | Requisito |
|---|---|
| RF-130 | Los nombres Rust DEBEN ser: modelo → `PascalCase` + sufijo `Row`; campo → `snake_case`. |
| RF-131 | Los nombres SQL DEBEN respetar `@map`/`@@map`. Sin ellos, se usa el nombre tal cual lo crea Prisma (modelo y campo con su capitalización original, siempre entre comillas, RF-114). |
| RF-132 | `src/generated/` DEBE empezar con un encabezado de "archivo generado" y DEBERÍA incluirse en git para que `cargo build` funcione sin Node. |
| RF-133 | La generación DEBE ser **determinista** (mismo esquema → mismos bytes) para que los diffs sean limpios. |
| RF-134 | Los enums generados DEBEN mapear a los tipos `ENUM` de PostgreSQL con el nombre que Prisma les da. |

### 13.7 Verificación aggregate ↔ esquema

`rdd db check` DEBE comprobar que cada `#[aggregate(table = "t")]` tiene todos sus campos como columnas de `t` con tipo compatible, y reportar discrepancias con nombre de campo y columna. Es análisis estático de mejor esfuerzo; el error definitivo sigue siendo el de SQLx en ejecución.

### 13.8 Trampas conocidas de Prisma que el framework DEBE manejar

| Comportamiento de Prisma | Consecuencia | Tratamiento en `rdd` |
|---|---|---|
| `@default(uuid())` y `@default(cuid())` los genera el **cliente Prisma**, no la base de datos. | Un `INSERT` desde SQLx no recibe valor por defecto. | El aggregate genera su propio id (`Uuid::new()`). La documentación recomienda `@default(dbgenerated("gen_random_uuid()")) @db.Uuid` si se quiere default en BD. |
| `@updatedAt` lo calcula el cliente Prisma. | La BD no actualiza la columna. | `Repo::save` DEBE asignar `now()` a las columnas `@updatedAt` en cada upsert. |
| Sin `@@map`, la tabla se llama como el modelo (`"Task"`, con mayúscula). | Consultas rotas si se escribe a mano `tasks`. | La plantilla del scaffold usa `@@map` y `@map` en snake_case (§15.2). |
| `@default(now())` sí crea un default en BD. | | Sin tratamiento especial. |

### 13.9 Alternativa documentada (no implementar en 0.4)

Generar el código desde la **introspección de la BD** (`information_schema`) tras aplicar migraciones, en lugar de parsear `schema.prisma`. Ventaja: no hay parser. Desventaja: se pierden semánticas de Prisma (`@updatedAt`, defaults de cliente). Se evaluará si el mantenimiento del parser resulta costoso (ADR-04).

---

## 14. CLI `rdd`

### 14.1 Comandos

| Comando | Descripción |
|---|---|
| `rdd new <name> [--database <motor>]` | Crea el proyecto con el árbol funcional mínimo de §5 (RF-002) y el módulo de ejemplo `tasks`, desactivable con `--no-example`. `--database` elige el motor predeterminado (RF-189). |
| `rdd g module <name>` | Genera un módulo con las cuatro capas estándar de §5 (RF-001). |
| `rdd g middleware <Name> [--module <m>]` | Genera un middleware propio. |
| `rdd add <paquete>` | Ejecuta `cargo add` para `cors`, `logger`, o un crate externo y muestra el fragmento a añadir en `main.rs`. |
| `rdd migrate [--database-url <url>] [--source <dir>]` | Aplica las migraciones SQL pendientes antes del despliegue. Por defecto lee la URL desde la variable indicada por `[database].url_env` y el directorio desde `[database].migrations_dir` (`migrations/`). |
| `rdd run [--memory]` | Ejecuta la app; con `--memory` usa backend en memoria (sin base de datos). |
| `rdd dev` | Como `run`, recompilando al cambiar archivos (usa `cargo-watch` si está instalado; si no, indica cómo instalarlo). |
| `rdd db ...` | §13.3 |
| `rdd check` | Verifica reglas de arquitectura (§17) y dependencias (RF-027). |
| `rdd doctor` | Verifica el entorno (§13.2). |

`--database` acepta los motores cuyo adaptador tiene feature en la fachada: hoy
`sqlite` (predeterminado) y `postgres`. La lista crece con cada crate de motor que
pase la suite de conformidad (§12.4, RA-016); un valor fuera de ella se rechaza al
parsear el flag, nombrando los disponibles, en vez de generar un proyecto que no
puede compilar. El flag no cambia el código de la app: el motor sigue decidiéndolo
el esquema de la URL al arrancar (RF-111). Lo que cambia son los **valores
predeterminados del proyecto**, que tienen que ser coherentes entre sí para que
`rdd new <name> --database postgres` compile y arranque sin edición manual
(RF-143): la feature de la fachada en `Cargo.toml`, `[database].provider` en
`rdd.toml`, el `provider` del `datasource` en `schema.prisma` (§15.2) y la URL de
respaldo de `main.rs` (§14.3) y de `.env`/`.env.example`.

`rdd migrate` lee `.env` y `rdd.toml`, aplica en orden ascendente los archivos
`<VERSION>_<DESCRIPCION>.sql` (VERSION entero positivo), y registra versiones y
checksums en `_sqlx_migrations`. Solo corre migraciones pendientes; una migración
ya aplicada cuyo contenido cambió produce un error. SQLite crea el archivo si no
existe; PostgreSQL requiere que la base ya exista. El comando soporta SQLite y
PostgreSQL, los drivers SQL disponibles actualmente. Los archivos SQL deben ser
compatibles con el motor configurado. No se ejecutan migraciones al arrancar la
app: CI/CD o el operador DEBE ejecutar `rdd migrate` como paso explícito antes
de `rdd run` o de poner la nueva versión en servicio. `--database-url` y
`--source` permiten sobreescribir los valores configurados.

| ID | Requisito |
|---|---|
| RF-188 | `rdd migrate` DEBE aplicar solo migraciones pendientes en orden, registrar versiones/checksums, fallar explícitamente ante errores o cambios de checksum y ser idempotente. El arranque del servidor NO DEBE migrar implícitamente; el despliegue DEBE poder ejecutar migraciones como paso separado. |
| RF-189 | `rdd new --database <motor>` DEBE dejar coherentes la feature de la fachada, `[database].provider`, el `provider` de Prisma y las URLs de respaldo de `main.rs`/`.env`/`.env.example`, de modo que el proyecto compile y arranque sin edición manual (RF-143). Sin el flag, el motor es `sqlite`. Un motor sin feature en la fachada DEBE rechazarse al parsear el flag. |
| RF-190 | El `rdd.toml` que genera `rdd new` DEBE ser TOML válido y parseable por los comandos que lo leen (`rdd migrate`, `rdd check`, `rdd doctor`). Un archivo de configuración generado que no se puede leer rompe RF-143 tanto como un proyecto que no compila. |
| RF-192 | Con módulo de ejemplo, `rdd new` DEBE generar `migrations/0001_tasks.sql` con el `CREATE TABLE` del agregado, de modo que `rdd migrate` funciona sin editar SQL a mano (RF-143, RF-188). El DDL es el mismo para SQLite y PostgreSQL: `id UUID PRIMARY KEY NOT NULL`, `title TEXT NOT NULL`, `done BOOLEAN NOT NULL DEFAULT FALSE`. **No** se usa `TEXT`/`INTEGER` en SQLite aunque su afinidad lo permita: `rdd-sqlite` decodifica por el **nombre de tipo declarado** (`codec.rs`), así que un `id TEXT` llegaría como `Value::Text` y un `done INTEGER` como `Value::I64`, y `Task::from_row` —que espera `Uuid` y `Bool`— fallaría al leer. SQLite acepta `UUID` y `BOOLEAN` como nombres de tipo y guarda el UUID como texto y el booleano como 0/1. Ninguna columna temporal: RF-187 las rechaza hasta que se resuelva V15. |

### 14.2 Archivos que genera `rdd g module tasks`

El árbol de módulo de §5, bajo `src/modules/tasks/`, contiene solo las cuatro
capas estándar y sus archivos funcionales (RF-001, RF-003, RF-005). `domain/`
define `Task` con `Aggregate` + `Persist` (§12.2) y el puerto async
`TaskRepository`; `application/` contiene los casos de uso CRUD, genéricos sobre el
puerto; `infrastructure/` implementa el puerto envolviendo `Repo<Task>`;
`presentation/` contiene los DTOs HTTP y `#[controller("/tasks")]` con los cinco
verbos (`list`, `get`, `create`, `update`, `remove`). Los tests unitarios se
mantienen inline con `#[cfg(test)]`, sin una carpeta adicional.

Los nombres que genera el CLI, con `tasks` como ejemplo: `TasksController`,
`TasksUseCases`, `TasksRepository` (adaptador), `TaskRepository` (puerto), `Task`
(agregado), `TaskResponse` (DTO de salida), `CreateTaskDto`, `UpdateTaskDto`,
`QueryTaskDto` y `MAX_TITLE_LEN`.

`domain/mod.rs` re-exporta `Task`, `TaskError` y `TaskRepository`, y **todos los
consumidores importan desde ahí**, no desde el archivo: `use …::domain::Task;`.
Es la API pública de la capa (RA-004) y lo que evita el aviso de `unused_imports`
que un re-export nadie usa produce en un crate binario, rompiendo RF-007. Las
otras tres capas solo declaran sus módulos: no tienen tipos que cruzen la
frontera tanto como el dominio.

El identificador es `uuid::Uuid` y lo genera `Task::new` (§7.2): el puerto no tiene
`next_id()` porque asignar ids es responsabilidad del motor o del agregado, no del
caso de uso. `Task` NO deriva `Deserialize` (RF-031): la entrada HTTP son los DTOs
de `presentation/`, nunca el agregado.

`infrastructure/tasks_repository.rs` no tiene almacén propio, ni `static`, ni
`shared()`, ni `new()` sin argumentos: recibe el `Repo<Task>` ya resuelto
(`TasksRepository::new(repo)`). El aislamiento de los tests lo dan `MemoryBackend`
y `TestApp` (RF-160), no un estático global compartido entre tests.

`modules/tasks/mod.rs` es la raíz de composición: declara las cuatro capas, define
`pub type TasksService = TasksUseCases<TasksRepository>;`, escribe a mano
`impl FromContainer` e `impl FromRequest` para `TasksService` (§6.3) y expone
`module()` con `providers: []`. Es el único archivo del módulo que nombra a la vez
`infrastructure/` y `rdd::http`, y por eso vive fuera de las cuatro capas (§17).

`TasksUseCases<R: TaskRepository>` NO lleva tipo por defecto: un `= TasksRepository`
obligaría a `application/` a importar `infrastructure/`, que RA-002 prohíbe. El
controller usa el alias `TasksService`, que es API pública del módulo (RA-004) y no
nombra el adaptador, así que RA-003 tampoco se viola.

El puerto declara `fn … -> impl Future<Output = …> + Send` y el adaptador lo
implementa con `async fn`, igual que `FromRequest` (§6.3): un `async fn` en el trait
no garantiza un futuro `Send`, que la plataforma sí exige.

Los tests del caso de uso viven en `modules/tasks/mod.rs`, no en `application/`:
necesitan el adaptador real y `MemoryBackend`, y solo la raíz de composición puede
nombrar ambos (RA-002). Cada test construye su propio `Repo::new(Arc::new(
MemoryBackend::new()))`, así que no hay estado compartido (RF-160). Las invariantes
del agregado se prueban en `domain/task.rs`.

`tests/acceptance.rs` incluye `src/` por `#[path]` porque un test de integración
no puede importar el crate binario; así `crate::modules::…` y `crate::app_*`
resuelven igual que en `main.rs` y no hay que duplicar el cableado. El test monta la
app sin `.database(url)`, de modo que `App::build()` registra `MemoryBackend`
(§12.6) y la aceptación corre sin servidor; el CRUD contra PostgreSQL real es la
aceptación de `todo-app-ddd` (§25.6), no la del scaffold.

### 14.3 Marcadores de registro

`rdd g module` DEBE insertar el módulo en dos archivos, buscando un marcador de
comentario en cada uno. Si el marcador no existe, DEBE mostrar las líneas a pegar
a mano en vez de fallar.

`src/modules/mod.rs` — declara el módulo Rust:

```rust
// rdd:mods
pub mod tasks;
```

`src/main.rs` — lo monta en la app:

```rust
// Parte del scaffold todavía no se llama y el proyecto tiene que compilar sin
// avisos (RF-143); no hay carpetas placeholder que silenciar (RF-004).
#![allow(dead_code)]

use rdd::prelude::*;

mod app_controller;
mod app_module;
mod app_service;
mod config;
mod generated;
mod modules;

#[rdd::main]
async fn main() -> Result<()> {
    let config = config::app_config::load();
    let addr = format!("{}:{}", config.host, config.port);

    let app = App::new()
        .config(config)
        // rdd:modules
        .module(modules::tasks::module())
        .module(app_module::module());

    // La URL viene solo del entorno (RF-063); el respaldo lo puso
    // `rdd new --database` en `config/database_config.rs` (RF-189).
    let app = app.database(config::database_config::url());

    // `rdd run --memory` deja `RDD_MEMORY=1` y tiene prioridad sobre la URL
    // (RF-015).
    let app = if std::env::var("RDD_MEMORY").is_ok() {
        app.in_memory()
    } else {
        app
    };

    app.run(&addr).await
}
```

`.database(url)` no conecta: `App::run` llama a `connect().await` antes de componer
(RF-119), así que un esquema sin adaptador falla antes de abrir el socket (RF-111).

La URL de respaldo no va inline en `main.rs` sino en `config/database_config.rs`,
que es donde vive la configuración (§15.1). Así `main.rs` es idéntico para todos
los motores y no depende de la longitud de la URL para pasar `cargo fmt --check`
(RF-007):

```rust
/// Respaldo del motor que eligió `rdd new --database` (§14.3, RF-189).
const FALLBACK_URL: &str = "sqlite://todo-app-ddd.db";

/// La URL del entorno o, si no está puesta o está vacía, la de respaldo.
pub fn url() -> String {
    super::env_opt("DATABASE_URL").unwrap_or_else(|| FALLBACK_URL.to_owned())
}
```

El valor de `FALLBACK_URL` lo fija `--database`, igual que el de `.env` y
`.env.example`: con `sqlite` es `sqlite://<paquete>.db`, que funciona sin servidor;
con `postgres` es `postgres://postgres:CAMBIAR@localhost:5432/<base_de_datos>`. El
nombre del archivo SQLite y el de la base son el del paquete (`@package@` y
`@database@` en las plantillas), no constantes. Un proyecto PostgreSQL recién
generado **compila** (RF-143) pero no arranca hasta que el operador ponga una URL
real en `.env`: no hay servidor que adivinar.

`rdd g module` inserta la línea nueva inmediatamente debajo del marcador, o sea
antes de `.module(app_module::module())`, y conserva el comentario. Si el
proyecto se generó con `--no-example`, el marcador va seguido directamente por
`.module(app_module::module())`.

La declaración vive en `src/modules/mod.rs` y no en `main.rs` porque con la
estructura de §5 los módulos son hijos de `modules/`; `main.rs` solo los monta.

| ID | Requisito |
|---|---|
| RF-140 | Todo comando que escribe archivos DEBE negarse a sobrescribir archivos existentes salvo `--force`. |
| RF-141 | `--dry-run` DEBE listar los archivos que se crearían/modificarían sin escribir. |
| RF-142 | Los nombres se normalizan: `Tasks`/`tasks`/`task-items` → módulo `snake_case`, tipos `PascalCase`. |
| RF-143 | Todo proyecto generado DEBE compilar (`cargo check`) sin cambios manuales. Esto es un test de aceptación (§21). |

---

## 15. Archivo `rdd.toml`

### 15.1 Esquema

```toml
[app]
name = "todo-app-ddd"
host = "0.0.0.0"
port = 3000
body_limit_bytes = 2_097_152

[database]
# El motor lo decide el esquema de la URL (RF-111). `provider` es orientativo:
# lo usa `rdd doctor` para saber qué crate de adaptador comprobar. Es el nombre
# de la feature de la fachada, no el token de Prisma (§15.2).
provider = "sqlite"            # sqlite | postgres | mysql | mongodb | redis | mssql | memory
url_env  = "DATABASE_URL"      # nombre de la variable; nunca la URL (RF-063)
max_connections = 10
acquire_timeout_secs = 5
migrations_dir = "migrations"  # lo lee `rdd migrate` (§14.1)

[prisma]
schema        = "prisma/schema.prisma"
cli_version   = "<fijar al iniciar fase 0.4>"
generated_dir = "src/generated"

[cors]                          # leído solo por rdd-cors (Cors::from_config)
allow_origins     = ["http://localhost:5173"]
allow_methods     = ["GET", "POST", "PUT", "PATCH", "DELETE"]
allow_headers     = ["content-type", "authorization"]
expose_headers    = ["x-request-id", "ratelimit-remaining"]
allow_credentials = false
max_age_secs      = 3600

[logger]                        # leído solo por rdd-logger
format = "pretty"               # "pretty" | "json"
```

### 15.2 Plantilla de `schema.prisma` que genera `rdd new`

El `provider` del `datasource` lo fija `--database` (RF-189), con el token que
Prisma espera y no el de la fachada: `sqlite` → `"sqlite"`, `postgres` →
`"postgresql"`. El ejemplo es el de PostgreSQL:

```prisma
datasource db {
  provider = "postgresql"
}

model Task {
  id    String  @id @default(dbgenerated("gen_random_uuid()")) @db.Uuid
  title String
  done  Boolean @default(false)

  @@map("tasks")
}
```

Sin `createdAt`: hasta que **V15** se resuelva, `Value` no tiene variante temporal
y el código generado desde este esquema no podría leer la columna (RF-187). Es la
misma decisión que §25.5. El generador DEBE emitir exactamente este modelo: una
columna que el adaptador rechaza al leer rompe el round-trip de `Persist` (§12.2).
`gen_random_uuid()` y `@db.Uuid` son de PostgreSQL; el equivalente SQLite se fija
al iniciar la fase 0.4, cuando Prisma deje de ser un marcador (§13.1).

⚠️ La forma exacta del bloque `datasource` (con o sin `url`) depende de la versión de Prisma fijada (§13.2).

| ID | Requisito |
|---|---|
| RF-150 | Secciones desconocidas en `rdd.toml` DEBEN ignorarse (permite a paquetes de terceros añadir las suyas); claves desconocidas dentro de secciones del núcleo DEBEN producir advertencia. |
| RF-151 | Cada paquete externo DEBE leer solo su propia sección. |

---

## 16. Convenciones

| Elemento | Convención | Ejemplo |
|---|---|---|
| Módulo (carpeta) | `snake_case`, plural | `tasks/` |
| Aggregate | `PascalCase`, singular | `Task` |
| Casos de uso | `<Módulo>UseCases`, genérico sobre el puerto | `TasksUseCases<R>` |
| Service (alias de DI) | `<Módulo>Service`, en `mod.rs` | `TasksService` |
| Controller | `<Módulo>Controller` | `TasksController` |
| Puerto del repositorio | `<Aggregate>Repository`, en `domain/` | `TaskRepository` |
| Adaptador del repositorio | `<Módulo>Repository`, en `infrastructure/` | `TasksRepository` |
| DTO de salida | `<Aggregate>Response` | `TaskResponse` |
| DTO de entrada | `<Verbo><Aggregate>Dto` | `CreateTaskDto` |
| Fila generada | `<Modelo>Row` | `TaskRow` |
| Middleware | Sustantivo o adjetivo | `Authenticated`, `RequireRole` |
| Tabla SQL | `snake_case`, plural (vía `@@map`) | `tasks` |
| Columna SQL | `snake_case` (vía `@map`) | `created_at` |
| Rutas REST | Sustantivos en plural, sin verbos | `PUT /tasks/:id/complete` solo para acciones de dominio |

El service, el controller y el adaptador llevan el nombre del **módulo** (plural);
el agregado, el puerto y los DTOs llevan el del **aggregate** (singular). Son dos
nombres distintos a propósito: `TaskRepository` es el puerto que `domain/` define
y `TasksRepository` es la clase que lo implementa en `infrastructure/`, así que
importarlos no puede confundirse (RA-007). §14.2 fija los nombres que emite el CLI.

---

## 17. Reglas de arquitectura (`rdd check`)

El análisis es estático por archivo, basado en la **carpeta y el nombre del
archivo** dentro del módulo (§5), usando `syn` para leer sentencias `use`.

| ID | Archivo | NO DEBE importar |
|---|---|---|
| RA-001 | `modules/<m>/domain/` | `axum`, cualquier driver (`sqlx`, `mongodb`, `redis`, `tiberius`), `rdd::http`, `rdd::mcp`, `application`, `infrastructure`, `presentation`, `generated` |
| RA-002 | `modules/<m>/application/` | `axum`, `rdd::http`, `rdd::mcp`, `infrastructure`, `presentation`, cualquier driver |
| RA-003 | `modules/<m>/presentation/` | `generated`, cualquier driver, `Repo`, `infrastructure` (la presentación no accede directamente a persistencia) |
| RA-004 | Un módulo `A` | Archivos internos de otro módulo `B`; solo puede usar su API pública (lo que `b/mod.rs` re-exporta con `pub use`) |

**RA-005.** Las violaciones DEBEN reportarse con archivo, línea, regla y sugerencia. `rdd check` retorna código distinto de cero si hay violaciones (apto para CI).

**RA-006.** Se permite suprimir una regla en una línea con `// rdd:allow(RA-003) motivo`; el motivo es obligatorio.

**RA-007.** `modules/<m>/infrastructure/` es la única capa que toca un adaptador o su driver. `application/` depende del puerto de `domain/`, nunca del crate del motor: cambiar de PostgreSQL a MongoDB no debe tocar un caso de uso (RF-185). La excepción es RF-115 (consultas especiales con el handle nativo), que DEBE suprimirse con `// rdd:allow(RA-007)` y motivo.

**RA-019.** Una tool MCP es un adaptador de entrada más y vive en `modules/<m>/presentation/` (por ejemplo, `presentation/task_tools.rs`). Solo puede llamar a la API pública del módulo —el alias del service, resuelto con `ctx.resolve()`— y RA-003 se le aplica igual: no importa `generated`, ni un driver, ni `Repo`, ni `infrastructure`. Compartir la carpeta con los controllers es deliberado: las dos puertas llaman al mismo caso de uso.

**La raíz de composición no es una capa.** Las reglas RA-001 a RA-003 y RA-007 se
aplican por carpeta, así que `modules/<m>/mod.rs` queda fuera: es el archivo que
cablea las cuatro capas y por tanto el único que puede nombrarlas a todas. Allí
viven `module()`, el alias del service concreto y las dos impls de DI (§6.3). Esto
no es una excepción a RA-002: `application/` sigue sin conocer `infrastructure/`
porque el caso de uso es genérico sobre el puerto **sin parámetro por defecto**, y
quien fija el tipo concreto es `mod.rs` con
`pub type TasksService = TasksUseCases<TasksRepository>;`. `presentation/` importa
ese alias —API pública del módulo, RA-004— y no el adaptador, así que RA-003 tampoco
se relaja.

---

## 18. Seguridad (requisitos base)

| ID | Requisito |
|---|---|
| RN-030 | Seguro por defecto: CORS cerrado (RF-090), límite de cuerpo (RF-017), errores internos sin detalle (RF-041). |
| RN-031 | SQL siempre parametrizado (RF-113). |
| RN-032 | Los logs NO DEBEN contener secretos (RF-103). |
| RN-033 | `rdd db reset` y `Cors::permissive()` DEBEN advertir o negarse en producción. |
| RN-034 | El proyecto DEBE ejecutar `cargo audit` (o `cargo deny`) en CI. |

---

## 19. Observabilidad

| ID | Requisito |
|---|---|
| RN-040 | Se usa `tracing`; el nivel se controla con `RUST_LOG`. |
| RN-041 | Cada petición tiene un span con `request_id` (RF-101); los logs emitidos dentro del handler lo heredan. |
| RN-042 | Al arrancar, la app DEBE registrar: dirección de escucha, backend de persistencia, módulos y rutas montadas. |
| RN-043 | Métricas (Prometheus) y trazas distribuidas: fuera del alcance 0.x. |
| RN-044 | La captura de errores es opcional (`rdd-catch`, §10.14): sin `init` no hay gancho ni store y la app se comporta igual. Capturar NO DEBE bloquear la petición ni cambiar su respuesta; un fallo del store o del webhook se registra y se descarta. El stack y las cabeceras redactadas son observabilidad, no telemetría de terceros: nada sale del proceso salvo los webhooks que la app configure. |

---

## 20. Testing

| ID | Requisito |
|---|---|
| RF-160 | `TestApp::new(app)` DEBE ejecutar la app **sin abrir un puerto** (invocando `HttpApp::dispatch` del núcleo, RP-014) y exponer un cliente con `.get()`, `.post()`, `.put()`, `.delete()`, `.json()`, `.header()`. |
| RF-161 | `TestApp` DEBE usar el backend en memoria por defecto. |
| RF-162 | Los aggregates se prueban como código Rust normal, sin framework (son tipos de dominio puros). |
| RF-163 | `rdd g module` DEBE generar un test de integración de ejemplo por módulo en `tests/`. |
| RF-164 | `TestApp::on(plataforma)` DEBERÍA levantar la app con una plataforma real en un puerto efímero para pruebas de integración de extremo a extremo. |

```rust
#[tokio::test]
async fn crea_y_completa_una_tarea() {
    let app = TestApp::new(App::new().in_memory().module(tasks::module()));

    let r = app.post("/tasks").json(&json!({"title": "Comprar leche"})).send().await;
    assert_eq!(r.status(), 201);
    let id = r.json::<Value>()["id"].as_str().unwrap().to_owned();

    let r = app.put(&format!("/tasks/{id}/complete")).send().await;
    assert_eq!(r.status(), 200);
    assert_eq!(r.json::<Value>()["done"], true);

    let r = app.put(&format!("/tasks/{id}/complete")).send().await;
    assert_eq!(r.status(), 409);   // la regla del aggregate se refleja como Conflict
}
```

### Suite MCP (`rdd-mcp`)

Los casos M-01 a M-09 cubren el protocolo de §10.6 y el transporte de §10.7. Se
ejercitan con un cliente de prueba sobre `serve_io` (sin proceso) y, en M-07/M-09,
contra el binario real; el cliente escribe una línea JSON y lee una línea JSON.

| ID | Requisito |
|---|---|
| RF-220 | El protocolo y el transporte DEBEN probarse en proceso con `serve_io` sobre `tokio::io::duplex`: M-01 a M-06 y M-08 no levantan un proceso ni abren un puerto. |
| RF-221 | Al menos un caso (M-07) DEBE lanzar el binario real y M-09 el demo `--mcp`, comprobando que `stdout` solo lleva protocolo y que el proceso termina solo al cerrar `stdin` (RF-214, RF-215, RF-219). |

| Caso | Verifica | Requisitos |
|---|---|---|
| M-01 | `initialize` negocia una versión soportada, devuelve `capabilities.tools` y `serverInfo`; `notifications/initialized` no responde | RF-205, RF-206 |
| M-02 | `ping` responde `{}` conservando el `id` numérico y el de cadena; un request antes del handshake recibe `-32600` | RF-206, RF-207 |
| M-03 | `tools/list` devuelve todas las tools en orden, con nombre válido e `inputSchema` de tipo objeto | RF-208 |
| M-04 | `tools/call` exitoso entrega `arguments` a la tool y devuelve contenido de texto con `isError: false` | RF-209 |
| M-05 | Un error de tool llega como `isError: true` con el mensaje público; un `panic` produce `-32603` y el servidor sigue | RF-209, RF-210 |
| M-06 | Línea ilegible → `-32700`; mensaje inválido → `-32600`; método desconocido → `-32601`; parámetros malos → `-32602`; el proceso sigue | RF-206, RF-207 |
| M-07 | Proceso real por stdio: `initialize` y `tools/call` sobre tuberías; cada línea de `stdout` es un JSON completo | RF-214, RF-215, RF-216, RF-219 |
| M-08 | `notifications/cancelled` corta una tool lenta sin respuesta y el `ping` posterior responde; con `progressToken` llega `notifications/progress` antes del resultado | RF-211, RF-212, RF-217 |
| M-09 | `example/todo-app --mcp` crea, lista y completa una tarea por stdio sin abrir puerto | RF-218, §26.7 |

### Suite MCP sobre HTTP (`/mcp`)

Los casos M-10 a M-15 cubren §10.8 contra un `AxumPlatform` real con la feature
`mcp-http` en `127.0.0.1:0`; M-16 lanza el demo con dos usuarios. No se ejecutan
contra `dispatch` porque el montaje vive en la plataforma (§4.5) y necesitan SSE
y desconexión real de un cliente.

| Caso | Verifica | Requisitos |
|---|---|---|
| M-10 | `initialize` sin sesión responde 200 JSON, crea `Mcp-Session-Id` y negocia versión y capacidades; la respuesta repite `MCP-Protocol-Version`; un segundo `initialize` en la sesión viva da `-32600` | RF-223, RF-225 |
| M-11 | Ciclo de sesión: POST sin cabecera → 400; id inventado → 404; `DELETE` → 204 y el POST siguiente → 404; una sesión sin uso caduca y da 404 | RF-223, RF-229 |
| M-12 | POST y errores de transporte: `Content-Type` no JSON → 415; cuerpo sobre el límite → 413; `Accept` sin JSON ni SSE → 406; arreglo → 400/`-32600`; JSON ilegible → 400/`-32700`; notificación → 202 vacío; método desconocido → 200/`-32601`; `GET` y `PUT` → 405 con `Allow` | RF-222, RF-224 |
| M-13 | SSE con `progressToken`: eventos `message`, progreso antes del resultado, `Cache-Control: no-store` y cierre del flujo; un `progressToken` sin `text/event-stream` → 406 | RF-224, RF-226 |
| M-14 | Cancelación entre POSTs: una tool lenta en una conexión se cancela desde otra y su POST original no entrega mensaje (204 o flujo cerrado); el `ping` de la sesión sigue respondiendo | RF-227, RF-229 |
| M-15 | Entrada: sin token `authorize` → 401 con Problem Details; una petición de más recibe el 429 de `RateLimit`; `Origin` no permitido → 403 y permitido → 200; la tool ve `Session` y el service por `ctx` | RF-228, RF-229, RF-230 |
| M-16 | `example/todo-app --mcp-http`: dos usuarios con JWT inicializan `/mcp` y crean tareas; cada uno solo ve las suyas; sin token → 401; al cerrar la sesión, 404 | RF-231, §26.8 |

### Suite GraphQL (`/graphql`)

Los casos G-01 a G-09 cubren §10.9 contra un `AxumPlatform` real con la feature
`graphql` en `127.0.0.1:0`, salvo G-01 a G-03, que corren además en proceso
contra `SchemaBuilder` y `Schema::execute`. No se ejecutan contra `dispatch` porque el montaje vive
en la plataforma (§4.5). El demo con dos usuarios cierra la suite en G-09.

| Caso | Verifica | Requisitos |
|---|---|---|
| G-01 | `Schema::builder()` construye un esquema con raíces de consulta, mutación y suscripción; un nombre duplicado o `__` falla el `build` nombrando el campo | RF-240, RF-244 |
| G-02 | Consulta con variables, alias, fragmentos y `@skip`/`@include`: `data` trae solo los campos seleccionados y los tipos escalares correctos (`ID`, `Int`, `Float`, `String`, `Boolean`) | RF-235, RF-236 |
| G-03 | Errores: campo desconocido, argumento obligatorio ausente, variable incompatible y profundidad sobre `max_depth` devuelven 200 con `errors[{message, locations, path}]`; un campo no-null que falla anula su ancestro nullable y conserva el resto | RF-235, RF-236, RF-242 |
| G-04 | Introspección: `__schema` publica las tres raíces y los tipos con sus campos; `__type(name:)` resuelve un tipo, `__typename` funciona y un tipo desconocido es `null` | RF-237 |
| G-05 | Transporte: POST sin `Content-Type: application/json` → 415; cuerpo sobre el límite → 413; JSON ilegible → 400; `PUT` → 405 con `Allow: GET, POST`; toda respuesta lleva `Cache-Control: no-store` | RF-234, RF-242 |
| G-06 | GET con `query` ejecuta una consulta y `variables` codificadas; GET con mutación o suscripción → 405 con `Allow: POST`; GET sin `query` con explorer activo sirve el HTML compilado, autocontenido y sin peticiones externas, y con `.explorer(false)` → 404 | RF-234, RF-241 |
| G-07 | Suscripción por SSE: `event: next` con los payloads, comentarios de latido, `event: complete` al cerrar y `Cache-Control: no-store`; sin `Accept: text/event-stream` → 406; al desconectar el cliente la cola se cierra y no queda tarea viva | RF-238 |
| G-08 | Entrada: sin token `authorize` → 401 en el explorer (por defecto), el POST y la suscripción; con `public_explorer(true)` el `GET` sin `query` sirve el HTML sin token y el POST y la suscripción siguen en 401; con token, `ctx.ext::<Session>()` y `ctx.resolve()` ven la identidad y el provider; un `panic` de resolutor responde `errors` con "error interno", deja el servidor vivo y registra el detalle con `tracing` | RF-239, RF-244 |
| G-09 | `example/todo-app --graphql`: dos usuarios con JWT consultan y crean tareas por `/graphql`, cada uno solo ve las suyas, completan una tarea y reciben el cambio por suscripción; el explorer responde en `GET /graphql` sin token porque el demo activa `public_explorer`, y las operaciones siguen exigiendo JWT | RF-233, RF-241, §26.9 |

### Suite OpenAPI (`/api-docs`)

Los casos O-01 a O-06 cubren §10.10 contra un `AxumPlatform` real con la feature
`openapi` en `127.0.0.1:0`. No se ejecutan contra `dispatch` porque el montaje vive
en la plataforma (§4.5). El demo documentado cierra la suite en O-06.

| Caso | Verifica | Requisitos |
|---|---|---|
| O-01 | `GET /api-docs` sirve el HTML compilado, autocontenido y sin peticiones externas, con `Content-Security-Policy` de `default-src 'none'`, `Cache-Control: no-store` y `X-Content-Type-Options: nosniff`; el JSON embebido en `script` coincide con el documento | RF-245, RF-247, RF-251 |
| O-02 | Los alias `GET /docs` y `GET /swagger` sirven el mismo HTML; `GET /api-docs/openapi.json` devuelve `application/json` con el documento validado; los alias no exponen JSON propio | RF-246, RF-250 |
| O-03 | Solo `GET`: un `POST`/`PUT`/`DELETE` responde 405 con `Allow: GET` tanto con la UI activa como con `docs(false)`; una ruta desconocida bajo el prefijo → 404; un cuerpo sobre el límite → 413 | RF-247 |
| O-04 | `authorize` protege la UI y el JSON devolviendo el mismo 401/403 que la app; con `public_docs(true)` la UI y el JSON se sirven sin ejecutar `authorize`; la petición autenticada ve `ctx.ext::<Session>()` | RF-249 |
| O-05 | La validación del documento rechaza versión no `3.x`, título vacío, ruta sin `/`, operación sin respuestas y `operationId` duplicado; el arranque valida en ambos sentidos: una operación documentada sin ruta montada es fatal siempre, una ruta montada sin documentar es fatal con `strict_routes(true)` y solo avisa con `false` | RF-245, RF-248, RF-250 |
| O-06 | El montaje no ocupa una ruta existente: documentar una ruta que la app ya monta o montar la UI sobre una ruta HTTP existente aborta el arranque nombrando la ruta en conflicto | RF-246, RF-250 |

### Suite de archivos estáticos (`rdd-static`)

Los casos S-01 a S-07 cubren §10.11 contra un `AxumPlatform` real con la feature
`static-files` en `127.0.0.1:0`, sobre un directorio temporal por prueba; S-08
lanza el demo con `--static`. No se ejecutan contra `dispatch` porque el montaje
vive en la plataforma (§4.5) y no modifican archivos del repositorio.

| Caso | Verifica | Requisitos |
|---|---|---|
| S-01 | `GET /site/` sirve `index.html` con `text/html; charset=utf-8`, `no-cache` y `nosniff`; con un montaje en `/`, las rutas literales del núcleo (`/health`, `/tasks`) siguen ganando al subárbol | RF-256, RF-257, RF-259 |
| S-02 | Un asset bajo `/assets` sale con el MIME por extensión, `public, max-age=31536000, immutable` y ETag; `HEAD` devuelve las mismas cabeceras, la longitud real y ningún byte de cuerpo | RF-256, RF-259 |
| S-03 | Repetir el `GET` con `If-None-Match` igual al ETag responde 304 sin cuerpo, conservando `ETag`, `Cache-Control` y `nosniff` | RF-256 |
| S-04 | `..`, `%2e%2e`, barras invertidas y `/.env` no salen de la raíz ni se sirven; con `dotfiles(true)` el archivo oculto sí se sirve | RF-258 |
| S-05 | Con `spa(true)`, una ruta sin extensión y `Accept: text/html` devuelve el índice; una ruta con extensión o sin `Accept: text/html` recibe 404 | RF-259 |
| S-06 | `POST` al montaje responde 405 con `Allow: GET, HEAD`; una ruta inexistente responde el 404 canónico en Problem Details sin repetir la cadena global | RF-256, RP-033 |
| S-07 | `authorize` corre después de los globales: un rechazo produce 401/403 y no toca el disco; un montaje que choca con `/health`, otro montaje solapado o una configuración inválida impiden arrancar nombrando el prefijo | RF-255, RF-257, RF-260 |
| S-08 | `example/todo-app --static` sirve `client/` en `/site`: la página, el CSS con su MIME, un `HEAD` de `app.js` y un 404 en Problem Details | RF-256, RF-259, §26.11 |

### Suite de trabajos en segundo plano (`rdd-jobs`)

Los casos J-01 a J-06 corren en proceso contra `InMemoryQueue` y congelan el
reloj con `tokio::time::pause`; J-07 usa un archivo SQLite temporal y dos colas
sobre la misma base; J-08 lanza el demo con `--worker`. No añaden casos C porque
la cola no es una entrada HTTP (§4.5).

| Caso | Verifica | Requisitos |
|---|---|---|
| J-01 | `enqueue` devuelve un `JobId`, el worker registrado por `KIND` recibe el payload y `complete` deja el trabajo terminal; un `KIND` sin handler termina en `dead` con el error y el worker sigue | RF-261, RF-262, RF-264, RF-265 |
| J-02 | Un handler que falla dos veces y acierta a la tercera produce tres intentos y dos esperas con `run_at = base × 2^(attempt-1)`; el reloj congelado confirma que no se reserva antes de tiempo | RF-263, RF-264 |
| J-03 | Un handler que siempre falla llega a `dead` al agotar `max_attempts`; `dead_letters` lo lista con el último error y `requeue` lo devuelve a `pending` con `attempt` reiniciado y permite completarlo | RF-264 |
| J-04 | Reservar sin `complete`, avanzar el reloj más allá del lease y volver a reservar entrega el mismo trabajo con `attempt` incrementado; `complete` repetido no falla y el trabajo no se vuelve a entregar | RF-263 |
| J-05 | Con `concurrency(1)` y una señal de apagado, el worker deja de reservar, el trabajo en curso termina dentro de `shutdown_grace` y uno no terminado vuelve a ser elegible al vencer su lease; `run` devuelve `Ok` | RF-265 |
| J-06 | Dos `enqueue` con la misma `idempotency_key` devuelven el mismo `JobId` y solo hay un trabajo; con N trabajos distintos y `concurrency(4)` cada uno se completa una vez y no se pierde ninguno | RF-262, RF-265 |
| J-07 | `SqliteQueue::connect` con la migración aplicada persiste el trabajo y lo recupera tras reconectar; dos colas sobre el mismo archivo reservan trabajos distintos en paralelo; una clave repetida choca en el índice único; sin la tabla, `connect` falla al arrancar nombrando la migración | RF-262, RF-263, RF-266 |
| J-08 | `example/todo-app --worker`: `PUT /tasks/:id/complete` responde 202 con el `JobId` y la tarea queda completada por el worker; repetir la petición con la misma clave no duplica el trabajo; un usuario no completa la tarea de otro; sin `--worker` la ruta sigue siendo síncrona | RF-264, RF-265, RF-268, §26.12 |

### Suite de subida de archivos (`rdd-upload`)

Los casos U-01 a U-06 corren en proceso y sin red: usan `MemoryStorage` y los
vectores de firma publicados por cada proveedor con credenciales, fechas y
región fijas, de modo que la firma es determinista. U-07 solo se ejecuta si
existe `RDD_TEST_S3_URL`, `RDD_TEST_AZURE_URL` o `RDD_TEST_GCS_URL` contra
MinIO, Azurite o `fake-gcs-server` y el bucket o contenedor ya creado; se salta
por defecto, igual que la suite de adaptadores (RF-181), porque CI no tiene
credenciales de nube. U-08 lanza el demo. No añaden casos C: el storage no es
una entrada HTTP (§4.5).

| Caso | Verifica | Requisitos |
|---|---|---|
| U-01 | `MemoryStorage`: `put` devuelve metadata y sobrescribe, `get` devuelve una copia con el `content_type` y la metadata, `head` coincide con `get`, `delete` es idempotente y dos tareas concurrentes no corrompen el mapa; `with_max_bytes` rechaza el cuerpo grande antes de guardarlo | RF-269, RF-271 |
| U-02 | `ObjectKey::parse` acepta claves anidadas seguras y rechaza vacías, `/` inicial, `..`, `.`, `//`, `\`, controles y más de 1024 bytes; una clave con espacios y acentos se codifica por segmento conservando `/` | RF-270 |
| U-03 | S3: el vector de SigV4 de la documentación de AWS reproduce la firma byte a byte con fecha y credenciales fijas; el token de sesión entra como `x-amz-security-token`; `endpoint` fuerza path-style y sin él se usa virtual-host; 404 se traduce a `None` | RF-272 |
| U-04 | Azure: el vector de `SharedKey` de la documentación reproduce la firma con `x-ms-date` y `x-ms-version` fijos; `put` lleva `x-ms-blob-type: BlockBlob`; el endpoint con `{account}` y el de Azurite generan la ruta esperada; 404 se traduce a `None`/`Ok` | RF-273 |
| U-05 | GCS: el vector V4 reproduce `GOOG4-HMAC-SHA256` con ámbito `{fecha}/auto/storage/goog4_request` y las cabeceras `x-goog-*`; la ruta es `/{bucket}/{key}` y el endpoint alternativo cambia el `host` firmado | RF-274 |
| U-06 | Precedencia constructor > entorno > defecto: un valor del constructor pisa la variable, una variable ausente con defecto no secreto usa el defecto y una variable secreta ausente falla nombrando la variable; `Secret` no muestra el valor en `Debug`; un endpoint `ftp://` se rechaza y `http://` solo se acepta de forma explícita | RF-275 |
| U-07 | Round-trip contra emulador cuando `RDD_TEST_<PROVEEDOR>_URL` está definido: `put`, `head`, `get`, `delete` y `get` posterior devuelve `None`; sin la variable el caso se salta sin fallar | RF-272, RF-273, RF-274 |
| U-08 | `example/todo-app --upload` con `UPLOAD_DRIVER=memory`: `POST /files` responde 201 con el id y conserva el tamaño y el tipo, `GET /files/:id` devuelve la metadata y `DELETE` responde 204 seguido de 404; el usuario B no lee ni borra el archivo de A; un cuerpo mayor que `UPLOAD_MAX_BYTES` responde 413; sin `--upload` las rutas no existen | RF-271, RF-275, RF-277, §26.13 |

### Suite de captura de errores (`rdd-catch`)

Los casos K-01 a K-06 y K-08 corren en proceso y sin red: usan `MemoryCatchStore`
y un servidor HTTP local para el webhook. K-07 solo se ejecuta si existe
`REDIS_URL` y se salta por defecto, igual que la suite de adaptadores (RF-181).
K-11 ejercita `SqlCatchStore` sobre el `MemoryBackend` del núcleo, sin driver.
K-09 y K-10 montan el dashboard con `rdd-axum` y lanzan el demo con SQLite; no
añaden casos C: el montaje vive en la plataforma (§4.5, RP-034).

| Caso | Verifica | Requisitos |
|---|---|---|
| K-01 | `Dsn::parse` acepta host, puerto, ruta y proyecto, rechaza un DSN mal formado y un `http://` remoto, y ni `Debug` ni el error repiten la clave; `CatchConfig` aplica constructor > entorno > defecto y `sample_rate` se acota a `[0, 1]` | RF-279, RF-280 |
| K-02 | El scope acumula usuario, tags, `extra`, petición y breadcrumbs; `in_scope` aísla dos tareas concurrentes; los tags se combinan evento > scope > configuración y el anillo respeta `max_breadcrumbs` | RF-281 |
| K-03 | `capture` devuelve un id, el evento llega al store sin bloquear, el stack marca `in_app` las tramas de la app y la huella es estable para el mismo error y distinta para otro; `authorization`/`cookie` quedan redactadas | RF-282, RF-283 |
| K-04 | Sin `init`, `rdd::catch` es un no-op con `EventId::nil()` y no entra en pánico; `sample_rate = 0` descarta y `1` conserva; un transporte que falla no propaga el error al llamador | RF-282 |
| K-05 | El gancho de pánicos captura un evento `Fatal` con mensaje y stack, respeta el gancho anterior e instalarlo dos veces no duplica el evento | RF-284 |
| K-06 | `MemoryCatchStore`: `append` respeta el tope, `query` filtra por rango, nivel, entorno, release, tag y texto, ordena descendente y pagina; `get` devuelve el evento; `prune` borra por fecha y devuelve el conteo; dos tareas concurrentes no corrompen el store | RF-285 |
| K-07 | Con `REDIS_URL`: `RedisCatchStore` guarda, consulta con filtros, lee y escribe ajustes y poda; un `RedisClient` compartido sirve a dos stores; sin la variable el caso se salta | RF-286 |
| K-08 | El webhook recibe el `POST` con `x-rdd-catch-event` y una firma HMAC verificable, el plazo de 5 s corta al servidor lento sin afectar a la captura y `PUT` con secreto vacío conserva el anterior sin devolverlo en `GET` | RF-287 |
| K-09 | `/rdd-catch` sin `authorize` responde 401 en Problem Details; con autorización sirve el HTML y las rutas de la API con las formas de §10.14; el HTML no tiene `src`/`href` externos ni `eval`; una ruta desconocida da 404, un método incorrecto 405 con `Allow` y un cuerpo mayor al límite 413; la ingesta acepta la clave correcta y rechaza la incorrecta o un proyecto ajeno | RF-288, RF-289, RP-034 |
| K-10 | `example/todo-app --catch` captura el fallo de `POST /catch-demo/fail`, el dashboard autenticado lista la incidencia y su detalle, el webhook configurado recibe el evento, los eventos sobreviven a un reinicio del binario y sin `--catch` las rutas no existen; sin `REDIS_URL` el store es SQL sobre SQLite y con él Redis | RF-290, RF-291, RF-292, §26.14 |
| K-11 | `SqlCatchStore` sobre `MemoryBackend`: `append` respeta el tope, `query` filtra, ordena y pagina, `get` devuelve el evento, `prune` borra por fecha y cuenta, `settings`/`set_settings` persisten y una fila con `payload` ilegible se omite sin fallar la consulta | RF-292 |

### Suite de rendimiento (`rdd-bench`)

El arnés `rdd-bench` no es una prueba de corrección: mide un binario `--release` en
un puerto efímero y publica un informe reproducible. La tabla fija la metodología
para que dos ejecuciones en la misma máquina sean comparables.

| Aspecto | Regla |
|---|---|
| Plataforma | `AxumPlatform` real, puerto `127.0.0.1:0`, sin `dispatch` en proceso |
| Cliente HTTP | `hyper` con keep-alive HTTP/1.1 y conexiones reutilizadas; cuerpo de respuesta consumido |
| Cliente WebSocket | `tokio-tungstenite` contra `/ws/echo`; eco de ida y vuelta por muestra |
| Ventana | Calentamiento fijo + ventana medida fija; la duración y la concurrencia se registran en el informe |
| Percentiles | p50/p95/p99 por rango más cercano sobre las muestras de la ventana |
| Salida | `docs/assets/benchmarks.json` con entorno (`os`, `arch`, `cpu`, `rustc`, `profile`), tasas, latencias y `errors`; `errors` debe ser 0 |
| Página | `docs/benchmark.html` embebe el mismo informe en `<script id="bench-data" type="application/json">` mediante `scripts/build-benchmark-page.mjs` |

| ID | Requisito |
|---|---|
| RF-253 | El arnés `rdd-bench` DEBE medir HTTP y WebSocket contra un `AxumPlatform` real en un puerto efímero, calcular p50/p95/p99 por rango más cercano y emitir un JSON con el entorno, las tasas y el conteo de errores; una ejecución con errores distintos de 0 falla. |
| RF-254 | El informe DEBE publicarse en `docs/assets/benchmarks.json` y la página `docs/benchmark.html` DEBE embeberlo de forma idempotente con los colores y el chrome de la temática, sin peticiones externas ni datos inventados. |

---

## 21. Fases, entregables y criterios de aceptación

### Fase 0.1 — Núcleo HTTP

**Entrega:** `rdd`, `rdd-macros`, `rdd-cli` (`new`, `g module`, `run`).

- [x] `#[rdd::main]`, `App`, `Module`, `module!`
- [x] Crates `rdd-core` + `rdd` (fachada) + `rdd-macros`; RA-011 verificada localmente (el núcleo no arrastra `axum` ni `hyper`); la verificación en CI queda en los criterios transversales
- [x] `HttpApp`, `RouteDef`, `Request`/`Response`, trait `Platform`, `HttpApp::dispatch` (§4.4)
- [x] `rdd-axum` como plataforma por defecto, con `AxumPlatform::layer`
- [x] `rdd-platform-tests` con los casos C-02 a C-08 y C-11 a C-12 (el resto llega con la fase 0.3)
- [x] `#[controller]` y los cinco verbos, con la expansión de §8.5
- [x] Extractores `Json`, `Path`, `Query`
- [x] `Error` y respuestas Problem Details (§10.3)
- [x] Apagado ordenado (RF-013), `/health` (RF-016), límite de cuerpo (RF-017), normalización de barra (RF-018)
- [x] Diagnósticos RDD0301–RDD0305
- [x] `rdd new`, `rdd g module`, `rdd migrate` y `rdd run` con el árbol de §5 (RF-001 a RF-007, RF-140, RF-141, RF-143, RF-188 a RF-190)
- [x] Ningún `.rs` generado vacío ni solo cabecera: `src/generated/mod.rs` lleva snippet documental (RF-004, §26 no cambia esto)
- [x] `migrations/0001_tasks.sql` generado, y `.gitkeep` solo con `--no-example` (RF-003, RF-192)

**Aceptación:** un proyecto creado con `rdd new` compila sin cambios (RF-143), responde en `/health` y devuelve 404 y 405 en formato Problem Details; un test de integración recorre todos los códigos de §10.3; `AxumPlatform` y `dispatch` pasan la suite de conformidad disponible en esta fase.

### Fase 0.2 — Dominio, DI y persistencia

**Entrega:** `#[aggregate]`, `#[service]`, puerto `DbAdapter`, `Repo<T>`, `Persist`, `MemoryBackend`, `rdd-db-tests`, `rdd-sqlite`, `rdd-postgres`, `rdd-mysql`.

- [ ] Puerto `DbAdapter` + `Value` + `Row` neutros en `rdd-core`, sin ningún driver (RA-014, RF-185)
- [ ] `Persist` (§12.2): trait del **aggregate** (`TABLE`, `COLUMNS`, `to_values`, `from_row`), lo implementa `#[aggregate]`. Un boceto previo lo definió como repositorio CRUD síncrono con backends MySQL y MongoDB, y otro como `from_row(&PgRow)`; ambos se retiraron: el primero contradecía §12.1 (async) y el segundo ataba el puerto a PostgreSQL.
- [ ] `MemoryBackend` en el núcleo (§12.1, RF-015, RF-110)
- [ ] `rdd-sqlite`, `rdd-postgres` y `rdd-mysql` sobre `sqlx`, elección por esquema de URL al arrancar (RF-111, ⚠️ V11)
- [ ] La fachada puebla el registro: `declare` para los seis esquemas e `install` para los compilados, y una feature por motor (RF-191, §12.6)
- [ ] `rdd-db-tests`: suite de conformidad obligatoria (RF-180 a RF-182, RA-016)
- [ ] `#[aggregate]` macro — expansión mínima por ahora (expande `item` tal cual); expansión completa planificada para 0.2.1
- [ ] `#[service]` macro — expansión mínima por ahora (expande `item` tal cual); expansión completa planificada para 0.2.1
- [ ] `Repo<T>` con los seis métodos (§12.1) sobre el puerto, verificado en memoria, PostgreSQL y MySQL
- [ ] Conversión de errores por adaptador (RF-042)
- [ ] `TestApp` (RF-160, RF-161)
- [ ] Diagnósticos RDD0101, RDD0102, RDD0201
- [ ] El scaffold del CLI implementa el puerto del dominio en `infrastructure/`, no un `Vec` en memoria (§14.2)

**Aceptación:** `todo-app-ddd` (§25) pasa el test de §20 con backend en memoria **y** contra PostgreSQL real: crear una tarea por HTTP, verla con `psql`, reiniciar la app y comprobar que sigue ahí. `rdd-mysql` pasa `rdd-db-tests` contra un MySQL/MariaDB real.

### Fase 0.3 — Middlewares y paquetes

**Entrega:** sistema de middlewares, `rdd-cors`, `rdd-logger`, `rdd g middleware`, `rdd add`.

- [ ] Trait `Middleware`, `fn_middleware` y `AxumPlatform::layer()` para capas Tower (§11.2, RF-089)
- [ ] Registro global, de módulo, de controller y de ruta, con el orden de §11.3 verificado por tests
- [ ] Fallback cubierto por middlewares globales (RF-081)
- [ ] `Ext<T>` y `req.resolve::<T>()`
- [x] `rdd-cors` con RF-090 a RF-099 (implementación propia, sin Tower)
- [ ] `rdd-logger` con RF-100 a RF-104
- [ ] Diagnóstico RDD0401
- [x] Demo `example/todo-app` (§26): JWT y roles a nivel de aplicación, CORS primero y `RateLimit` por identidad, SQLite, miembro del workspace (RF-193)

**Aceptación:** test que demuestra que un preflight `OPTIONS` recibe cabeceras CORS correctas sin pasar por un middleware de autenticación que rechaza todo; test de orden de ejecución con tres middlewares anidados; test de que `request_id` aparece en la respuesta y en el log. El demo de §26 pasa sus ocho comprobaciones de §26.6 y la puerta de RF-193 (`cargo test --workspace`, clippy y fmt).

### Fase 0.4 — Prisma

**Entrega:** `rdd-prisma`, `rdd db *`, `rdd doctor`, `rdd check`.

- [ ] Parser del subconjunto de §13.4 con errores localizados
- [ ] Generador determinista de `src/generated/` (RF-133)
- [ ] Mapeo de tipos de §13.5
- [ ] Tratamiento de las trampas de §13.8 (`@updatedAt`, ids generados por la app)
- [ ] `rdd db migrate dev|deploy|status|reset` envolviendo la CLI de Prisma fijada
- [ ] `rdd db check` (§13.7)
- [ ] `rdd check` con RA-001 a RA-006
- [ ] Verificación de las dependencias marcadas ⚠️ (§22)

**Aceptación:** partiendo de un `schema.prisma` limpio, `rdd db migrate dev --name init && rdd db generate && rdd run` deja la API funcionando contra PostgreSQL; ejecutar `rdd db generate` dos veces produce archivos idénticos byte a byte; un `schema.prisma` con una construcción no soportada falla con archivo, línea y columna.

### Fase 0.5 — Segunda plataforma

**Entrega:** `rdd-hyper`.

- [ ] `HyperPlatform` implementando `Platform`, apoyada en `HttpApp::dispatch` o en su propio enrutado
- [ ] Apagado ordenado con drenaje (RP-009), límite de cuerpo (RP-006) y normalización de barra (RP-008)
- [ ] Suite de conformidad completa (C-01 a C-12) pasando en `rdd-axum`, `rdd-hyper` y `dispatch`. C-13 a C-16 llegan con la fase 0.8 y solo aplican a `rdd-axum` (RP-027); `rdd-hyper` puede declarar `supports_upgrades() == false`.
- [ ] Medición de sobrecarga de la conversión de tipos y comparación entre plataformas (⚠️ V10)
- [ ] Ajuste de la interfaz `Platform` si la segunda plataforma revela que copiaba la forma de Axum (cualquier ajuste se registra como cambio de este documento)

**Aceptación:** `todo-app-ddd` arranca con `run()` (Axum) y con `run_on(HyperPlatform::new(), ...)` **sin cambiar una sola línea de código de aplicación**, y ambos pasan los mismos tests de integración.

### Fase 0.6 — Adaptadores adicionales

**Entrega:** `rdd-mongodb`, `rdd-redis`, `rdd-mssql`.

- [ ] `rdd-mongodb` con el driver oficial `mongodb` 3.x: documento completo por `_id`, `replaceOne` con upsert (⚠️ V14)
- [ ] `rdd-redis` como adaptador KV **y** como caché/sesiones/TTL en `infrastructure/cache/` (ADR-17, RF-183, RF-184, ⚠️ V13)
- [ ] `rdd-mssql` con `tiberius-ng` + `bb8` + `tokio-util` compat, `MERGE` para upsert y corchetes en identificadores (ADR-18, ⚠️ V12)
- [ ] Los tres pasan `rdd-db-tests` contra servidores reales (RA-016); SQL Server y MongoDB en Docker
- [ ] Variantes de `Value` no soportadas declaradas por adaptador (RF-182)
- [ ] `rdd-core` y los adaptadores de 0.2 siguen compilando sin cambios: si hay que tocarlos, el puerto estaba mal (RF-185)

**Aceptación:** `todo-app-ddd` arranca contra MongoDB, Redis y SQL Server cambiando solo `DATABASE_URL`, y pasa los mismos tests de integración. Ningún service ni controller cambia.

### Fase 0.7 — Servidor MCP (`rdd-mcp`, stdio)

**Entrega:** crate `rdd-mcp` con JSON-RPC 2.0, tools tipadas, cancelación y
progreso, transporte stdio, feature `mcp` de la fachada, suite M-01 a M-09 y el
modo `--mcp` del demo de §26.

- [ ] `McpServer`, `Tool`, `ToolContext` y `CallToolResult` con `inputSchema`
      explícito; sin `schemars` (RF-208, ⚠️ V18)
- [ ] JSON-RPC 2.0 con los códigos `-32700/-32600/-32601/-32602/-32603` e `id`
      exacto (RF-207)
- [ ] `initialize` con negociación de versión y capacidades, `ping`, `tools/list`,
      `tools/call` y `notifications/initialized` (RF-205, RF-206, RF-208, RF-209)
- [ ] Errores de tool como `isError`, `panic` aislado y `Error::Internal` sin
      detalle (RF-209, RF-210)
- [ ] `notifications/progress` ligado a `_meta.progressToken` y
      `notifications/cancelled` que corta la petición en vuelo (RF-211, RF-212)
- [ ] `serve_stdio` y `serve_io` con framing por línea, escritor único, EOF y
      límite de 64 tools en vuelo (RF-214 a RF-219)
- [ ] Casos M-01 a M-08 en `crates/rdd-mcp/tests/mcp.rs` sobre `serve_io`
      (RF-220); M-07 lanza el binario real (RF-221)
- [ ] Feature `mcp` de la fachada; sin ella todo compila igual (§12.6)
- [ ] Demo de §26.7: tools `create_task`, `list_tasks` y `complete_task` en
      `modules/tasks/presentation/task_tools.rs`, modo `todo-app --mcp` y M-09
- [ ] RA-018 verificada con `cargo tree -p rdd-mcp` (sin plataformas, Tower ni
      drivers)

**Aceptación:** un cliente MCP local arranca `todo-app --mcp`, recibe
`initialize`, lista tres tools, crea una tarea con `tools/call` y la ve con
`list_tasks`; la cancelación de una tool lenta no deja respuesta y el `ping`
siguiente contesta; al cerrar `stdin` el proceso sale con éxito; `stdout` solo
contiene líneas JSON-RPC y ningún log; `cargo tree -p rdd-mcp` cumple RA-018.

### Fase 0.8 — Tiempo real (`rdd-socket`)

**Entrega:** puerto de actualización en `rdd-core`, transporte WS en `rdd-axum`, crate `rdd-socket` y casos C-13 a C-16.

- [x] `SocketMessage`, `SocketConnection`, `SocketContext`, `SocketHandler`, `UpgradeDef` y `Negotiation` en `rdd-core::socket` (RF-194, RF-195, RF-197)
- [x] `App::socket`, `HttpApp::upgrades`, `HttpApp::negotiate` con la cadena global y `authorize` antes del 101 (RF-198, RP-024)
- [x] `Limits` con `socket_message_limit_bytes` y `socket_outbound_queue`; cierres 1009 y 1013 (RF-196, RF-199)
- [x] `Platform::supports_upgrades` y 501 en `dispatch` y en plataformas sin transporte (RP-023, RP-027)
- [x] `rdd-axum` con la feature `ws`: `WebSocketUpgrade` ↔ `Box<dyn SocketConnection>`, ping/pong y 1001 al apagar (RP-025, RP-026, ⚠️ V16)
- [x] `rdd-socket`: `Hub`, `Subscription`, `Payload` y presencia (RF-200 a RF-204, RA-017)
- [x] Casos C-13 a C-16 en `rdd-platform-tests` con cliente WS (⚠️ V17)
- [x] V17 medido en `release` con 1000 conexiones reales y 500 mensajes a 100 msg/s: 100 % de entrega, 0 cierres 1013 y presencia de 1000; latencias p50≈90 ms, p99≈340 ms (peor corrida: máx 720 ms) con servidor y clientes en el mismo proceso. Se mantienen `socket_outbound_queue=64` y `DEFAULT_RING=64` (`crates/rdd-platform-tests/tests/carga.rs`, `--ignored`)
- [x] Demo: `example/todo-app` publica los eventos de tareas en `/ws/tasks` (crear, completar, borrar) sin tocar los controllers REST
- [x] Feature `socket` de la fachada (activa `rdd-socket` y `rdd-axum/ws`); sin ella, la app compila y se comporta igual (§12.6)

**Aceptación:** dos clientes conectados a `/ws/tasks` reciben el mismo evento cuando cualquiera crea una tarea por REST; un handshake sin token recibe 401 en Problem Details y **no** 101; al apagar la app los clientes reciben 1001; C-13 a C-16 pasan en `rdd-axum`; `cargo tree -p rdd-core` sigue sin `axum`, `hyper` ni `tokio-tungstenite` y `cargo tree -p rdd-socket` no arrastra plataformas (RA-017).

### Fase 0.9 — MCP sobre Streamable HTTP (`/mcp`)

**Entrega:** `McpHttp` neutral en `rdd-mcp`, `HttpApp::prepare` en el núcleo,
montaje `/mcp` en `rdd-axum` con la feature `mcp-http`, tools con identidad por
petición y casos M-10 a M-16.

- [x] `Prepared` y `HttpApp::prepare`; `negotiate` pasa a apoyarse en ellos sin
      cambiar el handshake de §10.4 (RP-028)
- [x] `McpHttp`, `McpHttpConfig`, `McpHttpResponse` y `SseStream` en `rdd-mcp`:
      sesiones, versiones, JSON/SSE, cancelación entre POSTs y `authorize`
      (RF-223 a RF-229)
- [x] `ToolContext::ext` y `serve_stdio_with`/`serve_io_with`; el demo deja de
      fijar el dueño en la tool (RF-228, ADR-25)
- [x] `AxumPlatform::mcp` y la feature `mcp-http`: cuerpo con límite, `prepare`,
      choque de rutas al arrancar y SSE con `Body::from_stream` (RF-222, RP-029,
      ⚠️ V20)
- [x] Feature `mcp-http` de la fachada (`mcp` + `axum/mcp-http`, RA-020)
- [x] Demo `--mcp-http` con JWT, `authorize` y tools por sesión (RF-231, §26.8)
- [x] Casos M-10 a M-15 en `crates/rdd-axum/tests/mcp_http.rs` y M-16 en
      `example/todo-app/tests/mcp_http.rs` (RF-232)
- [x] RA-018/RA-020 verificadas: `cargo tree -p rdd-mcp` sin plataformas y
      `cargo tree -p rdd-hyper` sin `rdd-mcp`

**Aceptación:** dos usuarios obtienen su JWT por REST, cada uno inicializa
`/mcp`, crea y lista tareas sin ver las del otro; sin token la entrada responde
401 y un `Origin` no permitido 403; una tool con `progressToken` entrega el
progreso por SSE antes del resultado; cancelar una tool desde otra conexión no
deja respuesta y la sesión sigue contestando `ping`; `DELETE` invalida la sesión
(404 después); una petición de navegador al método `GET` recibe 405; `cargo tree
-p rdd-mcp` sigue cumpliendo RA-018 y `rdd-hyper` no arrastra `rdd-mcp` (RA-020).

### Fase 0.10 — GraphQL (`/graphql`)

**Entrega:** crate `rdd-graphql` (motor, macros y explorer), montaje `/graphql`
en `rdd-axum` con la feature `graphql`, demo `--graphql` y casos G-01 a G-09.

- [ ] `rdd-graphql`: lexer, parser del documento, validación, ejecución e
      introspección sobre `serde_json` (RF-235 a RF-237, ADR-26)
- [ ] `Schema`, `SchemaBuilder`, `GraphqlContext`, `GraphqlRequest`,
      `GraphqlStream` y formato de `errors` con `locations`/`path`; validación
      del esquema al construir (RF-236, RF-239, RF-244)
- [ ] Macros `GraphqlObject`, `GraphqlInput` y `graphql_object` con
      `name`/`skip`, doc comment como descripción y RDD0501/RDD0502 (RF-240)
- [ ] `GraphqlHttp`, `GraphqlHttpConfig`, `GraphqlHttpResponse` y `SseStream`;
      SSE `graphql-sse` con `next`/`complete`, latido y cancelación (RF-234,
      RF-238, RF-242)
- [ ] Explorer embebido con `include_str!`, CSP sin excepciones externas y
      `.explorer(bool)` (RF-241, ADR-29)
- [ ] `AxumPlatform::graphql`, feature `graphql`: cuerpo con límite, `prepare`,
      choque de rutas y `Body::from_stream` (RF-233, RP-030, RP-031, ⚠️ V22)
- [ ] Feature `graphql` de la fachada (`rdd-graphql` + `axum/graphql`, RF-243)
- [ ] Demo `--graphql`: esquema sobre los casos de uso, guardián JWT, suscripción
      sobre `TaskFeed` filtrada por dueño y explorer (§26.9)
- [ ] Casos G-01 a G-03 en `rdd-graphql`, G-04 a G-08 en
      `crates/rdd-axum/tests/graphql.rs` y G-09 en
      `example/todo-app/tests/graphql.rs` (RF-233 a RF-244)
- [ ] RA-021 verificada: `cargo tree -p rdd-graphql` sin plataformas y
      `cargo tree -p rdd-hyper` sin `rdd-graphql`

**Aceptación:** dos usuarios obtienen su JWT por REST y consultan, crean y
completan tareas por `/graphql` sin ver las del otro; sin token la entrada, el
explorer y la suscripción responden 401; `GET /graphql` sirve un explorer que
funciona sin red; una suscripción entrega el cambio por SSE y se corta al
desconectar el cliente; un campo desconocido devuelve 200 con `errors` y
`locations`/`path`; `cargo tree -p rdd-graphql` cumple RA-021 y `rdd-hyper` no
arrastra `rdd-graphql`.

### Fase 0.11 — Explorer profesional (`/graphql`)

**Entrega:** explorer Vue 3 + TypeScript + Tailwind + shadcn-vue + CodeMirror
compilado a un único `explorer.html` inline, `public_explorer` en
`GraphqlHttpConfig` y demo con el documento del explorer público.

- [ ] `crates/rdd-graphql/explorer`: app Vue 3 con TS estricto, Tailwind y
      componentes shadcn-vue; layout tipo Apollo Sandbox —barra con endpoint y
      ejecutar, árbol de esquema/documentación, editor, pestañas de variables y
      cabeceras, respuesta y SSE— con historial local (RF-241, ADR-29)
- [ ] Sistema de diseño «oxide forge» con tema oscuro por defecto y variante
      clara, accesibilidad y atajo Cmd/Ctrl+Enter (RF-241)
- [ ] Editor CodeMirror 6 con resaltado y autocompletado GraphQL alimentado por
      `__schema`, Tab para indentar y aceptar la sugerencia activa (RF-237,
      RF-241)
- [ ] Build reproducible (`npm ci && npm run build`) que emite
      `crates/rdd-graphql/src/explorer.html` con JS/CSS inline, sin recursos
      externos y sin `eval` (RF-241, ⚠️ V24)
- [ ] `GraphqlHttpConfig::public_explorer(bool)`, por defecto `false`;
      `authorize` queda exento solo para el documento del explorer (RF-239,
      RF-242)
- [ ] Demo `--graphql` activa `public_explorer(true)`; las operaciones siguen
      exigiendo el JWT de `require_session` (§26.9)
- [ ] Demo `--explorer-token` imprime un Bearer de preview desde
      `config/explorer_config.rs`, con `EXPLORER_USER_ID` y `EXPLORER_EMAIL`
      (§26.9)
- [ ] G-06, G-08 y G-09 actualizados: HTML único, CSP intacta y
      `explorer(false)` en 404 (RF-241)
- [ ] Docs regenerados y `specVersion` a `0.10.4-draft`

**Aceptación:** abrir `GET /graphql` en un navegador sin token muestra el
explorer y permite ejecutar operaciones tras pegar el Bearer; el editor
autocompleta el esquema; variables, cabeceras, respuesta y suscripción SSE
funcionan en el navegador; el HTML es un solo archivo sin peticiones externas
con la CSP sin cambios; el build es reproducible desde
`crates/rdd-graphql/explorer`.

### Fase 0.12 — Documentación OpenAPI y benchmarks (`/api-docs`)

**Entrega:** crate `rdd-openapi` (modelo, builder, validación, HTTP y UI),
montaje `/api-docs` en `rdd-axum` con la feature `openapi`, arnés `rdd-bench`
con el informe y la página de benchmark, demo `--openapi` y casos O-01 a O-06.

- [ ] `rdd-openapi`: modelo OpenAPI 3.1 (`OpenApi`, `Info`, `Server`, `Tag`,
      `PathItem`, `Operation`, `Parameter`, `RequestBody`, `MediaType`,
      `ApiResponse`, `Components`), `OpenApiBuilder`, `Operation` y
      `OpenApi::validate` (RF-245)
- [ ] `OpenApi::check_routes` con normalización `{id}`→`:id`; documentado sin
      montar siempre fatal, montado sin documentar fatal con `strict_routes`
      (RF-248, ADR-30)
- [ ] `OpenApiHttp`, `OpenApiHttpConfig`, `OpenApiHttpResponse`: UI en
      `path`, alias `/docs` y `/swagger`, `path/openapi.json`, solo `GET`,
      `docs(bool)`, `public_docs(bool)`, `authorize` y límite de cuerpo
      (RF-246, RF-247, RF-249, RF-250)
- [ ] UI Vue 3 + TypeScript estricto + Tailwind + shadcn-vue con el tema
      «oxide forge», operaciones agrupadas por tag, parámetros, cuerpos,
      respuestas, cURL y *Try it* del mismo origen con `Authorization`
      (RF-251, ⚠️ V25)
- [ ] Build reproducible (`npm ci && npm run build`) a
      `crates/rdd-openapi/src/api-docs.html` con JS/CSS inline, sin recursos
      externos ni `eval`, y CSP `default-src 'none'` (RF-251, ADR-30)
- [ ] `AxumPlatform::openapi` y validación de choques al arrancar; feature
      `openapi` de la fachada con re-export `rdd::openapi` (RF-246, RF-252,
      RA-022)
- [ ] `rdd-bench`: arnés HTTP con keep-alive y eco WebSocket contra
      `AxumPlatform` en puerto efímero; p50/p95/p99 por rango más cercano,
      entorno, tasas y `errors` en un JSON (RF-253, ⚠️ V26)
- [ ] `docs/assets/benchmarks.json` generado sin errores y
      `docs/benchmark.html` con KPIs, gráficos por tema y tablas; página
      registrada en nav, buscador, portada, sitemap y `llms.txt` (RF-254)
- [ ] Demo `--openapi`: documento de las diez rutas con esquemas, montaje con
      `openapi_config` y UI servida en `/api-docs`; acumulación de argumentos
      `--mcp-http`, `--graphql` y `--openapi` (§26.9, §26.10)
- [ ] Casos O-01 a O-06 en `crates/rdd/tests/openapi.rs`; el documento del demo
      se valida con una prueba unitaria en `example/todo-app/src/openapi/mod.rs`
      (RF-245 a RF-252)
- [ ] RA-022 verificada: `cargo tree -p rdd-openapi` sin plataformas y
      `cargo tree -p rdd-hyper` sin `rdd-openapi`
- [ ] Docs regenerados y `specVersion` a `0.11.0-draft`

**Aceptación:** el demo publica un documento OpenAPI 3.1 que cubre sus rutas y
`GET /api-docs`, `/docs` y `/swagger` sirven una UI autocontenida con la CSP de
`default-src 'none'`; `GET /api-docs/openapi.json` devuelve el documento; los
métodos distintos de `GET` responden 405 con `Allow: GET`; un documento que no
cubre las rutas montadas aborta el arranque; *Try it* ejecuta una operación
autenticada con el Bearer; `rdd-bench --release` emite un informe con `errors`
0 y la página muestra los mismos números que el JSON, sin peticiones externas;
`cargo tree -p rdd-openapi` cumple RA-022.

### Fase 0.13 — Archivos estáticos (`rdd-static`)

**Entrega:** crate `rdd-static` (resolución, seguridad de rutas, MIME, caché,
índice y SPA), montaje en `rdd-axum` con la feature `static-files`, demo
`--static` y casos S-01 a S-08. El *hot reload* queda explícitamente fuera
(§2.2, ADR-32).

- [ ] `rdd-static`: `StaticFiles::new(root)` con raíz canonicalizada,
      `StaticFilesConfig` con `mount`, `index`, `spa`, `public`, `dotfiles`,
      `immutable` y `authorize`, y `validate` de arranque (RF-255)
- [ ] Decodificación `%XX` antes de segmentar, rechazo de `..`/`.`/separadores y
      canonicalización bajo la raíz; sin traversal ni enlaces que escapen
      (RF-258)
- [ ] `GET`/`HEAD` con MIME por extensión, `ETag` fuerte, 304 con
      `If-None-Match`, `no-cache` para índice y `immutable` para `/assets`,
      índice de directorio y fallback de SPA acotado (RF-256, RF-259)
- [ ] `AxumPlatform::static_files` con la feature `static-files`, montaje del
      subárbol con prioridad de las rutas del núcleo, 404 canónico en un fallo y
      validación de solapamientos y choques al arrancar (RF-257, RP-033)
- [ ] Feature `static-files` de la fachada con re-export de `StaticFiles`,
      `StaticFilesConfig`, `AuthorizeFn`, `DEFAULT_MOUNT` y `DEFAULT_INDEX`; sin
      `axum` es un error de compilación claro (RF-260, RA-023)
- [ ] Demo `--static`: `client/index.html` y `client/assets/*`, configuración
      `STATIC_*` y montaje en `/site` junto a los demás modos acumulables
      (§26.11)
- [ ] Casos S-01 a S-07 en `crates/rdd/tests/static_files.rs` y S-08 en
      `example/todo-app/tests/static_files.rs` (RF-255 a RF-260)
- [ ] RA-023 verificada: `cargo tree -p rdd-static` sin plataformas y
      `cargo tree -p rdd-hyper` sin `rdd-static`
- [ ] Docs regenerados y `specVersion` a `0.12.0-draft`

**Aceptación:** el demo sirve su página y sus assets desde `/site` con el MIME y
la caché correctos; un `HEAD` coincide con el `GET` sin cuerpo y un `If-None-Match`
da 304; `..`, `%2e%2e` y los archivos ocultos no se sirven; una ruta inexistente
responde el 404 canónico; un montaje que choca con una ruta existente o se
solapa con otro aborta el arranque; no hay watcher ni recarga en caliente; la
suite S pasa completa y `cargo tree -p rdd-static` cumple RA-023.

### Fase 0.14 — Trabajos en segundo plano (`rdd-jobs`)

**Entrega:** crate neutral `rdd-jobs` (puerto `Queue`, `Job`, `Worker` e
`InMemoryQueue`), `SqliteQueue` en `rdd-sqlite` con la feature `jobs`, demo
`--worker` y casos J-01 a J-08. Redis, los brokers y el cron quedan
explícitamente fuera (§2.2, ADR-33).

- [ ] `rdd-jobs`: `Job` con `KIND`, `JobId`, `Queue`, `Worker`, `WorkerConfig`,
      `JobContext`, `JobState` e `InMemoryQueue`; sin plataformas ni drivers
      (RF-261, RA-024)
- [ ] Encolado con `run_at`, `max_attempts` e `idempotency_key` única; clave
      repetida devuelve el mismo `JobId` sin reiniciar intentos (RF-262)
- [ ] Reserva atómica con incremento de `attempt` y `lease_until`; `renew` y
      `complete` idempotente; lease vencido reentregable (RF-263)
- [ ] Reintentos con espera exponencial y tope, `dead` al agotar intentos,
      `dead_letters` y `requeue`; sin cron ni prioridad (RF-264)
- [ ] `Worker` con concurrencia, registro por `KIND`, renovación de lease,
      aislamiento de `panic` y apagado ordenado con `shutdown_grace` (RF-265)
- [ ] `SqliteQueue` con `SCHEMA`, WAL, `busy_timeout`, reserva en una sentencia
      `UPDATE … RETURNING`, índice único de idempotencia y fallo de arranque si
      falta la migración (RF-266)
- [ ] Features `jobs` y `jobs-sqlite` de la fachada con re-export como
      `rdd::jobs`; `jobs-sqlite` añade `SqliteQueue` (RF-267, RA-024)
- [ ] Demo `--worker`: migración `0003_jobs.sql`, configuración `WORKER_*`, cola
      sobre la misma base y `PUT /tasks/:id/complete` asíncrono con 202 y
      `JobId`; sin `--worker` la ruta sigue síncrona (§26.12)
- [ ] Casos J-01 a J-07 en `crates/rdd/tests/jobs.rs` y J-08 en
      `example/todo-app/tests/jobs.rs` (RF-261 a RF-268)
- [ ] RA-024 verificada: `cargo tree -p rdd-jobs` sin plataformas ni drivers,
      `cargo tree -p rdd-sqlite -e features` sin plataformas y
      `cargo tree -p rdd-hyper` sin `rdd-jobs`
- [ ] Docs regenerados y `specVersion` a `0.13.0-draft`

**Aceptación:** un trabajo encolado con la misma `idempotency_key` no se
duplica; el worker lo ejecuta, reintenta con espera exponencial y lo manda a
`dead` al agotar intentos; un lease vencido lo reentrega y el handler idempotente
lo soporta; un `panic` no tumba el worker; el apagado espera lo en curso; la cola
SQLite sobrevive a reconectar y dos procesos no reservan el mismo trabajo por una
carrera; el demo completa una tarea por el worker y responde 202 con el `JobId`;
no hay Redis, broker, cron ni exactly-once; la suite J pasa completa y
`cargo tree -p rdd-jobs` cumple RA-024.

### Fase 0.15 — Subida de archivos (`rdd-upload`)

**Entrega:** crate neutral `rdd-upload` (puerto `ObjectStorage`, `ObjectKey`,
`MemoryStorage` y configuraciones), adaptadores S3, Azure Blob, GCS y Cloudflare
R2, features `upload`, `upload-aws`, `upload-azure`, `upload-gcs` y `upload-r2`
de la fachada, demo `--upload` y casos U-01 a U-08. Multiparte, URLs prefirmadas,
listado e identidades de nube quedan explícitamente fuera (§2.2, ADR-34).

- [ ] Extractor `Bytes` en `rdd-core` para el cuerpo binario en memoria, junto a
      `Json`/`Path`/`Query`/`Header`/`Ext` (RF-278, RF-054)
- [ ] `rdd-upload`: `ObjectStorage`, `ObjectKey`, `ObjectMeta`, `PutOptions`,
      `StoredObject`, `Secret`, `MemoryStorage` y `UploadConfigError`; sin
      plataformas, drivers ni SDKs (RF-269, RA-025)
- [ ] Política de clave única para el puerto y los adaptadores, con
      `percent-encoding` por segmento y rechazo de traversal (RF-270)
- [ ] `MemoryStorage` con `with_max_bytes`, concurrencia segura y la misma
      semántica de `get`/`head`/`delete` (RF-271)
- [ ] `S3Storage` con SigV4, token de sesión, path-style y endpoint alternativo
      (RF-272)
- [ ] `AzureBlobStorage` con `SharedKey`, `x-ms-version`, `BlockBlob` y endpoint
      de Azurite (RF-273)
- [ ] `GcsStorage` con API XML, clave HMAC, `GOOG4-HMAC-SHA256` y endpoint
      alternativo (RF-274)
- [ ] `R2Storage` con SigV4 de S3, `R2_ACCOUNT_ID`/`R2_ENDPOINT_URL` y path-style
      (RF-272, RF-275)
- [ ] Constructor y `from_env()` en los cuatro adaptadores, con precedencia,
      validación de endpoint, errores que nombran variables y secretos
      redactados (RF-275)
- [ ] Features de la fachada con re-export como `rdd::upload` y sin montaje en
      el router ni en `run_main` (RF-276, RA-025)
- [ ] Demo `--upload`: módulo `files`, `config/upload_config.rs`, `UPLOAD_DRIVER`
      y `UPLOAD_MAX_BYTES`, clave por dueño y endpoints de §26.13 (RF-277)
- [ ] Casos U-01 a U-07 en `crates/rdd/tests/upload.rs` y U-08 en
      `example/todo-app/tests/upload.rs` (RF-269 a RF-277)
- [ ] RA-025 verificada: `cargo tree -p rdd-upload` sin plataformas, drivers ni
      SDKs, y `cargo tree -p rdd-axum -e features` / `-p rdd-hyper -e features`
      sin `rdd-upload`
- [ ] Docs regenerados y `specVersion` a `0.14.0-draft`

**Aceptación:** el vector de firma de cada proveedor coincide byte a byte con el
publicado; `MemoryStorage` y los cuatro adaptadores comparten la semántica de
`None` y borrado idempotente; un secreto ausente falla nombrando su variable y
nunca aparece en `Debug` ni en los logs; el demo sube, lee y borra un archivo con
`--upload`, aísla a los dueños y responde 413 por encima del límite; un emulador
configurado completa el round-trip (U-07) y sin él el caso se salta; no hay
multiparte, URLs prefirmadas ni SDKs de nube; la suite U pasa completa y
`cargo tree -p rdd-upload` cumple RA-025.

### Fase 0.16 — Captura de errores y dashboard (`rdd-catch`)

**Entrega:** crate neutral `rdd-catch` (modelo, DSN, scope, store SQL sobre el
adaptador activo, stores de memoria y Redis, webhooks y dashboard), montaje
`/rdd-catch` en `rdd-axum`, UI Vue + shadcn-vue embebida, features `catch`,
`catch-redis` y `catch-webhook`, demo `--catch` y casos K-01 a K-11. El
protocolo Envelope de Sentry, el SDK oficial, la simbolización y las alertas
quedan explícitamente fuera (§2.2, ADR-35).

- [x] `rdd-catch`: `Catch`, `CatchConfig`, `Dsn`, `Scope`, `Event`, `Exception`,
      `StackFrame`, `Breadcrumb`, `RequestInfo`, `EventFilter`, `Level`,
      `EventId`, `CatchStore`, `CatchTransport` y `CatchConfigError`; sin
      plataformas, drivers ni SDK de Sentry (RF-279, RA-026)
- [x] DSN con ruta y proyecto, redacción de la clave, configuración por
      constructor o entorno y transporte local o HTTP (RF-280)
- [x] Scope por tarea con usuario, tags, `extra`, petición y breadcrumbs, y
      precedencia evento > scope > configuración (RF-281)
- [x] Captura explícita que no bloquea ni propaga errores, hub global no-op y
      muestreo determinista (RF-282)
- [x] Stack con `Backtrace::force_capture`, tramas `in_app`, huella estable y
      redacción de cabeceras sensibles (RF-283)
- [x] Gancho de pánicos encadenado y captura `Fatal` idempotente (RF-284)
- [x] `SqlCatchStore` sobre `Arc<dyn DbAdapter>` con `SCHEMA`, evento JSON,
      tope, filtros, poda, ajustes y filas ilegibles omitidas; sin driver y
      probado con `MemoryBackend` y con SQLite (RF-292)
- [x] `MemoryCatchStore` con tope, filtros, paginación, poda y concurrencia
      segura (RF-285)
- [x] `RedisCatchStore` RESP2 sobre `tokio::net` con `AUTH`/`SELECT`, ZSET de
      eventos, HASH de ajustes, poda y reconexión única (RF-286)
- [x] Webhooks firmados con HMAC, plazo fijo, secreto enmascarado y prueba desde
      el dashboard (RF-287)
- [x] `CatchHttp` con las rutas de §10.14, ingesta por DSN en tiempo constante,
      Problem Details, 404/405/413 y `authorize` (RF-288, RP-034)
- [x] UI Vue 3 + TypeScript estricto + Tailwind + shadcn-vue + Lucide con el tema
      «oxide forge», gráficos SVG, vistas y build a un único HTML embebido
      (RF-289)
- [x] Features de la fachada con re-export como `rdd::catch`, `rdd::catch(&err)`
      en la raíz y sin registro en `run_main` (RF-290, RA-026)
- [x] Demo `--catch`: store SQL sobre SQLite por defecto (o el motor de
      `DATABASE_URL`), Redis con `REDIS_URL`, dashboard con el JWT de
      administración, breadcrumb por petición, `POST /catch-demo/fail`,
      migración `0004_catch.sql` y documentación condicional en OpenAPI
      (§26.14, RF-291)
- [x] Casos K-01 a K-09 y K-11 en `crates/rdd/tests/catch.rs` y K-10 en
      `example/todo-app/tests/catch.rs` (RF-279 a RF-292)
- [x] RA-026 verificada: `cargo tree -p rdd-catch` sin plataformas, drivers,
      `redis` ni `sentry`, y `cargo tree -p rdd-axum -e features` /
      `-p rdd-hyper -e features` sin `rdd-catch`
- [x] Docs regenerados y `specVersion` a `0.15.2-draft`

**Aceptación:** `rdd::catch(&err)` guarda un evento con stack, tags, entorno y
release sin bloquear la petición; el mismo error agrupa en una incidencia y otro
distinto no; un pánico genera un evento `Fatal` y el proceso sigue el gancho
anterior; el dashboard autenticado muestra totales, serie temporal, niveles, top
de incidencias y detalle con breadcrumbs; la ingesta rechaza una clave o un
proyecto ajenos; un webhook configurado recibe el evento con firma verificable y
su fallo no afecta a la captura; el store por defecto es SQL sobre el adaptador
activo y los eventos persisten entre reinicios del demo con SQLite; con
`REDIS_URL` el store es Redis; cambiar `DATABASE_URL` a otro motor no exige
tocar `rdd-catch`; el HTML no tiene recursos externos; la suite K pasa completa y
`cargo tree -p rdd-catch` cumple RA-026.

### Criterios transversales (todas las fases)

- [ ] `cargo clippy -- -D warnings`, `cargo fmt --check` y `cargo test` en CI
- [ ] La suite de conformidad (§4.5) pasa en todas las plataformas publicadas (RP-020)
- [ ] La suite de conformidad de adaptadores (§12.4) pasa en todos los motores publicados (RF-180, RA-016)
- [ ] RA-011 y RA-014 verificadas en CI (el núcleo no arrastra `axum`, `hyper` ni ningún driver de BD)
- [ ] RA-017 verificada en CI (`rdd-socket` no arrastra plataformas, Tower ni `tokio-tungstenite`)
- [ ] RA-018 verificada en CI (`rdd-mcp` no arrastra plataformas, Tower, WebSocket ni drivers)
- [ ] RA-020 verificada en CI (`rdd-mcp` no depende de plataformas y `rdd-hyper` no arrastra `rdd-mcp`)
- [ ] RA-021 verificada en CI (`rdd-graphql` no arrastra plataformas, Tower, WebSocket ni drivers y `rdd-hyper` no arrastra `rdd-graphql`)
- [ ] RA-022 verificada en CI (`rdd-openapi` no arrastra plataformas ni drivers y `rdd-hyper` no arrastra `rdd-openapi`)
- [ ] RA-023 verificada en CI (`rdd-static` no arrastra plataformas, Tower ni drivers y `rdd-hyper` no arrastra `rdd-static`)
- [ ] RA-024 verificada en CI (`rdd-jobs` no arrastra plataformas ni drivers, `rdd-sqlite` no arrastra plataformas y `rdd-hyper` no arrastra `rdd-jobs`)
- [ ] RA-025 verificada en CI (`rdd-upload` no arrastra plataformas, drivers ni SDKs; `rdd-axum` y `rdd-hyper` no arrastran `rdd-upload`)
- [ ] Cobertura de pruebas de integración para cada requisito `RF-` marcado como DEBE
- [ ] Cada diagnóstico de macro tiene un test `trybuild` con su mensaje esperado
- [ ] Documentación con ejemplo ejecutable (`cargo test --doc`) por cada API pública

---

## 22. Verificaciones pendientes ⚠️

Puntos que este documento **no puede afirmar** sin comprobarlos contra las versiones reales al iniciar cada fase:

| # | Verificar | Fase | Impacto |
|---|---|---|---|
| V1 | Sintaxis de parámetros de ruta de la versión elegida de Axum (`:id` vs `{id}`). | 0.1 | Interno de `rdd-axum` (RP-003); no afecta al usuario. |
| V2 | Disponibilidad de los nombres `rdd`, `rdd-macros`, `rdd-cors`, etc. en crates.io. | 0.1 | Renombrar si están tomados. |
| V3 | Estructura exigida por la versión fijada de Prisma CLI para `datasource`/URL (`prisma.config.ts`). | 0.4 | §13.2, §15.2 |
| V4 | Que `prisma migrate` funcione sin bloque `generator` y sin cliente generado. | 0.4 | Plantilla de `rdd new`. |
| V5 | Si el parser de esquema oficial de Prisma es reutilizable como dependencia, o si se mantiene el parser propio. | 0.4 | ADR-04 |
| V6 | Crate mantenido para diagnósticos de macros (`proc-macro-error2` u otro). | 0.1 | §4.3 |
| V7 | MSRV real exigido por las dependencias elegidas. | 0.1 | §0 |
| V8 | Crate de matching de rutas para `HttpApp::dispatch` (p. ej. `matchit`) y su compatibilidad con la sintaxis `/:id`. | 0.1 | RP-014 |
| V9 | API vigente de `hyper`/`hyper-util` para servir con apagado ordenado. | 0.5 | `rdd-hyper` |
| V10 | Sobrecarga real de convertir entre los tipos del servidor y `Request`/`Response` del núcleo; decisión de si el cuerpo en memoria es suficiente. | 0.5 | §4.6, ADR-12 |
| V11 | `sqlx` 0.9 con MySQL/MariaDB: tipos que difieren de PostgreSQL (`TINYINT(1)`↔`bool`, `DATETIME`↔`NaiveDateTime`), sintaxis de upsert y entrecomillado con backticks. | 0.2 | `rdd-mysql`, RF-112/RF-114 |
| V12 | `tiberius-ng` 0.13: MSRV real (no lo publica), backend TLS a fijar, pool con `bb8`, y que la imagen `mcr.microsoft.com/mssql/server:2022-latest` arranca en el entorno de CI. | 0.6 | `rdd-mssql`, RA-016 |
| V13 | Cliente Redis a fijar (`redis-rs` async vs `fred`): MSRV, soporte de `SCAN` y de TLS, y si expone TTL por clave de forma ergonómica. | 0.6 | `rdd-redis`, RF-183/RF-184 |
| V14 | Driver oficial `mongodb` 3.x: MSRV, mapeo BSON↔`Value` (Decimal128, ObjectId, fechas) y comportamiento de `replaceOne` con `upsert`. | 0.6 | `rdd-mongodb`, RF-182 |
| V15 | `Value` no tiene variante temporal ni decimal exacta. Decidir si entran `Timestamp`/`Date`/`Decimal` (y qué crate: `chrono` + `rust_decimal` en el núcleo, o variantes opacas por motor) antes de admitir columnas `TIMESTAMPTZ`/`TIMESTAMP`/`DATE`/`NUMERIC`. Mientras tanto los adaptadores las rechazan con error explícito. | 0.4 | §12.1, RF-187, §25.5 |
| V16 | `axum` 0.8 con feature `ws`: MSRV real, API de `WebSocketUpgrade` y límite de trama por defecto. El registro local de Cargo no tiene `tokio-tungstenite` (dependencia transitiva de esa feature), así que con `CARGO_NET_OFFLINE=true` hay que resolverlo antes de empezar la fase. | 0.8 | `rdd-axum`, RP-025 |
| V17 | Cliente WebSocket para la suite (`tokio-tungstenite` como `dev-dependency`) y rendimiento del hub: medir 1000 conexiones y 100 msg/s para fijar `socket_outbound_queue` y el tamaño del anillo; ajustar si el broadcast no sostiene la tasa (⚠️ V16). | 0.8 | §4.5, RF-196, RF-200 |
| V18 | `schemars` no está en la caché local de Cargo (`CARGO_NET_OFFLINE=true`), así que `inputSchema` se escribe a mano como `serde_json::Value`. Verificar que el esquema mínimo (`type: object`, `properties`, `required`) basta a los clientes MCP y que un esquema mal formado no rompe `tools/list`. | 0.7 | §10.6, RF-208 |
| V19 | Comportamiento de los clientes MCP reales sobre stdio: separador de línea, versión negociada, forma de `content`/`isError` y orden de `notifications/progress` respecto al resultado. Verificar con el MCP Inspector antes de publicar el crate. | 0.7 | §10.7, RF-205, RF-209, RF-211 |
| V20 | SSE desde una cola neutral: `axum::body::Body::from_stream` y de dónde sale el `Stream` client-side (`tokio-stream` puede no estar en la caché offline; si no, `futures::stream::unfold`, que el núcleo ya usa). Verificar además qué ocurre al cerrar el cliente a mitad del flujo: cuándo se suelta el receptor y si el fallo de envío cancela la tool (RF-226). | 0.9 | `rdd-axum`, RF-222, RF-226 |
| V21 | Clientes MCP reales sobre Streamable HTTP (Inspector con transporte HTTP y un SDK de otro lenguaje): si mandan `Accept: application/json, text/event-stream`, si incluyen `MCP-Protocol-Version` y qué hacen ante un 404 de sesión. Ajustar RF-224/RF-225 antes de publicar `mcp-http`. | 0.9 | §10.8, RF-223, RF-224, RF-225 |
| V22 | Clientes GraphQL reales sobre el subconjunto: forma exacta de `__schema` que espera graphiql, codificación de `variables` en GET que emiten Apollo/urql y lectura de `graphql-sse` con `fetch`. Verificar además que `Body::from_stream` con `bytes::Bytes` no bufferiza el stream y que `Cache-Control: no-store` no rompe el explorer. | 0.10 | §10.9, RF-234, RF-237, RF-238 |
| V23 | Expansión de las macros en un `impl` de raíz grande (varios `async fn` con `&GraphqlContext` y tipos anidados): tiempo de compilación y que `trybuild` capture RDD0501/RDD0502 con span en el campo. Medir el coste de `max_depth` con documentos generados de 16 y 17 niveles. | 0.10 | RF-235, RF-240, RF-242, RF-244 |
| V24 | Explorer Vue + shadcn-vue + CodeMirror compilado a un solo HTML: medir el tamaño del bundle y verificar que Vite `singlefile` no deje `src`/`href` externos, `eval` ni peticiones a terceros; comprobar la CSP con script inline y el autocompletado de CodeMirror contra `__schema` real. Verificar `npm ci && npm run build` reproducible (artefacto idéntico o equivalente) y con caché de npm en CI sin red. | 0.11 | §10.9, RF-241, ADR-29 |
| V25 | UI OpenAPI Vue + shadcn-vue compilada a un solo HTML: medir el bundle, comprobar que `vite-plugin-singlefile` no deja `src`/`href` externos, `eval` ni peticiones a terceros, que la CSP `default-src 'none'` no rompe los estilos ni el script inline, y que el documento embebido se escapa sin cerrar el `script` (`</script>` en descripciones). Verificar que *Try it* funciona en el mismo origen y que `npm ci && npm run build` es reproducible sin red. | 0.12 | §10.10, RF-251, ADR-30 |
| V26 | Estabilidad de los percentiles del arnés: cuántas muestras y qué ventana hacen que p99 no oscile más de un 10 % entre ejecuciones en la misma máquina; confirmar que el keep-alive de `hyper` y el eco WebSocket de `tokio-tungstenite` no acumulan memoria ni conexiones y que el informe con `errors` 0 es reproducible. | 0.12 | §20, RF-253, ADR-31 |
| V27 | Archivos estáticos en los sistemas objetivo: si leer un archivo mientras otro proceso lo reescribe (editor, despliegue) devuelve contenido parcial en Windows, si la resolución del `ETag` por fecha de modificación basta en todos los sistemas de archivos usados y si `mime_guess` cubre las extensiones del sitio. Verificar también que la canonicalización detecta enlaces simbólicos que escapan a la raíz en Windows. Un watcher de desarrollo se evaluó y queda fuera por decisión (§2.2, ADR-32); no se implementa. | 0.13 | §10.11, RF-258, RF-259 |
| V28 | SQLite como cola durable: confirmar que la versión de SQLite empaquetada por `sqlx` 0.9 soporta `UPDATE … RETURNING` (3.35+), que WAL y `busy_timeout` se comportan igual en Windows y Linux con dos procesos, que la resolución del reloj basta para `run_at`/`lease_until` en milisegundos y que un trabajo sobrevive a un cierre abrupto (kill, no apagado ordenado). Verificar además que el índice único con `idempotency_key` nula permite varias filas y que `SqliteQueue` detecta la tabla ausente sin crear nada. | 0.14 | §10.12, RF-262, RF-263, RF-266 |
| V29 | Cliente HTTP saliente con TLS: `hyper-rustls` 0.27 y `rustls` 0.23 con el proveedor `ring` y `webpki-roots` no están en el `Cargo.lock` actual (solo `rustls` por `sqlx`), así que hay que confirmar que se resuelven con la caché offline o descargarlos una vez antes de empezar la fase; comprobar el MSRV, que en Windows MSVC compila sin CMake/NASM (por eso `ring` y no `aws-lc-rs`), que el cliente legacy de `hyper-util` habla HTTP/1.1 con `http://` para MinIO y que no añade `Expect: 100-continue` ni bufferiza el cuerpo de forma inesperada. | 0.15 | §4.3, RF-272 a RF-274, ADR-34 |
| V30 | Detalles de protocolo de las tres nubes: confirmar con los vectores oficiales la canonicalización exacta de GCS V4 (ámbito `auto`, cabeceras `x-goog-date`/`x-goog-content-sha256` y estilo path), la cadena `SharedKey` de Azure con la versión `x-ms-version` elegida y el tratamiento de `Content-Length: 0`, y el path-style de S3 contra MinIO/LocalStack. Verificar el formato de `ETag` y `Last-Modified` de cada proveedor, que un objeto de un solo `PUT` cubre el demo sin multiparte y que los emuladores (`minio`, `azurite`, `fake-gcs-server`) aceptan las firmas antes de publicar el crate. | 0.15 | §10.13, RF-272 a RF-274, ADR-34 |
| V31 | Captura de stack en Rust: confirmar qué traen `Backtrace::force_capture` y su `Debug` en un build `--release` sin `debug = true` (símbolos, archivo, línea y columna), si la heurística `in_app` distingue bien `src/` de `/.cargo/registry/` en Windows y Linux, y cuánto cuesta capturar y formatear una pila por evento. Verificar también que RESP2 escrito a mano cubre el Redis del entorno (AUTH, SELECT, ZSET y reconexión) y que el dashboard sigue siendo legible con 10 000 eventos en memoria. | 0.16 | §10.14, RF-283, RF-285, RF-286, ADR-35 |
| V32 | Dashboard de captura: medir el bundle Vue + shadcn-vue con gráficos SVG, comprobar que `vite-plugin-singlefile` no deja `src`/`href` externos, `eval` ni descargas de fuentes, que la CSP del sitio no rompe el HTML embebido, que el filtrado y la agrupación por huella responden con 10 000 eventos y que el `ZRANGEBYSCORE` con `LIMIT` no trae más de lo pedido. Verificar la comparación en tiempo constante de la clave del DSN y que un webhook lento no retrasa la captura. | 0.16 | §10.14, RF-287, RF-288, RF-289 |
| V33 | Store SQL portable: confirmar que el DDL de `SqlCatchStore::SCHEMA` (VARCHAR/BIGINT/TEXT) se aplica sin cambios en SQLite, PostgreSQL y los motores futuros de §12, que `all()` + filtrado en memoria sigue respondiendo con 10 000 eventos, que el `save` por columnas del adaptador serializa el JSON sin perder caracteres y que los motores documentales/KV no necesitan el DDL. Medir el coste de `prune` fila a fila y confirmar que cambiar `DATABASE_URL` no exige compilar `rdd-catch` de otra forma. | 0.16 | §10.14, RF-292, §12.1, ADR-35 |

---

## 23. Registro de decisiones (ADR)

| ID | Decisión | Alternativas descartadas | Motivo |
|---|---|---|---|
| ADR-01 | Un crate de aplicación, un binario. | Workspace de módulos, microservicios. | Simplicidad pedida; el diseño no lo bloquea. |
| ADR-02 | Middlewares propios del núcleo (trait `Middleware`); capas Tower solo como opción de `AxumPlatform`. *(Sustituye a la versión 0.1: «middlewares como capas Tower».)* | Middleware = capa Tower en todas partes. | Mantiene el núcleo independiente del servidor (P4) conservando acceso al ecosistema Tower en la plataforma por defecto. |
| ADR-03 | Prisma solo para esquema/migraciones; SQLx como cliente. | `prisma-client-rust`. | Proyecto sin mantenimiento; versión de Prisma antigua. |
| ADR-04 | Parsear un subconjunto de `schema.prisma`. | Introspección de BD (§13.9). | Mantiene `schema.prisma` como fuente de verdad. Revisable. |
| ADR-05 | Aggregate con `table` (simple) o `row` (separado). | Solo uno de los dos. | Simple por defecto, separación DDD real cuando se necesite. |
| ADR-06 | DI singleton validada al arrancar. | DI totalmente en compilación. | Rust no tiene reflexión; lo demás exige complejidad desproporcionada. |
| ADR-07 | Controller como struct explícito con funciones asociadas. | `impl` sin struct; métodos con `&self`. | Una macro de atributo no puede declarar el tipo; sin `self` evita estado oculto. |
| ADR-08 | Errores en RFC 9457 (Problem Details). | Formato propio. | Estándar, interoperable. |
| ADR-09 | Migraciones nunca automáticas al arrancar. | `auto_migrate`. | Evita migraciones accidentales en producción. |
| ADR-10 | ~~Solo PostgreSQL en 0.x.~~ **Sustituido por ADR-16** (0.4.0-draft). | Multi-BD desde el inicio. | Se mantuvo mientras PostgreSQL era el único motor; dejó de aplicar al pedir adaptadores para MySQL, MongoDB, Redis y MSSQL. |
| ADR-11 | Plataforma = adaptador sobre el router del servidor (modelo A). Runtime fijo: Tokio. | Motor de enrutado y transporte totalmente propios sobre hyper (modelo B); soporte multi-runtime. | Equilibrio entre portabilidad y esfuerzo; con el modelo B, Axum dejaría de aportar valor. |
| ADR-12 | Cuerpos de petición y respuesta en memoria, con límite. | Streaming desde 0.1. | Interfaz de plataforma mínima y común; el streaming se reevalúa tras la fase 0.5 (V10). |
| ADR-13 | `rdd-cors` con implementación propia. | Envolver `tower_http::cors`. | Evita acoplar el paquete a Tower; la lógica es corta y está especificada en el estándar Fetch. |
| ADR-14 | `rdd-core` + `rdd` como fachada. | Un único crate `rdd` con el núcleo y la plataforma por feature. | Evita la dependencia circular entre `rdd` y `rdd-axum`. |
| ADR-15 | La suite de conformidad es obligatoria para toda plataforma. | Confiar en pruebas por plataforma. | Sin ella, la abstracción copia la forma del único adaptador existente. |
| ADR-16 | **Persistencia multi-motor vía adaptadores**: puerto `DbAdapter` en `rdd-core`, un crate por motor, suite `rdd-db-tests` obligatoria. *(Sustituye a ADR-10.)* | (a) Solo PostgreSQL; (b) un único crate `rdd-db` con features por motor; (c) un ORM multi-motor (SeaORM/Diesel). | (a) lo pidió el usuario y el patrón ya existe para plataformas (ADR-11), así que reutilizarlo es barato. (b) arrastra todos los drivers al lockfile y mezcla cinco APIs en un crate. (c) añade una capa de abstracción ajena y Diesel es síncrono. El puerto tiene cuatro operaciones, no seis, para que portar un motor sea pequeño. |
| ADR-17 | Redis es adaptador KV **y** caché, en el mismo crate. | (a) Solo caché en `infrastructure/cache/`; (b) solo `Repo<T>`. | El usuario pidió ambos usos. Se documenta que `all()` es un `SCAN` O(N) (RF-183) para que nadie lo confunda con un `SELECT`. |
| ADR-18 | MSSQL con `tiberius-ng` + `bb8`, verificado contra SQL Server en Docker. | (a) `sqlx` (eliminó MSSQL en 0.7); (b) `tiberius` original (sin mantenimiento); (c) `odbc-api` (síncrono, exige driver ODBC en el host). | `tiberius-ng` 0.13 es la continuación mantenida, async y runtime-agnóstica. Sin servidor real no se publica (RA-016). |
| ADR-19 | **Tiempo real como puerto de actualización en el núcleo + crate `rdd-socket` + transporte en la plataforma.** El núcleo decide el handshake (cadena global + `authorize`) y entrega un canal abstracto; `rdd-axum` traduce las tramas con la feature `ws`; el hub de salas y presencia vive en `rdd-socket`, que solo depende de `rdd-core`. | (a) WebSocket dentro de `rdd-core` con Axum; (b) `rdd-socket` acoplado a Axum; (c) broker externo (Redis/Kafka) desde 0.8; (d) WebSocket dentro de la capa HTTP con `Request`/`Response`. | (a) y (d) rompen RA-011 y ADR-12: el núcleo arrastraría el transporte y un cuerpo en memoria no describe una conexión viva. (b) repetiría el error que ADR-11 evita: quien use `rdd-hyper` perdería el tiempo real y el hub quedaría atado a un servidor. (c) es infraestructura que §2.2 mantiene fuera; el hub local cubre una instancia y no impide añadir un broker después, porque el puerto solo habla de abrir, recibir, enviar y cerrar. El tiempo real queda **opcional por plataforma** (`supports_upgrades`, RP-027) para no romper `rdd-hyper`. |
| ADR-20 | **JSON-RPC 2.0 implementado a mano en `rdd-mcp`**, sin SDK oficial, sin `jsonrpsee` y sin `schemars`. | (a) SDK oficial de MCP para Rust; (b) `jsonrpsee`; (c) `inputSchema` derivado con `schemars`. | (a) y (b) arrastran runtime, transporte o versiones que el workspace no controla, y el subconjunto que necesitamos son seis métodos y cinco códigos de error. (c) no está en la caché offline y el esquema es corto y estable (⚠️ V18). A mano, el protocolo se prueba con `serve_io` sin red y los mensajes de error son los de §10.6. |
| ADR-21 | **El transporte de la fase 0.7 es solo stdio**; HTTP Streamable, sesiones, SSE y reanudación quedan fuera. | (a) Streamable HTTP desde el inicio; (b) los dos transportes a la vez; (c) stdio con un framing propio (Content-Length). | (a) exige abrir un servidor, gestionar sesiones, `Origin` y autenticación de red, que es una superficie que no pide el caso local (un cliente lanza el proceso). (b) duplica la fase y retrasa la entrega. (c) no lo hablan los clientes: MCP sobre stdio es una línea JSON por mensaje. El protocolo no conoce el transporte (ADR-22), así que añadir HTTP después no toca tools. |
| ADR-22 | **Protocolo separado del transporte y tools como adaptadores de entrada.** `McpServer` no conoce `App` ni el contenedor; la app resuelve sus services y construye las tools en `presentation/`, igual que un controller. | (a) Tools en `application/` o `domain/`; (b) `rdd-mcp` acoplado a `App`/`Axum`; (c) generar las tools desde los controllers con una macro. | (a) rompe RA-001/RA-002: una tool es entrada, no regla de negocio; el caso de uso se comparte con el REST. (b) repetiría el error que ADR-11/ADR-19 evitan y haría el crate dependiente de una plataforma. (c) acopla el protocolo a las rutas HTTP y no cubre operaciones que no son un CRUD (MCP puede exponer una tool que no tiene endpoint). La separación es lo que deja probar M-01 a M-08 sobre `tokio::io::duplex` (RF-220). |
| ADR-23 | **El transporte HTTP se parte en dos: semántica neutral en `rdd-mcp` y montaje en `rdd-axum`.** `McpHttp` ejecuta el protocolo sobre `rdd_core::http::{Request, Response}` y devuelve una cola de `Bytes` para SSE; `AxumPlatform::mcp` (feature `mcp-http`) lee el cuerpo, llama a `HttpApp::prepare` y bombea la cola con `Body::from_stream`. | (a) Axum dentro de `rdd-mcp`; (b) un crate nuevo `rdd-mcp-http`; (c) SSE a través de `rdd_core::http::Response`, que lleva `Bytes` en memoria; (d) montar `/mcp` como un controller con `#[post]`. | (a) rompe RA-018 y ADR-11. (b) duplica la superficie de un crate que ya depende de `rdd-core` sin aislar nada: sus dependencias serían exactamente las de `rdd-axum`. (c) contradice ADR-12 y obligaría a inventar un cuerpo que no es `Bytes` para todas las plataformas. (d) fuerza a expresar JSON-RPC y sesiones como rutas y extractores, y ata el protocolo a la tabla de rutas; el montaje fuera de tabla es el mismo patrón que ya usa el upgrade WebSocket (§10.4). |
| ADR-24 | **Sesiones en memoria, sin `GET` de servidor ni reanudación, y versiones HTTP acotadas.** `/mcp` solo acepta POST y DELETE; `initialize` crea un `Mcp-Session-Id` con TTL y tope; no se sirve batching ni las versiones que lo exigen. | (a) Modo sin sesión (stateless); (b) sesiones en Redis/BD; (c) soportar `Last-Event-ID` y `GET /mcp`; (d) soportar `2025-03-26` y `2024-11-05` sobre HTTP. | (a) impide cancelar entre POSTs y cerrar un flujo desde otra conexión: el id de la petición solo es único dentro de una sesión. (b) es infraestructura que §2.2 mantiene fuera y repite el problema del hub distribuido. (c) no aporta nada mientras el servidor no inicie peticiones (RF-213): no hay flujo que reanudar; el cliente reintenta la llamada. (d) `2024-11-05` usa otro transporte y `2025-03-26` exige batching, que la revisión siguiente eliminó; stdio sigue aceptando ambas. |
| ADR-25 | **La identidad viaja en `ToolContext`.** El transporte pone las extensiones de la petición en cada `ToolContext` y la tool las lee con `ctx.ext::<T>()`; stdio siembra las suyas con `serve_stdio_with`. | (a) Un `owner: Uuid` fijo en cada tool; (b) resolver la sesión desde el contenedor; (c) pasar `http::Request` a la tool; (d) construir un `McpServer` por usuario. | (a) es correcto para stdio y falso para HTTP: el servidor se construye una vez y atiende a muchos usuarios. (b) el contenedor es singleton y la identidad es por petición. (c) mete HTTP en todas las tools, incluidas las de stdio. (d) no se puede: el registro se valida al construir y las sesiones se crean después del arranque. `ctx.ext` usa el mismo mecanismo que un handler (`Ext<T>`, RF-083) y deja la autorización en la app, no en el protocolo. |
| ADR-26 | **Motor GraphQL propio en `rdd-graphql`.** Lexer, parser del documento, validación, ejecución e introspección escritos a mano sobre `serde_json`. | (a) `async-graphql`; (b) `juniper`; (c) `graphql-parser` + ejecutor propio; (d) `apollo-rs`. | Ninguno de esos crates está en la caché local con `CARGO_NET_OFFLINE=true` (⚠️ V22), y los tres primeros arrastran su propio modelo de esquema, runtime o macros que competirían con las de `rdd`. El subconjunto que pide §10.9 son unas pocas reglas y cinco escalares, así que el motor cabe en un crate neutral, se prueba sin red y deja los códigos y la introspección bajo el contrato. |
| ADR-27 | **El esquema se declara con macros, no con SDL.** `#[derive(GraphqlObject)]`, `#[derive(GraphqlInput)]` y `#[graphql_object(...)]` generan los tipos y las raíces; no hay archivo `.graphql` ni `build.rs`. | (a) SDL embebida con `include_str!` y parser en arranque; (b) codegen desde SDL en build; (c) resolver el esquema por reflexión en runtime. | (a) y (b) crean una segunda fuente de verdad que puede divergir del tipo Rust y pierden el tipado de los resolutores. (c) no existe en Rust sin macros. Con macros, un campo mal tipado es un error de compilación con span (RDD0501/RDD0502) y `cargo expand` (RN-013) muestra el esquema generado. |
| ADR-28 | **Suscripciones solo por SSE (`graphql-sse`), sin WebSocket.** El stream viaja por el mismo cuerpo que `/mcp` ya sabe volcar. | (a) `graphql-transport-ws` sobre el canal de §10.4; (b) `graphql-ws` heredado; (c) polling desde el cliente. | (a) y (b) exigirían subprotocolo negociado en el handshake, un estado de conexión propio y clientes que hoy no hablan el puerto `SocketConnection`; además duplican el trabajo de §10.4. (c) gasta CPU y no es tiempo real. SSE reutiliza la infraestructura de `/mcp`, funciona con `fetch` en el navegador y `EventSource` en clientes que no necesitan POST. |
| ADR-29 | **Explorer profesional compilado a un único HTML embebido.** App Vue 3 + TypeScript + Tailwind + shadcn-vue + CodeMirror construida con Vite y `vite-plugin-singlefile`; el artefacto (`explorer.html` con JS/CSS inline) se commitea y se embebe con `include_str!`. | (a) Servir GraphiQL desde CDN; (b) servir el bundle como assets sueltos; (c) mantener el HTML a mano; (d) no incluir explorer. | (a) rompe el funcionamiento offline y abre la CSP a terceros. (b) pierde `include_str!` y obliga a rutas estáticas distintas en cada plataforma. (c) no alcanza la paridad de editor, documentación y tema que pide la fase 0.11. (d) era una petición explícita del usuario. El costo es una cadena de build JS pinneada por `package-lock.json` y el tamaño del bundle en el binario; el runtime sigue sin red, sin `eval` y con la CSP intacta, y el artefacto se auditaba de una lectura. |
| ADR-30 | **El documento OpenAPI lo compone la aplicación y la UI viene embebida.** `rdd-openapi` modela OpenAPI 3.1, valida el documento y lo contrasta con las rutas montadas; la UI Vue + shadcn-vue con el tema del explorer se compila a un único HTML y se embebe con `include_str!`, servida en `/api-docs` con alias `/docs` y `/swagger` y el documento en `path/openapi.json`. | (a) Generar el documento desde los controllers con una macro; (b) servir Swagger UI o Redoc desde CDN; (c) generar YAML estático en build; (d) embeber solo el JSON y dejar la UI al usuario. | (a) acopla la documentación a la tabla de rutas y no cubre operaciones que no son CRUD ni descripciones que decide la app; además obliga a introspeccionar tipos en compilación. (b) rompe el modo offline y la CSP, y ya se descartó para el explorer (ADR-29). (c) crea una segunda fuente de verdad que puede divergir del binario y no conoce los alias ni el montaje. (d) deja al usuario sin la UI que pide la fase. Componer el documento en código deja la validación al arrancar —incluido el contraste con las rutas montadas— y la UI comparte tema, build y garantías de CSP con `/graphql`. |
| ADR-31 | **El benchmark es una herramienta interna reproducible, no una compuerta de CI.** `rdd-bench` mide `AxumPlatform` real en un puerto efímero, publica `docs/assets/benchmarks.json` y la página lo embebe de forma idempotente. | (a) Umbral de rendimiento en CI que rompa el build; (b) publicación automática en cada release; (c) `criterion` en proceso sobre `dispatch`. | (a) es frágil: la varianza de una máquina de CI haría fallar cambios correctos y el número no representa el despliegue. (b) exige infraestructura y un runner estable que §2.2 mantiene fuera. (c) mide el núcleo en proceso, no la pila HTTP ni WebSocket completa, y no describe la latencia que ve un cliente. El arnés se ejecuta a mano, registra el entorno para que la comparación sea honesta y su informe es un dato, no un contrato. |
| ADR-32 | **Los archivos estáticos se sirven desde el disco con un crate neutral y montaje en la plataforma; sin *hot reload* ni empaquetado.** `rdd-static` resuelve la ruta, valida el traversal, elige MIME y caché, aplica índice y SPA y devuelve una respuesta de `rdd_core::http`; `AxumPlatform::static_files` (feature `static-files`) lee el cuerpo, ejecuta `prepare` y traduce la respuesta. El archivo se lee en cada petición: el servidor sirve siempre lo que hay en disco y el navegador recarga, sin vigilar directorios ni reiniciar el proceso. | (a) `tower_http::services::ServeDir` en `rdd-axum`; (b) embeber el directorio en el binario (`include_dir`/`rust-embed`); (c) un watcher/HMR de desarrollo en el framework; (d) un bundler propio que minifique y huellé los assets. | (a) ata la funcionalidad a una plataforma y a Tower, rompe RA-023/ADR-11 y no cubre `rdd-hyper`; además deja la seguridad de rutas y la política de caché fuera del contrato. (b) obliga a recompilar para cambiar un CSS y contradice la petición de servir archivos del proyecto; los únicos embebidos siguen siendo las dos UIs del framework. (c) es una herramienta de desarrollo que §2.2 mantiene fuera: añade un watcher, un canal de recarga y más superficie sin mejorar el contrato de servir archivos. (d) convierte al framework en un bundler ajeno a su alcance. La lectura en tiempo de petición hace que el cambio en disco se vea sin reiniciar, que es el único «recargar» que se promete. |
| ADR-33 | **Colas durables sobre SQLite con un puerto neutral; Redis después.** `rdd-jobs` define `Queue`, `Job`, `Worker` y `InMemoryQueue` con entrega at-least-once, *lease* de visibilidad, reintentos con espera exponencial, *dead-letter* e idempotencia de encolado; `SqliteQueue` (feature `jobs` de `rdd-sqlite`) persiste en una tabla versionada por migración y reserva con una sola sentencia atómica. La app compone el worker y lo ejecuta con el mismo `ShutdownSignal` del servidor; Redis o un broker entran después por el mismo puerto sin tocar la app. | (a) Redis como backend de colas desde el inicio; (b) solo `InMemoryQueue`, sin durabilidad; (c) un broker externo (NATS/Kafka/RabbitMQ); (d) un crate de colas de terceros atado a `sqlx` o a un motor. | El usuario pidió empezar por SQLite sin perder el foco de Redis: SQLite ya es el adaptador local por defecto, no añade infraestructura y da durabilidad real, mientras el puerto deja Redis como siguiente adaptador. (b) pierde los trabajos al reiniciar y no sirve para el demo. (c) contradice §2.2 y P1: un broker es la primera fila del fuera de alcance y no hace falta para una app de un proceso. (d) ata la semántica al driver elegido, repite el problema que RA-014 evita con `DbAdapter` y deja la idempotencia, el lease y el dead-letter fuera del contrato. La entrega es at-least-once porque prometer exactly-once sobre un lease sería mentir: el handler idempotente y la `idempotency_key` son la mitigación honesta. |
| ADR-34 | **Storage de objetos con un puerto neutral y firmas propias; sin SDKs de nube.** `rdd-upload` define `ObjectStorage` (`put`/`get`/`head`/`delete`), `ObjectKey`, `Secret` y `MemoryStorage`, y tres adaptadores REST sobre un único cliente `hyper` + `hyper-rustls`: S3 con SigV4, Azure Blob con `SharedKey` y GCS XML con claves HMAC de interoperabilidad y V4. Cada adaptador se configura por constructor o por entorno, con precedencia constructor > entorno > defecto no secreto. La app usa el puerto desde sus services; el framework no monta rutas, no conoce credenciales y no monta multiparte ni URLs prefirmadas. | (a) SDKs oficiales (`aws-sdk-s3`, `azure_storage_blobs`, `google-cloud-storage`); (b) un crate por proveedor; (c) `reqwest` u `object_store` como transporte; (d) montar `/upload` en `rdd-axum`; (e) URLs prefirmadas y multiparte desde el inicio. | (a) no estaban en la caché offline al planificar la fase, arrastran tres stacks HTTP/TLS, tres modelos de error y versiones que el workspace no controla; el puerto solo necesita cuatro operaciones REST. (b) triplicaría el transporte, la política de claves y los errores, que son la mayor parte del crate; las tres nubes comparten el modelo de objeto y dos de ellas la firma V4. (c) ataría el TLS y el cliente a una dependencia ajena y no ahorra el firmado, que es lo específico. (d) rompería RA-025/ADR-11: el storage es una dependencia de salida, no una entrada HTTP, y la app decide el controlador, la clave y los permisos; además `rdd-hyper` no podría usarlo. (e) exige multiparte, reanudación y una superficie de autorización que no cabe en la fase; el `PUT` único con el cuerpo en memoria cubre el caso de la app y deja la puerta abierta sin prometerlo. GCS se limita a claves HMAC porque una cuenta de servicio exigiría firmar JWT RS256 y canjear un token OAuth2, otro protocolo que no aporta al puerto. |
| ADR-35 | **Captura de errores propia, con modelo e ingesta neutrales y dashboard embebido; sin Sentry.** `rdd-catch` replica la experiencia que pide el usuario (DSN, `environment`, `release`, `tags`, `scope`, breadcrumbs, stack y agrupación) con tipos propios: `Catch` captura de forma explícita y no bloqueante, el gancho de pánicos cubre lo que se escapa, `CatchStore` abstrae la persistencia (`SqlCatchStore` por defecto sobre el `DbAdapter` activo, `MemoryCatchStore` para tests y `RedisCatchStore` con RESP2 escrito a mano), `CatchHttp` sirve la ingesta por DSN y las métricas, y `rdd-axum` monta `/rdd-catch` con una UI Vue 3 + shadcn-vue del tema «oxide forge» compilada a un HTML embebido. | (a) SDK oficial `sentry` y su servidor; (b) `sentry` como cliente contra un rdd-catch propio; (c) un crate nuevo por store; (d) dashboard con Grafana/Prometheus; (e) protocolo Envelope completo. | (a) exige un servicio externo con cuentas, DSN y red que contradice el despliegue local del framework y no se puede probar sin infraestructura; además el usuario pide el dashboard dentro de la app. (b) ata el modelo, el transporte y las versiones al SDK y obliga a hablar Envelope aunque el servidor sea propio. (c) duplica el modelo y el dashboard por cada store; el puerto de seis operaciones y el `DbAdapter` del núcleo mantienen SQL como store por defecto y dejan Redis como adaptador opcional, sin elegir un driver dentro de `rdd-catch`. (d) es infraestructura y UI ajenas al tema del proyecto, y §2.2 mantiene fuera las métricas Prometheus. (e) la compatibilidad con clientes Sentry no la pidió nadie y multiplica la superficie; un JSON propio autenticado con la clave del DSN cubre la captura entre procesos y deja el Envelope como extensión futura. El store SQL no consulta con `WHERE`: el puerto mínimo del núcleo solo ofrece `all()`, así que filtra en memoria y el DDL se aplica como migración; es suficiente para 10 000 eventos y deja la consulta SQL nativa como optimización futura (⚠️ V33). Redis se habla a mano porque el crate `redis` no estaba en la caché offline y el store solo usa siete comandos; `rediss://`, Sentinel y el clúster quedan fuera (⚠️ V31, V32). |

---

## 24. Gestión de cambios de este documento

1. Todo cambio de diseño se propone modificando este archivo en una PR; el código se implementa **después** de aprobada la PR.
2. Cambiar o eliminar un requisito existente exige una entrada en el registro (abajo) y, si es una decisión de peso, un ADR en §23.
3. Un requisito eliminado NO reutiliza su ID.
4. La versión de este documento sigue SemVer: **mayor** = cambio incompatible de comportamiento, **menor** = requisitos nuevos, **parche** = aclaraciones.

### Registro de cambios

| Versión | Fecha | Cambio |
|---|---|---|
| 0.1.0-draft | 2026-10-29 | Versión inicial: núcleo REST, DDD mínimo, middlewares, CORS, Prisma para migraciones. |
| 0.2.0-draft | 2026-10-29 | **Cambio de arquitectura:** el núcleo deja de depender de Axum. Nueva interfaz `Platform` (§4.4), suite de conformidad (§4.5), `rdd-axum` como plataforma por defecto y `rdd-hyper` en fase 0.5. Crates `rdd-core` + fachada `rdd`. Middleware propio del núcleo (Tower solo en `AxumPlatform`); `rdd-cors` con implementación propia (RF-095 a RF-099). Extractores propios (`FromRequest`, RF-057). El núcleo abre el `TcpListener`. ADR-02 reemplazado; nuevos ADR-11 a ADR-15; nuevas verificaciones V8 a V10. |
| 0.2.1-draft | 2026-11-07 | Ajustes de implementación sobre requisitos ya existentes, verificados con `rdd-macros` en la fase 0.1. (1) **RF-057**: la firma de `FromRequest` pasa a `from_request(ctx: &Ctx, bind: Bind)`; `Ctx` es propietario de la petición y `Bind` es la pista de enlace (parámetro de ruta o cabecera), porque la firma es única para todos los extractores. (2) **§4.4**: `RouteDef::path` es `String`, no `&'static str`, porque la ruta final `prefijo + ruta` se calcula al montar (RF-051). (3) **§8.5**: la expansión de referencia se reescribe con la forma real —`rdd::api::route_def` compone middlewares, materializa errores y fija el estado; `routes()` y el registro `Controller`/`ModuleMember` quedan explícitos—, que es la que verifica RN-013. (4) **RF-052/RF-053**: `IntoResponse` es una impl blanket sobre `Serialize`, así que `Result<Task>` funciona sin envoltorios; 204 y 304 se emiten sin cuerpo. No hay `impl IntoResponse for Response<Bytes>` (sería incompatible con la blanket): el control total de la respuesta vive en los middlewares, que devuelven `Result<Response>` (§11.1). |
| 0.2.2-draft | 2026-11-07 | Cierre de la fase 0.1 con la CLI. (1) **§6.1/RF-012**: `App::run` y `App::run_on` devuelven `rdd::Result<()>` en vez de `PlatformResult`, para que `#[rdd::main] async fn main() -> Result<()>` compile tal cual; se añade `From<PlatformError> for Error` para no perder el error original. (2) **§14.1**: `rdd new` genera siempre el módulo de ejemplo `tasks` (nombre fijo del spec), no el nombre del proyecto; el nombre del proyecto solo decide el paquete y el directorio. (3) **§5 (estado temporal)**: en 0.1 el módulo de ejemplo solo lleva `mod.rs` y `routes.rs`, porque `#[aggregate]`/`#[service]` llegan en 0.2; `rdd g module` completará `domain.rs` y `service.rs`. (4) **§14.1**: `rdd run --memory` exporta `RDD_MEMORY=1` como señal forward-compatible para elegir el backend en memoria cuando exista persistencia. (5) **RF-140/RF-141**: `rdd new` crea `./<kebab-case>`, se niega a sobrescribir sin `--force` y lista sin escribir con `--dry-run`. |
| 0.3.0-draft | 2026-11-07 | **Scaffolding con la convención NestJS.** (1) **§5 se reescribe**: el proyecto pasa de `src/tasks/{mod,domain,service,routes}.rs` al árbol completo por responsabilidad —`config/`, `common/` (11 subcarpetas), `modules/<m>/` (nueve carpetas: controllers, services, repositories, dto, entities, interfaces, mappers, constants, tests), `infrastructure/`, `integrations/`, `shared/`, `tests/`— más `app_module.rs`/`app_controller.rs`/`app_service.rs`, `rustfmt.toml`, `clippy.toml`, `rust-toolchain.toml`, `Dockerfile`, `.env.example` y `.gitignore`. La adaptación de nombres (`x.y.ts`→`x_y.rs`, `__tests__`→`tests`, guiones→`snake_case`, singular de entity/dto) queda fijada en §5. (2) **RF-001 se redefine** y se añaden **RF-002 a RF-007**: árbol completo en `rdd new`, `mod.rs` en cada carpeta-módulo, cabecera documental, regla de singularización, prohibición de generar código que dependa de macros aún no implementadas, y `cargo check` + `tests/acceptance.rs` en verde. (3) **§14.2/§14.3**: el marcador `// rdd:mods` pasa a `src/modules/mod.rs` y `// rdd:modules` queda en `src/main.rs`. (4) **§17 RA-001 a RA-003**: las reglas de importación se expresan por carpeta (`entities/`, `services/`, `controllers/`) en vez de por nombre de archivo suelto. (5) **§21**: se desmarca `rdd new`/`rdd run` hasta cerrar RF-007, y se corrigen las filas de 0.2 que daban por hecho un `Persist` CRUD síncrono con MySQL/MongoDB que contradecía §12 y §4.3; ese código se retiró del árbol. (6) **§6.1/RF-012**: se confirma el retorno `rdd::Result<()>` de `App::run`/`run_on` acordado en 0.2.2, que es lo que exige `run_main` (§8.4). (7) **§5**: `rust-toolchain.toml` no fija `channel` (solo perfil y componentes); el MSRV lo declara `rust-version` en `Cargo.toml`, porque un canal pinned obligaría a descargar otro toolchain y rompería RF-143 sin red. (8) **§14.2**: se fijan los nombres que genera el CLI (`TasksController`, `TasksService`, `TasksRepository`, el puerto `TaskStore`, `Task`, `TaskMapper`, los tres DTOs y `MAX_TITLE_LEN`), el almacén aislado para tests y el mecanismo de `tests/acceptance.rs` (incluir `src/` por `#[path]`, porque un test de integración no puede importar el binario). (9) **§14.3**: el esqueleto de `main.rs` pasa a ser el que genera el CLI —`mod generated;`, configuración desde `src/config/app_config.rs`, `RDD_MEMORY` → `App::in_memory()` y el marcador seguido de `.module(app_module::module())`— y se documenta que la inserción va justo debajo del marcador, conservándolo. (10) **§21**: `rdd g module` pasa de la fase 0.2 a la 0.1, porque RF-001 lo exige y el módulo de ejemplo de `rdd new` sale del mismo generador; mantenerlos en fases distintas habría duplicado el árbol. (11) **§14.2**: el controller de ejemplo lleva los cinco verbos (`list`, `get`, `create`, `update`, `remove`), no solo los tres del boceto inicial. (12) **RF-007 se refuerza**: el proyecto generado debe pasar también `cargo clippy --all-targets -- -D warnings` y `cargo fmt --all -- --check`, y la aceptación lo comprueba tras añadir `task-items`; el scaffold entrega `clippy.toml` y `rustfmt.toml`, así que no puede nacer violándolos. |
| 0.4.0-draft | 2026-11-07 | **Persistencia multi-motor vía adaptadores.** (1) **ADR-10 queda sustituido por ADR-16**: el núcleo ya no depende de `sqlx`; define el puerto `DbAdapter` y cada motor vive en su propio crate (`rdd-postgres`, `rdd-mysql`, y en 0.6 `rdd-mongodb`, `rdd-redis`, `rdd-mssql`). Se añaden **ADR-17** (Redis es adaptador KV y API de caché en el mismo crate) y **ADR-18** (MSSQL con `tiberius-ng` + `bb8`, verificado en Docker). (2) **§2.1/§2.2**: la exclusión de motores distintos de PostgreSQL se retira; pasa a "motores sin adaptador publicado" y se acota lo que sigue fuera (SQLite barato vía `sqlx`; Oracle, Cassandra y DynamoDB no planificados). Prisma sigue siendo solo PostgreSQL (**RF-186**). (3) **§4.1/§4.2/§4.3**: entran los cinco crates de adaptador y `rdd-db-tests`; `sqlx` sale de las dependencias permitidas de `rdd-core` y entra en la lista prohibida junto con `mongodb`, `redis` y `tiberius`. Nuevas **RA-014** (el núcleo no lleva ningún driver en su árbol, verificado en CI como RA-011), **RA-015** (los adaptadores no dependen entre sí ni de ninguna plataforma) y **RA-016** (un adaptador solo se publica si pasa `rdd-db-tests` contra un servidor real). (4) **§12 se reescribe**: `Value`/`Row` neutros, puerto `DbAdapter` object-safe con cuatro operaciones (`get`, `all`, `save`, `delete`) y `Repo<T>` como handle sobre `Arc<dyn DbAdapter>`; `Persist` deja de hablar SQL y pasa a `COLUMNS` + `to_values`/`from_row`. Se rechazan las transacciones en el puerto (§12.3) porque Redis no las honra. (5) **RF-042**: la conversión de errores del driver vive en el crate del motor, nunca en el núcleo. (6) **RF-110 a RF-117**: handle agnóstico, selección por esquema de URL con fallo al arrancar nombrando el crate que falta, upsert nativo atómico, parámetros ligados, quoting por motor, handle nativo opcional, pool en `rdd.toml` y nada de migraciones automáticas. (7) **§12.4/§12.5**: suite `rdd-db-tests` (**RF-180 a RF-182**) y tabla por motor, más **RF-183** (`all()` de Redis es `SCAN`, no un `SELECT`), **RF-184** (KV y caché distinguibles, sin TTL implícito), **RF-185** (un motor nuevo no obliga a tocar el núcleo ni otros adaptadores) y **RF-186**. (8) **§14.2**: transición a 0.2 del scaffold —`TasksRepository` envuelve `Repo<Task>`, `TaskStore` pasa a ser async y `shared()`/`new()` desaparecen en favor de `MemoryBackend`/`TestApp`— sin cambiar el árbol de carpetas. (9) **§15.1**: `[database] provider` pasa a ser informativo para `rdd doctor` y admite los seis valores; la URL sigue viniendo solo del entorno (RF-063). (10) **§17**: RA-001/RA-003 amplían la prohibición a cualquier driver y se añade **RA-007** (`repositories/` es la única carpeta que toca un adaptador). (11) **§21**: la fase 0.2 incorpora el puerto, `MemoryBackend`, `rdd-db-tests`, `rdd-postgres` y `rdd-mysql`, con aceptación contra PostgreSQL real (crear por HTTP, verlo con `psql`, reiniciar y comprobar que sobrevive); se crea la **fase 0.6** para los adaptadores adicionales. (12) **§22**: nuevas verificaciones **V11** (diferencias MySQL en `sqlx`), **V12** (`tiberius-ng`), **V13** (cliente Redis) y **V14** (BSON↔`Value`). |
| 0.4.1-draft | 2026-11-07 | Detalles de implementación del puerto, necesarios antes de escribir `rdd-core`. (1) **§12.1**: `Repo<T>` añade la cota `T::Id: Into<Value>` —`Aggregate::Id` es un tipo asociado libre y el puerto solo habla `Value`—, se fija `Repo::new(Arc<dyn DbAdapter>)` y se documenta que `Repo<T>` implementa `FromContainer` leyendo el valor `Db` que `App::build()` registra, de modo que `#[service]` lo inyecta sin registro por agregado. (2) **§12.6 nuevo**: registro global de adaptadores (`declare`/`install`/`factory_for`) poblado por la fachada, con el mismo razonamiento que RP-012 para la plataforma; es lo que permite nombrar el crate que falta sin que el núcleo conozca ningún motor (RF-185). (3) **RF-118/RF-119 nuevos**: `App::build()` sigue siendo síncrono y sin I/O, y `App::connect().await` resuelve la URL y conecta; `.run()`/`.run_on()` lo llaman antes de componer, así que el fallo de RF-111 ocurre antes de abrir el socket. `.adapter(Arc<dyn DbAdapter>)` inyecta uno ya conectado. Se mantiene `build()` síncrono para no volver async toda la suite de plataformas ni el scaffold. (4) **RF-015**: `.in_memory()` tiene prioridad sobre una URL ya configurada. (5) **§12.1**: las cuatro operaciones de `DbAdapter` llevan una vida explícita común `'a` en todos sus argumentos; con `BoxFuture<'_>` la elisión la ata solo a `&self` y el `async move` del adaptador no puede capturar `table` ni `id`. El trait sigue siendo object-safe. |
| 0.4.2-draft | 2026-11-07 | **App de ejemplo en la raíz: `todo-app-ddd`.** Petición del usuario. (1) **§4.1**: desaparece `examples/todo-app/` y entra `todo-app-ddd/` en la raíz del repositorio, miembro del workspace. La razón es que así `cargo test --workspace` la compila y un cambio en el núcleo que rompa el scaffold se detecta en la misma corrida. (2) **§25 se reescribe entero**: el anexo mostraba un árbol plano `src/tasks/{domain,service,routes,mod}.rs` que contradecía §5 desde 0.3.0-draft, y usaba `Uuid::new()` y macros aún no implementadas. Ahora describe la app real: árbol de §5, `Task` con `Aggregate`+`Persist` escritos a mano hasta que llegue `#[aggregate]` (RF-006), `TasksRepository` envolviendo `Repo<Task>`, `TaskStore` con `async fn` nativo (sin `async_trait`, como `FromRequest`), arranque con `.database(url)` y `.env` no versionado, tabla creada con `migrations/0001_tasks.sql` hasta que `rdd db migrate` exista en 0.4, y la verificación completa contra PostgreSQL real. (3) **§5, §15.1 y §21**: las tres fases que usaban el ejemplo (0.2, 0.5 y 0.6) pasan a nombrar `todo-app-ddd`. |
| 0.4.3-draft | 2026-11-07 | **El puerto gana `id_column`**, descubierto al implementar el segundo adaptador — exactamente el fallo que ADR-15 y `rdd-db-tests` existen para detectar. (1) **§12.1**: `get` y `delete` reciben `id_column: &str` además de la tabla y el id. Un motor SQL necesita el nombre de la columna para el `WHERE` y no puede adivinarlo, porque `Persist::COLUMNS[0]` puede llamarse `task_id` y no `id`; inferirlo de `save` obligaría a guardar antes de poder leer. `Repo<T>` lo pasa desde `T::COLUMNS[0]`; MongoDB y Redis lo ignoran. (2) **§12.1**: el orden de `Row` deja de ser contractual. `all` no recibe la lista de columnas y hace `SELECT *`, así que la fila llega en el orden físico de la tabla; `from_row` lee por nombre y las columnas de más se ignoran. Afirmar el orden de `COLUMNS` habría sido falso para cualquier motor SQL. |
| 0.4.4-draft | 2026-11-07 | **Tipos que `Value` no puede representar**, detectado al escribir el códec de `rdd-postgres`. (1) **RF-187 nuevo**: un adaptador solo decodifica tipos con variante simétrica en `Value`; los demás dan error explícito nombrando columna y tipo. Convertir `TIMESTAMPTZ` a `String` sería una trampa: se lee bien pero al guardar se envía el OID de `TEXT` y PostgreSQL lo rechaza. (2) **§12.5**: la fila de PostgreSQL remite a RF-187. (3) **V15 nueva**: falta decidir si `Value` gana variantes temporal y decimal antes de la fase 0.4. (4) **§25.5**: la tabla `tasks` pierde `created_at TIMESTAMPTZ`, que era incompatible con lo anterior. (5) **§4.2**: `anyhow` entra en las dependencias permitidas de los cinco adaptadores —`Error::internal` lo exige para conservar el error del driver como fuente (RF-042)— y se corrige la dirección de la suite: cada adaptador depende de `rdd-db-tests` como `dev-dependency`, no al revés. (6) **§15.2**: la plantilla de `schema.prisma` pierde `createdAt DateTime` por la misma razón que §25.5 — el código generado desde ese esquema no podría leer la columna hasta que V15 se resuelva. (7) **§12.4**: se fija el mecanismo de RF-181 — el test de integración de cada motor se activa con `RDD_TEST_<MOTOR>_URL`, y el crate crea y destruye su propia tabla de sonda. (8) **§25.4/§25.6**: la instancia local pasa al contenedor `rdd-pg` en el puerto **5433**. En 5432 el servicio nativo de Windows le gana la conexión al proxy de Docker, así que el contenedor es inalcanzable desde el host; ni el servicio nativo ni `todo-pg` se modifican. |
| 0.4.5-draft | 2026-11-07 | Se añade `rdd-sqlite` como adaptador predeterminado para proyectos locales y se actualizan la fachada, el scaffold y las guías. |
| 0.4.6-draft | 2026-11-07 | Se añade `rdd migrate` para aplicar migraciones versionadas de SQLite/PostgreSQL como paso explícito de despliegue (RF-188); el servidor no migra al arrancar. Se fija Rust 1.94 como MSRV por SQLx 0.9. |
| 0.4.7-draft | 2026-11-10 | **Reconciliación del documento con el árbol de cuatro capas y con el código ya escrito.** Tres cambios estaban en el árbol de trabajo sin entrada de registro, lo que violaba §24.2; se documentan aquí junto con las correcciones que dejaban referencias cruzadas obsoletas. (1) **§5/§5.1/§5.2**: el árbol de nueve carpetas por módulo y las capas transversales (`common/`, `shared/`, `integrations/`, `infrastructure/` raíz, `docs/`, `tests/e2e/`) se sustituyen por las **cuatro capas DDD** (`domain/`, `application/`, `infrastructure/`, `presentation/`) y solo carpetas funcionales; **RF-001 se redefine** y RF-002 a RF-006 se ajustan (`.gitkeep` en `migrations/`, cabecera documental por capa, prohibición de placeholders). Sustituye a la decisión 0.3.0-draft. (2) **§11.7 nuevo, RF-105 a RF-109**: middleware `RateLimit` de ventana fija por clave, cabeceras `RateLimit-*`, 429 con Problem Details y `Retry-After`, almacenamiento local acotado con 503 al saturarse y función de clave proporcionada por la app. (3) **§6.3**: las impls de `FromContainer` y `FromRequest` son **por tipo, nunca blanket** —un `impl<T: FromContainer> FromRequest for T` solapa con `Json/Path/Query/Header/Ext` y Rust lo rechaza con E0119 porque no razona en negativo—; mientras `#[service]` no exista (RF-006) el scaffold las escribe a mano, y viven en **`modules/<m>/mod.rs`**, la raíz de composición, no en `application/`. (4) **§14.2**: el estado de 0.2 pasa a ser el **estado actual**, no una transición futura: `Task` con `Uuid` + `Aggregate`/`Persist` a mano, puerto `TaskRepository` async, `TasksRepository` envolviendo `Repo<Task>` sin `static`/`shared()`/`new()`, `TaskResponse` como DTO de salida, `TasksUseCases<R>` **sin tipo por defecto** y el alias `pub type TasksService = TasksUseCases<TasksRepository>;` en `mod.rs`. Se retiran los nombres `TaskStore` y `TaskMapper`. La aceptación del scaffold corre en memoria; el CRUD contra PostgreSQL real es §25.6. (5) **§14.3**: el esqueleto de `main.rs` pasa a ser el que genera el CLI de verdad —sin `mod common/infrastructure/integrations/shared`, con `.database(config::database_config::url())` antes de `RDD_MEMORY` y el respaldo en `FALLBACK_URL` dentro de `config/database_config.rs`— y se documenta que `.database()` no conecta (RF-119). El respaldo sale de `main.rs` para que el archivo sea idéntico con cualquier motor y no dependa de la longitud de la URL para pasar `cargo fmt --check` (RF-007). (6) **§17**: se aclara que RA-001 a RA-003 y RA-007 aplican **por carpeta**, así que `mod.rs` queda fuera y es el único archivo que puede nombrar las cuatro capas; el alias del service evita relajar RA-002 y RA-003. (7) **§25.2/§25.3**: `TaskStore`→`TaskRepository`, fuera `TaskMapper`, `COLUMNS = ["id", "title", "done"]` (sin `created_at`, por V15/RF-187) y el snippet del repositorio pasa a `infrastructure/`, donde RA-007 lo exige. (8) **§4.1**: el `Cargo.toml` del usuario refleja el default real de la fachada, `axum + sqlite`, y declara `uuid` con `v4`+`serde` porque el id del agregado lo es (§7.2). (9) **§14.2/§25.3**: el puerto async declara `fn … -> impl Future<Output = …> + Send` y el adaptador lo implementa con `async fn` —la forma real de `FromRequest`—, porque un `async fn` en el trait no garantiza un futuro `Send` y la plataforma lo exige. (10) **§14.2**: los tests del caso de uso viven en `modules/<m>/mod.rs`, el único archivo que puede nombrar a la vez el adaptador y `MemoryBackend` sin violar RA-002; cada test crea su propio backend (RF-160). (11) **§14.1, RF-189 nuevo**: `rdd new --database <motor>` elige el motor predeterminado del proyecto y deja coherentes la feature de la fachada, `[database].provider`, el `provider` de Prisma y las URLs de respaldo; sin él, `sqlite`. Es lo que permite que §25.1 (`rdd new todo-app-ddd`) cumpla §25.4 (PostgreSQL real) sin editar `Cargo.toml` a mano. (12) **§12.6, RF-191 nuevo**: se documentan las features de la fachada (`axum`+`sqlite` por defecto, una opcional por motor) y se exige que `run_main` pueble el registro con `declare` para los seis esquemas e `install` para los compilados; hasta ahora solo la prosa lo pedía y ningún RF lo verificaba. (13) **§15.1, RF-190 nuevo**: el esquema de `rdd.toml` gana `migrations_dir`, que §14.1 y `rdd migrate` ya usaban pero no estaba documentado, y `provider` pasa a nombrar la feature de la fachada (`postgres`) en vez del token de Prisma (`postgresql`), que queda limitado a §15.2. RF-190 exige que el `rdd.toml` generado sea TOML válido: la plantilla escapaba las comillas dentro de un raw string y emitía `migrations_dir = \"migrations\"`, que ningún parser acepta. (14) **§15.2**: el `provider` del `datasource` sigue a `--database` y se exige emitir el modelo `Task` **sin** `createdAt`, que la plantilla todavía llevaba pese a la decisión 0.4.4-draft y a RF-187. (15) **§16**: la tabla de nombres pasa a plural para el service, el controller y el adaptador (`TasksService`, `TasksController`, `TasksRepository`) y a singular para el agregado, el puerto y los DTOs (`Task`, `TaskRepository`, `TaskResponse`), que es lo que generan §14.2 y el CLI; se añaden las filas que faltaban (casos de uso, puerto, adaptador, DTOs). (16) **§14.3/§25.4**: se corrige «sin `.env` arranca en memoria», que era falso desde que `main.rs` tiene URL de respaldo; solo `RDD_MEMORY=1` fuerza memoria (RF-015). (17) **§13.6**: se marca como pendiente de reconciliar en 0.4 — el ejemplo usa `sqlx::FromRow`/`::rdd::Table` en vez de `Persist` (RA-014) y lleva `created_at` (RF-187). (18) **§5.2/RF-007**: se fija el mecanismo que faltaba — el generador DEBE formatear con `rustfmt` los `.rs` que escribe, porque el ancho de las firmas depende del nombre del módulo y ninguna plantilla fija pasa `cargo fmt --check` con `tasks` y con `task-items` a la vez. Lo detectó el test de aceptación: seis diffs de formato que 142 tests del workspace no veían, más un `E0716` en `tests/acceptance.rs` y dos `unused_imports` en los re-exports de `domain/mod.rs` que nadie consumía (de ahí la regla de importación de §14.2). |
| 0.5.0-draft | 2026-11-10 | **Demo autenticado en `example/`, `rdd-cors` especificado de verdad y ningún archivo generado en blanco.** Petición del usuario: una TODO app con JWT y autorización a modo de demo, usando CORS y `RateLimit`, con un snippet por archivo para que nada quede vacío. (1) **§26 nuevo**: anexo del demo `example/todo-app`, generado por el CLI con `--database sqlite`, con los módulos `users` y `tasks`, JWT y roles **a nivel de aplicación** sobre el mecanismo de middlewares ya existente (`JwtMiddleware` global que **identifica sin rechazar**, `RequireAuth` de controller que devuelve 401, `Ext<Session>` en el handler y `RequireRole` de ruta montado con `#[middleware(...)]` que devuelve 403). El desdoble identificar/exigir lo fuerza **RF-080**: el orden es global → módulo → controller → ruta, así que un JWT global que rechazara dejaría fuera el login y `/health`, y uno de controller correría después del `RateLimit` global, que se quedaría sin identidad para su clave (RF-109). `src/middleware/` y `src/config/jwt_config.rs` añadidos por el demo y no por el CLI, secretos solo por entorno (RF-063, RN-030), `argon2` para contraseñas y `jsonwebtoken` para tokens —dependencias del demo, no del núcleo—, orden `CORS → JWT → RateLimit → módulo → RequireAuth → RequireRole → handler` con el preflight respondido por CORS antes de nada, `owner_id` en `tasks` y filtrado por dueño en el caso de uso (acceso cruzado responde **404, no 403**, para no filtrar existencia), y ocho comprobaciones de aceptación en §26.6. Se explica por qué compartir `Session`/`Role` entre el middleware transversal y `modules/users/` es legal: **RA-004** permite la API pública que `users/mod.rs` re-exporta, y `src/middleware/` está fuera de `modules/`, así que RA-001 a RA-003 y RA-007 no aplican. (2) **§2.2**: la fila «Autenticación completa» sigue excluyendo un crate `rdd-auth`, pero ahora remite a §26 como el camino soportado hoy; el framework no gana código de autenticación. (3) **§25.1/§25.2/§25.8**: se aclara que `todo-app-ddd` (raíz, PostgreSQL) es el banco de pruebas de la fase 0.2 y `example/todo-app` es el demo de aprendizaje, que su única diferencia con un proyecto recién generado es `.env`, que la migración inicial la genera el CLI (RF-192), y que el CORS se monta con `Cors::from_config()?`. (4) **RF-193 nuevo**: los ejemplos de `example/` DEBEN ser miembros del workspace y pasar `cargo test --workspace`, clippy `-D warnings` y fmt `--check`; fuera del workspace se pudren sin que nada lo detecte. (5) **§11.5 reescrito**: el snippet anterior encadenaba setters sobre `Cors::new()` mientras RF-092 exigía rechazo «en la construcción», dos cosas incompatibles. Ahora hay **dos tipos**: `Cors::new()` devuelve un builder acumulativo y `.build()` devuelve `Result<Cors, CorsConfigError>`; solo el `Cors` validado acepta `App::middleware`. `allow_origin` es repetible, `permissive()` devuelve `Cors` directamente y avisa en release (RF-091), y `from_config()` lee la sección `[cors]` del `rdd.toml` del directorio actual: **sin esa sección equivale a `Cors::new().build()`, o sea denegar todo**, nunca abrir por defecto. RF-090/RF-092/RF-093 se ajustan a esa forma y §15.1 gana `expose_headers`. (6) **§4.2**: `serde`, `toml` y `tracing` entran en las dependencias permitidas de `rdd-cors` y `rdd-logger`, porque RF-151 les manda leer su propia sección de `rdd.toml` y el núcleo no lleva parser de TOML (RA-014); **RF-095** se reescribe para decir «solo `rdd-core` entre los crates del framework», que es lo que RA-011 y ADR-13 protegen de verdad — ninguna plataforma ni Tower. (7) **RF-003/RF-004 reescritos**: ningún `.rs` generado puede quedar vacío ni ser solo cabecera; o tiene código funcional —declarar submódulos cuenta— o lleva un snippet de ejemplo. `src/generated/mod.rs`, cuyo código llega en 0.4, lleva un snippet **documental** en un bloque `ignore` de lo que emitirá el generador y no código que dependa de APIs sin implementar (RF-006); la otra excepción nombrada es `src/modules/mod.rs` con `--no-example`, cuyo contenido es el marcador `// rdd:mods` donde inserta `rdd g module`. `migrations/` lleva la migración inicial con módulo de ejemplo y `.gitkeep` solo con `--no-example`, única excepción porque git no trackea directorios vacíos. (8) **RF-192 nuevo**: con módulo de ejemplo, `rdd new` DEBE generar `migrations/0001_tasks.sql`, de modo que `rdd migrate` funciona sin editar SQL a mano; ninguna columna temporal hasta que se resuelva V15 (RF-187). El DDL resulta ser el mismo para SQLite y PostgreSQL (`id UUID`, `done BOOLEAN`): `rdd-sqlite` decodifica por nombre de tipo declarado, así que declarar `TEXT`/`INTEGER` —lo que la afinidad de SQLite permitiría— haría llegar `Value::Text`/`Value::I64` a un `from_row` que espera `Uuid`/`Bool`. Lo delató el `example/todo-app` que ya funcionaba y la suite de conformidad de `rdd-sqlite`. (9) **§21**: se añaden las dos casillas pendientes de 0.1 que salen de (7) y (8), y la de 0.3 con el demo y RF-193; la aceptación de 0.3 incorpora las ocho comprobaciones de §26.6. (10) **§26.2/§26.3/§26.5, decisiones que faltaban para poder escribir el código**: `RegisterDto` no lleva `role` —elegirlo en el cliente sería una escalada de privilegios—, así que el registro nace `user` salvo que el correo coincida con `ADMIN_EMAIL`, la tercera variable que lee `jwt_config.rs` y la única vía de bootstrap del admin; sin ella nadie es admin y la comprobación 4 de §26.6 solo verifica su mitad 403. El codec de tokens es el puerto `TokenCodec` (`issue` + `verify`) con un solo `Claims`, publicado por `users/mod.rs` para que `src/middleware/jwt.rs` lo importe por la vía de RA-004: dos copias del `Claims` derivarían en silencio. `0002_users.sql` añade `owner_id` con `ALTER TABLE`, seguro porque `rdd migrate` lleva la cuenta en `_sqlx_migrations`, y `email` es `UNIQUE` para que la carrera entre dos registros la resuelva la base y el adaptador la traduzca a 409 (RF-042). Y se separan las dos autorizaciones: `RequireRole` decide si la identidad puede ejecutar la operación, el caso de uso si el recurso es suyo — un admin tampoco borra tareas ajenas, recibe 404. (11) **§26.3, los snippets pasan a ser el código real**: `CorsConfigError` y `RateLimitConfigError` no tienen `From` hacia `rdd::Error`, así que el `?` lleva `map_err(|err| Error::Internal(err.into()))` —son fallos del operador, no del cliente (RF-041)—; el codec se construye una vez en `main.rs` con `modules::users::tokens()` y se pasa a `users::module(tokens)`, que lo registra como singleton, porque `std::env::set_var` es `unsafe` en edition 2024 y el workspace lo prohíbe, de modo que un test no puede inyectar `JWT_SECRET` por el entorno; y los handlers reenvían `session.id` al caso de uso (`list_of`, `remove_of`) en vez de dejar que el dueño venga en el DTO. Dos hallazgos de la aceptación quedan fijados: **`POST /auth/login` necesita `status = 200` explícito**, porque el 201 por omisión del verbo contradice la comprobación 2 de §26.6 (entrar no crea un recurso), y **`Vary` sale en minúsculas** —`HeaderName::as_str()` siempre lo está—, así que comprobarlo exige comparar sin distinguir mayúsculas. Por último, `argon2` habilita `password-hash/rand_core` pero **no** `rand_core/getrandom`: sin declarar `password-hash` con esa feature en el workspace, `OsRng` no existe y no se puede generar la sal. (12) **RF-063 y §5**: el `.gitignore` generado excluye también `*.db`, `*.db-shm` y `*.db-wal` cuando el motor es SQLite. Lo delató la aceptación en vivo de §26.6: `rdd migrate` crea `<paquete>.db` en la raíz del proyecto (RF-192) y el `.gitignore` anterior solo cubría `.env`, `target/` y `*.log`, así que la base con las cuentas y las tareas del demo quedaba versionable. Con PostgreSQL no se añaden esas líneas porque no hay archivo local. |
| 0.6.0-draft | 2026-11-11 | **Tiempo real opcional: puerto de actualización en el núcleo y crate `rdd-socket`.** Petición del usuario: soporte real de WebSocket, como lib o dentro del core. Se resolvió **lib + puerto**: el núcleo decide el handshake y la plataforma transporta. (1) **§2.1/§2.2**: WebSocket sale de la lista de exclusiones y entra como fase 0.8 opcional; siguen fuera el tiempo real distribuido (broker, varios procesos) y el streaming de cuerpos (ADR-12). (2) **ADR-19 nuevo**: `SocketMessage`/`SocketConnection`/`SocketContext`/`SocketHandler`/`UpgradeDef`/`Negotiation` como puerto neutral; `rdd-axum` traduce tramas con la feature `ws`; salas y presencia en `rdd-socket`. Descartados: WebSocket dentro del núcleo con Axum (rompe RA-011 y ADR-12), hub acoplado a Axum (rompe la portabilidad de ADR-11), broker externo desde 0.8 (§2.2) y tratar el canal como `Request`/`Response`. (3) **§4.1/§4.2/§4.3**: entra `rdd-socket` con dependencias neutrales (`rdd-core`, `serde`, `serde_json`, `bytes`, `tokio`, `tracing`, `thiserror`); `rdd-axum` suma la feature `ws`; `rdd-platform-tests` suma un cliente WS como `dev-dependency`; nueva **RA-017** (ni `rdd-socket` ni `rdd-core` arrastran plataformas, Tower ni `tokio-tungstenite`). (4) **§4.4**: `Limits` gana `socket_message_limit_bytes` (1 MiB) y `socket_outbound_queue` (64); `HttpApp` gana `upgrades` y `negotiate`; `Platform` gana `supports_upgrades()` con `false` por defecto; nuevas **RP-023 a RP-027** (montaje o fallo al arrancar y 501 en `dispatch`; handshake por la cadena global sin cambio de protocolo si se rechaza; transporte sin semántica; 1001 al apagar con `shutdown_grace`; 501 y exención de C-13..C-16 en plataformas sin transporte). El soporte por plataforma evita romper `rdd-hyper`, que puede seguir declarando `false`. (5) **§4.5**: nuevos casos **C-13 a C-16** (handshake 101 con parámetros de ruta y `authorize`; rechazo 401 sin 101; eco de texto, binario, ping/pong y cierre 1000; 1009 por tamaño y 1013 por cliente lento). RP-021/RP-027 acotan su aplicación. (6) **§10.4 nuevo**: contrato del canal, orden del handshake y **RF-194 a RF-199** —registro y ruta fuera del 404/405; contexto con parámetros, contenedor y extensiones; límites y cierres; mensajes sin invención; autorización antes del 101; códigos 1000/1001/1011 y `panic` aislado—. Los canales se declaran en `App`, no en módulos, y esta fase no aplica prefijo. (7) **§10.5 nuevo**: hub con salas, `Subscription` con `Lagged`, `Payload` y presencia, y **RF-200 a RF-204**; se documenta que el hub es local al proceso, sin historial ni persistencia, y que la presencia es el conjunto de suscripciones vivas. (8) **§12.6**: la fachada gana la feature opcional `socket`, que activa `rdd-socket` y la feature `ws` de `rdd-axum` y re-exporta el hub; el hub no tiene `register`. (9) **§21**: nueva **fase 0.8** con el demo `/ws/tasks` sobre `example/todo-app` y aceptación de dos clientes, 401 sin 101 y 1001 al apagar; la fase 0.5 aclara que C-13..C-16 no aplican a `rdd-hyper`. (10) **§22**: **V16** (feature `ws` de Axum: MSRV, API y disponibilidad offline de `tokio-tungstenite`, que el registro local no tiene) y **V17** (cliente WS de la suite y medición del hub con 1000 conexiones). (11) **§4.6**: costos asumidos del hub local y del puerto de actualización. |
| 0.8.0-draft | 2026-11-11 | **MCP sobre Streamable HTTP (`/mcp`).** El protocolo de 0.7 no cambia; se añade el transporte remoto que ADR-21 dejó como fase futura. (1) **§2.1/§2.2**: MCP por HTTP entra como fase 0.9; siguen fuera el montaje en plataformas distintas de `rdd-axum`, `GET /mcp`, la reanudación con `Last-Event-ID`, las sesiones distribuidas, el batching y las versiones `2025-03-26`/`2024-11-05` por HTTP. (2) **§4.1/§4.2/§4.3**: `rdd-axum` gana la feature `mcp-http` y es el único que puede depender de `rdd-mcp`; nueva **RA-020** (la dependencia va en una sola dirección y `rdd-hyper` no arrastra `rdd-mcp`). (3) **§4.4**: `Prepared` y `HttpApp::prepare` como punto de entrada fuera de la tabla de rutas; nuevas **RP-028** (globals + contenedor sin reordenar la cadena) y **RP-029** (el montaje respeta RP-006, no interpreta JSON-RPC y se prueba con M-10 a M-15). `dispatch` no sirve `/mcp`. (4) **§10.6/§10.7**: `ToolContext::ext` y `serve_stdio_with`/`serve_io_with`, para que la identidad llegue por contexto; el comportamiento por stdio no cambia salvo que ahora puede sembrar extensiones. (5) **§10.8 nuevo**: `McpHttp`, `McpHttpConfig`, `McpHttpResponse`, `SseStream`, `AxumPlatform::mcp`, tabla de estados y **RF-222 a RF-232** (montaje y choque de rutas; sesión con `Mcp-Session-Id`, TTL y tope; POST único con `Content-Type`/`Accept`; versiones `2025-11-25`/`2025-06-18`; SSE con progreso y sin reanudación; cancelación entre POSTs; `Origin` + `authorize` + identidad por contexto; tope de 64 en vuelo y apagado; `Cache-Control: no-store` y sesión fuera de los logs; demo `--mcp-http`; casos M-10 a M-16). (6) **§12.6**: feature `mcp-http = ["mcp", "axum/mcp-http"]` y re-export de `McpHttp`. (7) **§20**: suite M-10 a M-16 contra un servidor real y el demo. (8) **§21**: fase 0.9 con aceptación de dos usuarios, 401/403, SSE, cancelación, DELETE y RA-018/RA-020. (9) **§22**: **V20** (origen del `Stream` para SSE y desconexión del cliente) y **V21** (clientes MCP reales sobre HTTP). (10) **§23**: **ADR-23** (semántica neutral + montaje en la plataforma), **ADR-24** (sesiones en memoria, sin GET ni reanudación, versiones acotadas) y **ADR-25** (identidad en `ToolContext`). (11) **§26.7/§26.8**: las tools leen `Session` de `ctx`, el modo `--mcp` la siembra desde `MCP_OWNER_ID` y el modo `--mcp-http` monta `/mcp` con la receta JWT y `authorize`. |
| 0.10.0-draft | 2026-11-11 | **Explorer profesional y documento público configurable.** Petición del usuario: un explorer tipo Apollo Sandbox con Vue + shadcn y paleta de GitHub. (1) **ADR-29** se enmienda: el explorer pasa de HTML a mano a una app Vue 3 + TypeScript + Tailwind + shadcn-vue + CodeMirror compilada con Vite a un único HTML inline, commiteado y embebido con `include_str!`; el runtime sigue sin CDN ni `eval` y la CSP no cambia. (2) **RF-239/241/242**: `authorize` exime solo el documento cuando `public_explorer(true)` (por defecto `false`); el explorer gana esquema/documentación por introspección, autocompletado, variables/cabeceras, respuesta, SSE e historial con tema Primer claro/oscuro. (3) **G-06/G-08/G-09** cubren el HTML único y el documento público; el demo activa `public_explorer(true)`. (4) **§21**: fase 0.11 con aceptación en navegador. (5) **§22**: **V24** (tamaño, CSP y reproducibilidad del bundle). (6) **§26.9**: el demo monta el explorer público y las operaciones siguen con JWT. |
| 0.10.1-draft | 2026-11-11 | **El explorer adopta el sistema de diseño del sitio público.** Petición del usuario: alinear la UI con el design system de la documentación. (1) **RF-241** cambia la paleta Primer por «oxide forge»: neutros cálidos, óxido `#ff5a1f`, ámbar `#ffb347`, verde ácido `#a3e635`, arco `#4f9dff` y magenta `#ff3d7f`; tipografías Space Grotesk/Inter/JetBrains Mono con degradación a fuentes del sistema, sin descargas externas. (2) **§21/fase 0.11**: la casilla pasa a exigir tema oscuro por defecto y variante clara; el documento sube a `0.10.1-draft`. (3) El resaltado de CodeMirror deja de depender de `@uiw/codemirror-theme-github` y pasa a un tema propio que consume las variables CSS del design system, de modo que el cambio claro/oscuro es inmediato y el artefacto sigue siendo un único HTML sin red ni `eval`. |
| 0.10.2-draft | 2026-11-11 | **Tab indenta y acepta la sugerencia del editor.** Petición del usuario: el editor de CodeMirror no indentaba al tabular y el autocompletado debía funcionar. (1) **RF-241**: el editor DEBE indentar la línea o la selección con Tab, desindentar con Shift+Tab y aceptar la sugerencia activa con Tab cuando el desplegable está abierto; además autocompleta al escribir y con Ctrl+Espacio. (2) **§21/fase 0.11**: la casilla del editor incorpora Tab; el documento sube a `0.10.2-draft`. (3) El cambio vive en la extensión de teclas del explorer y no altera el artefacto autocontenido ni la CSP. |
| 0.11.0-draft | 2026-11-12 | **Documentación OpenAPI (`/api-docs`) y benchmarks reproducibles.** Petición del usuario: documentar por HTTP con una UI del mismo stack y tema que el explorer, y publicar un menú de rendimiento con gráficos. (1) **§2.1/§2.2**: OpenAPI entra como fase 0.12 opcional; siguen fuera la generación automática desde controllers, Swagger UI/Redoc desde CDN y el benchmark como compuerta de CI. (2) **§4.1/§4.2/§4.3/§4.4**: entran `rdd-openapi` (neutral, sin plataformas) y `rdd-bench` (herramienta interna); `rdd-axum` gana la feature `openapi`; nueva **RA-022** (solo `rdd-axum` depende de `rdd-openapi` y `rdd-hyper` no lo arrastra) y **RP-032** (el montaje `/api-docs` valida el documento al arrancar, no interpreta la UI y se prueba con O-01 a O-06). (3) **§10.10 nuevo**: modelo OpenAPI 3.1, `OpenApiBuilder`, `OpenApi::validate`, `OpenApi::check_routes`, `OpenApiHttp`, `OpenApiHttpConfig`, `AxumPlatform::openapi` y **RF-245 a RF-252** (modelo y validación; montaje con alias y JSON; solo `GET` con 405/404/413; validación bidireccional de rutas; `authorize` con `public_docs`; configuración; UI Vue 3 + TS estricto + Tailwind + shadcn-vue con el tema oxide forge, autocontenida y *Try it* del mismo origen; feature de la fachada). (4) **§12.6**: feature `openapi = ["dep:rdd-openapi", "rdd-axum/openapi"]` y re-export como `rdd::openapi`. (5) **§20**: suites O-01 a O-06 y la metodología de `rdd-bench` con **RF-253** (arnés HTTP/WS con p50/p95/p99 y entorno) y **RF-254** (informe y página idempotentes). (6) **§21**: fase 0.12 con aceptación de UI, JSON, 405, validación al arrancar y informe sin errores; criterio transversal de RA-022. (7) **§22**: **V25** (bundle, CSP, escape del documento embebido y reproducibilidad de la UI) y **V26** (estabilidad de percentiles y ausencia de fugas en el arnés). (8) **§23**: **ADR-30** (documento compuesto por la app y UI embebida, en vez de macro, CDN o YAML estático) y **ADR-31** (benchmark interno reproducible, no compuerta de CI). (9) **§26.9/§26.10**: el demo acumula `--mcp-http`, `--graphql` y `--openapi`, y documenta las diez rutas con su documento, su montaje y su configuración. (10) **Sitio**: `docs/benchmark.html`, `docs/assets/benchmarks.json`, `scripts/build-benchmark-page.mjs`, el ítem *Benchmark* en nav, buscador, portada, sitemap y `llms.txt`. (11) **UI**: el cuerpo del *Try it* se edita con CodeMirror —resaltado de JSON e indentación automática y con `Tab`/`Shift-Tab`, igual que el explorer—. El documento sube a `0.11.0-draft`. |
| 0.12.0-draft | 2026-11-12 | **Archivos estáticos (`rdd-static`) sin *hot reload*.** Petición del usuario: implementar solo el módulo de archivos estáticos y dejar la recarga en caliente fuera del desarrollo. (1) **§2.1/§2.2**: los archivos estáticos entran como fase 0.13 opcional; se excluyen explícitamente el *hot reload*/watcher, el empaquetado de assets en el binario y su transformación. (2) **§4.1/§4.2/§4.3/§4.4**: entra `rdd-static` (neutral: `rdd-core`, `anyhow`, `bytes`, `mime_guess` y `tokio` con `fs`); `rdd-axum` gana la feature `static-files`; nueva **RA-023** (solo `rdd-axum` depende de `rdd-static` y `rdd-hyper` no lo arrastra) y **RP-033** (el montaje ejecuta `prepare`, no interpreta la ruta y devuelve el 404 canónico sin repetir la cadena global). (3) **§10.11 nuevo**: `StaticFiles`, `StaticFilesConfig`, `AuthorizeFn`, la resolución con decodificación previa al corte de segmentos, la canonicalización bajo la raíz, el MIME con `charset` textual, ETag/304, la caché `no-cache`/`immutable`, el índice, el SPA acotado, `dotfiles` y **RF-255 a RF-260**. (4) **§12.6**: feature `static-files = ["dep:rdd-static", "rdd-axum/static-files"]` y re-export como `rdd::static_files`. (5) **§20**: suite S-01 a S-08 contra un servidor real y el demo. (6) **§21**: fase 0.13 con aceptación de página, assets, `HEAD`, 304, traversal bloqueado, 404 canónico y montajes inválidos; criterio transversal de RA-023. (7) **§22**: **V27** (lectura mientras se reescribe el archivo, resolución del ETag, cobertura de `mime_guess` y enlaces que escapan en Windows). (8) **§23**: **ADR-32** (disco + crate neutral + montaje, frente a `ServeDir`, embeber, watcher o bundler). (9) **§26.2/§26.11**: el demo acumula `--static`, sirve `client/` en `/site` con `STATIC_*` y sus tests S-08. El documento sube a `0.12.0-draft`. |
| 0.13.0-draft | 2026-11-12 | **Trabajos en segundo plano (`rdd-jobs`) con SQLite primero.** Petición del usuario: trabajar con workers y colas usando SQLite, sin perder el foco de Redis para después. (1) **§2.1/§2.2**: los trabajos entran como fase 0.14 opcional; se excluyen Redis como backend de colas, los brokers externos, exactly-once y el cron/prioridad/cancelación. (2) **§4.1/§4.2/§4.3/§4.4**: entra `rdd-jobs` (neutral: `rdd-core`, `serde`, `serde_json`, `tokio`, `tracing`, `anyhow`); `rdd-sqlite` gana la feature `jobs`; nueva **RA-024** (solo `rdd-sqlite` depende de `rdd-jobs`, y `rdd-hyper` no lo arrastra). (3) **§10.12 nuevo**: `Job`, `JobId`, `Queue`, `Worker`, `WorkerConfig`, `JobContext`, `InMemoryQueue`, la semántica at-least-once con lease, reintentos con espera exponencial, dead-letter e idempotencia de encolado, `SqliteQueue` con `SCHEMA`/WAL/`busy_timeout`/`UPDATE … RETURNING` y **RF-261 a RF-268**. (4) **§12.6**: features `jobs = ["dep:rdd-jobs"]` y `jobs-sqlite = ["jobs", "sqlite", "rdd-sqlite/jobs"]` con re-export como `rdd::jobs`. (5) **§20**: suite J-01 a J-08 en proceso y contra el demo. (6) **§21**: fase 0.14 con aceptación de idempotencia, reintentos, lease, dead-letter, apagado, durabilidad y demo asíncrono; criterio transversal de RA-024. (7) **§22**: **V28** (`UPDATE … RETURNING`, WAL y `busy_timeout` en dos procesos, resolución del reloj, durabilidad tras kill y clave única nula). (8) **§23**: **ADR-33** (SQLite durable con puerto neutral y Redis después, frente a Redis desde el inicio, memoria, broker o crate de terceros). (9) **§26.2/§26.9/§26.12**: el demo gana `--worker`, la migración `0003_jobs.sql`, `config/jobs_config.rs`, el módulo `worker/` y la completación asíncrona con 202; sin `--worker` la ruta sigue síncrona. El documento sube a `0.13.0-draft`. |
| 0.13.1-draft | 2026-11-12 | **La fachada se publica como `rdd-framework`.** Petición del usuario: publicar la librería en crates.io. El nombre `rdd` está ocupado por otro crate, así que (1) **§4.1**: el paquete de la fachada pasa a llamarse `rdd-framework` y mantiene `[lib] name = "rdd"`, de modo que las rutas `::rdd::...` que generan las macros (RA-013) y todos los `use rdd::...` siguen valiendo. (2) **§4.1**: los snippets de instalación declaran `rdd = { package = "rdd-framework", version = "..." }`; el alias conserva el nombre corto y `rdd new` lo genera así. (3) El `repository` del workspace apunta al repositorio real y los crates publicables llevan su `LICENSE`. El documento sube a `0.13.1-draft`. |
| 0.10.4-draft | 2026-11-11 | **Las raíces GraphQL del demo se separan por archivo.** Petición del usuario: mutaciones, consultas y tipos estaban mezclados en `app_graphql.rs`. (1) **§26.9**: las raíces viven en `src/graphql/{query,mutation,subscription}.rs` y `mod.rs` solo reexporta; la macro emite un `impl GraphqlRoot` por bloque anotado, así que no puede haber dos sobre la misma raíz y publicar raíces por módulo exigiría cambiar la macro y enmendar RF-240. (2) `CreateTaskInput` baja a `modules/tasks/presentation/task_graphql.rs` junto a `Task` y el módulo lo reexporta (RA-004): el contrato GraphQL lo publica el módulo dueño. (3) El demo pasa a `mod graphql;` y `.query(graphql::Query)`, sin cambios de comportamiento. El documento sube a `0.10.4-draft`. |
| 0.10.3-draft | 2026-11-11 | **El montaje de `/graphql` se configura por entorno.** Petición del usuario: ver dónde se configuran `path`, `explorer`, `public_explorer` y `max_depth`. (1) **§26.9**: el bloque `--graphql` de `main.rs` consume `config/graphql_config.rs`, que expone `GRAPHQL_PATH`, `GRAPHQL_EXPLORER`, `GRAPHQL_PUBLIC_EXPLORER` y `GRAPHQL_MAX_DEPTH` con los valores que antes estaban fijos; el demo mantiene el explorer público para G-09 y en producción se desactiva con `GRAPHQL_EXPLORER=false` o se protege con `GRAPHQL_PUBLIC_EXPLORER=false`. (2) El README del demo documenta las cuatro variables y el listado de argumentos del binario (`--mcp`, `--mcp-http`, `--graphql` y `--explorer-token`), y la guía de la CLI documenta `rdd run --memory` y el reenvío tras `--`. El documento sube a `0.10.3-draft`. |
| 0.9.0-draft | 2026-11-11 | **GraphQL opcional (`/graphql`): consultas, mutaciones, suscripciones y explorer.** Petición del usuario. Se resuelve con un motor propio, macros y SSE, por las mismas razones de portabilidad que MCP. (1) **§2.1/§2.2**: GraphQL sale de la lista de exclusiones y entra como fase 0.10 opcional, sobre el mismo `HttpApp` y el mismo contenedor; siguen fuera SDL, directivas propias, interfaces, uniones, enums, `@defer`/`@stream`, batching, consultas persistidas y el subprotocolo `graphql-transport-ws`. (2) **§4.1/§4.2/§4.3**: entra `rdd-graphql` con dependencias neutrales (`rdd-core`, `serde`, `serde_json`, `bytes`, `tokio`, `tokio-util`, `tracing`, `thiserror`, `anyhow`); `rdd-axum` gana la feature `graphql`; nueva **RA-021** (la dependencia va en una sola dirección, el motor no arrastra plataformas ni WebSocket y `rdd-hyper` no arrastra `rdd-graphql`). (3) **§4.4**: nuevas **RP-030** (el montaje `/graphql` ejecuta `prepare`, no interpreta el documento y se prueba con G-01 a G-09) y **RP-031** (el stream SSE sale del motor y la plataforma solo lo vuelca; desconectar cancela; sin reintento ni WebSocket). **§4.5**: la suite G no añade casos C. (4) **§8.7**: diagnósticos **RDD0501** (tipo o firma no soportada) y **RDD0502** (nombre duplicado o reservado). (5) **§10.9 nuevo**: `Schema`, `SchemaBuilder`, `GraphqlContext`, `GraphqlRequest`, `GraphqlStream`, `GraphqlHttp`, `GraphqlHttpConfig`, `GraphqlHttpResponse`, `SseStream` y `AxumPlatform::graphql`, con el subconjunto del documento, la forma de `errors`, la introspección, el formato `graphql-sse` y **RF-233 a RF-244** (montaje y choque de rutas; POST/GET con su tabla de estados; subconjunto del documento con `max_depth`; validación, ejecución y burbujeo de `null`; introspección; SSE con `next`/`complete` y cancelación; `authorize` e identidad por `ext`/`get`/`resolve`; macros con RDD0501/RDD0502; explorer embebido con CSP; configuración; feature de la fachada; validación del esquema y errores internos). (6) **§12.6**: feature `graphql = ["dep:rdd-graphql", "rdd-axum/graphql"]` y re-export como `rdd::graphql`. (7) **§20**: suite G-01 a G-09 contra el motor y un servidor real. (8) **§21**: fase 0.10 con aceptación de dos usuarios, 401 en explorer y suscripción, explorer sin red, SSE y errores con `locations`/`path`. (9) **§22**: **V22** (clientes GraphQL reales e introspección/GET/SSE) y **V23** (expansión de macros y coste de `max_depth`). (10) **§23**: **ADR-26** (motor propio), **ADR-27** (macros en vez de SDL), **ADR-28** (suscripciones solo por SSE) y **ADR-29** (explorer propio embebido). (11) **§26.9**: el demo monta `/graphql` con JWT, un esquema sobre los casos de uso, una suscripción sobre `TaskFeed` filtrada por dueño y el explorer. |
| 0.14.0-draft | 2026-11-13 | **Subida de archivos (`rdd-upload`) para AWS S3, Azure Blob y GCS.** Petición del usuario: un módulo de subida con los tres adaptadores, configurable por constructor o por entorno. (1) **§2.1/§2.2**: la subida entra como fase 0.15 opcional; se excluyen multiparte, reanudación, URLs prefirmadas, listado y administración de buckets, identidades de nube (IMDS, managed identity, OAuth2/ADC), SDKs oficiales y reintentos automáticos. (2) **§4.1/§4.2/§4.3**: entra `rdd-upload` (neutral: `rdd-core`, `bytes`, `tokio`, `tracing`, `anyhow`, `thiserror` y `percent-encoding` para codificar `ObjectKey`; con las features de nube, `hyper`/`hyper-util` como **cliente**, `hyper-rustls` con `rustls` y `webpki-roots`, `http`, `http-body-util`, `hmac`, `sha2`, `hex`, `base64` y `chrono`); nueva **RA-025** (sin plataformas, Tower, drivers ni SDKs, y ninguna plataforma arrastra `rdd-upload`). (3) **§10.13 nuevo**: puerto `ObjectStorage` (`put`/`get`/`head`/`delete`), `ObjectKey` con traversal bloqueado, `ObjectMeta`, `PutOptions`, `StoredObject`, `Secret` redactado, `MemoryStorage`, `S3Storage`/`S3Config`, `AzureBlobStorage`/`AzureBlobConfig` y `GcsStorage`/`GcsConfig`, las tablas de variables `AWS_*`/`AZURE_STORAGE_*`/`GCS_*`, la precedencia constructor > entorno > defecto no secreto y el protocolo de firma de cada nube; **RF-269 a RF-277**. (4) **§12.6**: features `upload`, `upload-aws`, `upload-azure` y `upload-gcs` con re-export como `rdd::upload`, sin montaje en el router ni en `run_main`. (5) **§20**: suite U-01 a U-08 (memoria, claves, vectores de firma, configuración, emuladores opcionales y demo). (6) **§21**: fase 0.15 con aceptación de vectores, precedencia, secretos, demo y RA-025. (7) **§22**: **V29** (cliente `hyper-rustls`/`rustls` con `ring` fuera del lockfile actual) y **V30** (canonicalización exacta de las tres firmas y validación con emuladores). (8) **§23**: **ADR-34** (puerto neutral y firmas propias, sin SDKs; se descartan SDKs, un crate por proveedor, `reqwest`/`object_store`, montar `/upload` y prefirmadas/multiparte desde el inicio). (9) **§26.2/§26.13**: el demo gana `--upload`, el módulo `files`, `config/upload_config.rs`, `UPLOAD_DRIVER`/`UPLOAD_MAX_BYTES` y las rutas `POST/GET/DELETE /files` con aislamiento por dueño. (10) **RF-054/RF-278**: la lista de extractores gana `Bytes` para el cuerpo binario en memoria, que es lo que necesita `POST /files`; la respuesta binaria no entra en esta fase. El documento sube a `0.14.0-draft`. |
| 0.15.0-draft | 2026-11-14 | **Captura de errores estilo Sentry (`rdd-catch`) con dashboard, Redis y webhooks.** Petición del usuario: un módulo de captura con DSN, tags, scopes, versión y entorno, dashboard `/rdd-catch` con métricas y gráficos, webhooks de salida, SQLite como store por defecto —sin cerrar los demás adaptadores de BD— y Redis configurable por conexión o instancia. (1) **§2.1/§2.2**: la captura entra como fase 0.16 opcional; se excluyen el protocolo Envelope y el SDK/servidor de Sentry, source maps y simbolización, alertas/equipos/cuentas, rendimiento/trazas/replay/feedback, Redis Cluster/Sentinel/`rediss://`, la entrega garantizada de webhooks y la captura automática de excepciones del lenguaje. (2) **§4.1/§4.2/§4.3**: entra `rdd-catch` (neutral: `rdd-core`, `serde`, `serde_json`, `bytes`, `tokio`, `tracing`, `anyhow`, `thiserror`, `uuid`, `sha2`, `hex`; con `redis`, el cliente RESP propio; con `http`/`webhook`, el cliente `hyper` + `hyper-rustls`); `rdd-axum` gana la feature `catch`; nuevas **RA-026** (dirección única, sin plataformas, Tower, drivers ni SDK de Sentry) y **RP-034** (el montaje `/rdd-catch` ejecuta `prepare`, no interpreta el evento y se prueba con K-09/K-10). (3) **§10.14 nuevo**: `Catch`, `Dsn`, `CatchConfig`, `Scope`, `Event`, `Exception`, `StackFrame`, `Breadcrumb`, `RequestInfo`, `EventFilter`, `Level`, `EventId`, `CatchStore`, `CatchTransport`, `SqlCatchStore`, `MemoryCatchStore`, `RedisCatchStore`, `CatchSettings`, `Webhook`, `CatchHttp` y `CatchHttpConfig`; la captura no bloqueante, el DSN y su ingesta, la precedencia del scope, el stack y la huella, el store SQL sobre el `DbAdapter` activo con su `SCHEMA`, los stores de memoria y Redis, los webhooks firmados, las rutas y métricas del dashboard; **RF-279 a RF-292**. (4) **§12.6**: features `catch`, `catch-redis` y `catch-webhook` con re-export como `rdd::catch` y `rdd::catch(&err)` en la raíz, sin registro en `run_main`. (5) **§19**: **RN-044** (la captura es opcional, no bloquea ni cambia la respuesta y nada sale del proceso salvo los webhooks configurados). (6) **§20**: suite K-01 a K-11 (DSN, scope, captura, pánicos, store SQL, stores Memory/Redis, webhooks, dashboard con `authorize`, ingesta y demo). (7) **§21**: fase 0.16 con aceptación de captura, agrupación, dashboard, ingesta, webhook, Redis opcional y RA-026. (8) **§22**: **V31** (stack y `in_app` en release, coste de la captura, RESP2 y 10 000 eventos), **V32** (bundle y CSP del dashboard, filtros, comparación del DSN y webhook lento) y **V33** (DDL portable, filtrado en memoria del store SQL y cambio de motor sin recompilar). (9) **§23**: **ADR-35** (modelo e ingesta propios con dashboard embebido, sin SDK ni servidor de Sentry; store SQL sobre el adaptador activo como opción por defecto y Redis RESP a mano; se descartan Envelope, Grafana/Prometheus y un crate por store). (10) **§26.2/§26.14**: el demo gana `--catch`, `config/catch_config.rs`, `migrations/0004_catch.sql`, el store SQL sobre su SQLite por defecto, Redis con `REDIS_URL`, `RDD_CATCH_*`, el dashboard con el JWT de administración, la breadcrumb por petición y `POST /catch-demo/fail` documentado solo con `--openapi`. El documento sube a `0.15.0-draft`. |
| 0.15.1-draft | 2026-11-14 | **Cierre de la fase 0.16: K-10 sobre el binario real y dos defectos que solo la prueba de extremo a extremo detectó.** (1) **§26.14**: `example/todo-app/tests/catch.rs` levanta `--catch --openapi` sobre un SQLite temporal con `0001`, `0002` y `0004`, comprueba 401/403 y el HTML del dashboard, captura el 500 de `/catch-demo/fail`, lista la incidencia con huella, el detalle con excepción y breadcrumbs, el overview, un webhook firmado y verificado con HMAC por cuenta propia, la ingesta 401/401/200, la persistencia tras reiniciar el binario, el arranque fallido sin `0004_catch.sql` y los 404 sin `--catch`. (2) **§10.14/RF-292**: el DDL de `SqlCatchStore::SCHEMA` declaraba `VARCHAR(64)` y el códec de SQLite reconoce el tipo declarado completo, así que toda lectura fallaba y el dashboard respondía 500; las columnas de texto pasan a `TEXT`. (3) **§10.14/RF-283**: `capture` y `catch` pasan a ser genéricas sobre `E: Error + 'static` y se añade `capture_err` para `anyhow::Error`; con `&dyn Error` el tipo se borraba y dos errores distintos compartían huella. (4) **§10.14**: `CatchHttpConfig` documenta `ui` e `ingest_key`. (5) **§26.14**: los snippets pasan a ser el código real —`catch_err`, la breadcrumb dentro de `in_scope`, el montaje con `platform.catch`, el `ping` de Redis al arrancar y las variables `RDD_CATCH_PUBLIC_KEY`/`RDD_CATCH_PROJECT`—. El documento sube a `0.15.1-draft`. |
| 0.15.2-draft | 2026-11-27 | **Cloudflare R2 en `rdd-upload` y su guía pública.** Petición del usuario: soportar el adaptador R2 de Cloudflare y documentarlo en la guía de subida de archivos. (1) **§10.13**: `R2Storage`/`R2Config` reutilizan SigV4 de S3 (servicio `s3`, región de firma `us-east-1`), añaden `R2_*` con `R2_ACCOUNT_ID` para componer `https://{cuenta}.r2.cloudflarestorage.com` y `R2_ENDPOINT_URL` como alternativa; sin cuenta ni endpoint el arranque falla nombrando la variable. Se actualizan la tabla de proveedores, el protocolo y la tabla de operaciones. (2) **§12.6/RA-025/RF-276**: nueva feature `upload-r2 = ["upload", "rdd-upload/r2"]` y re-export de `R2Config`/`R2Storage` como `rdd::upload`; el gate de los módulos de firma incluye `r2`. (3) **RF-277/§26.13**: `UPLOAD_DRIVER=r2` en el demo. (4) **§21**: la fase 0.15 incluye R2. (5) **docs**: `guide/subida-archivos.html`, `index.html` y `llms.txt` mencionan Cloudflare R2. El documento sube a `0.15.2-draft`. |

---

## 25. Anexo: la app de ejemplo `todo-app-ddd`

### 25.1 Qué es y dónde vive

`todo-app-ddd/` está en la **raíz del repositorio**, es miembro del workspace y
**la genera el CLI** (`rdd new todo-app-ddd --database postgres`, RF-189): no se
mantiene a mano. Es la aceptación viva de la fase 0.2 (§21), un CRUD de tareas
contra PostgreSQL real.

Vive en la raíz y no en `examples/` porque es el banco de pruebas del framework:
al ser miembro del workspace, `cargo test --workspace` la compila y la ejercita, así
que un cambio en el núcleo que rompa el scaffold se detecta en la misma corrida que
los tests del núcleo. Sustituye al antiguo `examples/todo-app/` de §4.1 como
**banco de pruebas**; el `example/todo-app/` de §26 es otra cosa: un demo
autenticado para aprender el framework, no la aceptación de la fase 0.2.

### 25.2 Estructura

El árbol mínimo funcional de §5: `config/`, `modules/tasks/` con sus cuatro
capas, `generated/`, `migrations/` y `tests/`. No genera carpetas placeholder.
Los nombres son los de §14.2 (`Task`, `TasksController`, `TasksUseCases`, el alias
`TasksService`, `TasksRepository`, el puerto `TaskRepository`, `TaskResponse`, los
tres DTOs de entrada y `MAX_TITLE_LEN`). Este anexo no repite el árbol: §5 es la
referencia.

La única diferencia con un proyecto recién generado es el contenido de `.env`:
`--database postgres` ya deja la feature de la fachada, el `provider` de
`rdd.toml` y el de Prisma apuntando a PostgreSQL (RF-189), pero la URL que genera
lleva `CAMBIAR` por contraseña. Aquí se sustituye por la del contenedor `rdd-pg`
(§25.4). La migración `migrations/0001_tasks.sql` ya la genera el CLI (RF-192) y
coincide con §25.5: el DDL es el mismo para SQLite y PostgreSQL.

### 25.3 Persistencia

`Task` implementa `Aggregate` (§7.1) con `type Id = Uuid` y `Persist` (§12.2) con
`TABLE = "tasks"` y `COLUMNS = ["id", "title", "done"]`. Mientras `#[aggregate]` no
esté implementada (RF-006), esas dos impls se escriben a mano en
`modules/tasks/domain/task.rs`; la macro las sustituirá sin cambiar el resto del
módulo. `from_row` lee por nombre (`row.value("id")?.as_uuid()?`), porque el orden
de `Row` no es contractual (§12.1).

El puerto `TaskRepository` vive en `domain/tasks_repository.rs` y es **async**:
declara `fn … -> impl Future<Output = …> + Send`, que es la forma real de
`FromRequest` (§6.3), y el adaptador lo implementa con `async fn`. Un `async fn` en
la declaración del trait no garantiza que el futuro sea `Send`, y los handlers de
la plataforma sí lo exigen; el `+ Send` es lo que lo garantiza. El caso de uso es
genérico sobre el puerto, así que no necesita object-safety ni el crate
`async_trait`. El adaptador `TasksRepository` vive en
`infrastructure/tasks_repository.rs`, envuelve `Repo<Task>` y no conoce ningún
driver (RA-007). Cambiar `DATABASE_URL` a otro motor no toca ni el caso de uso ni el
controller (RF-185).

```rust
// modules/tasks/infrastructure/tasks_repository.rs
pub struct TasksRepository { repo: Repo<Task> }

impl TasksRepository {
    pub fn new(repo: Repo<Task>) -> Self { Self { repo } }
}

impl TaskRepository for TasksRepository {
    async fn list(&self) -> Result<Vec<Task>> { self.repo.all().await }
    async fn get(&self, id: Uuid) -> Result<Task> { self.repo.get(id).await }
    async fn save(&self, task: &Task) -> Result<()> { self.repo.save(task).await }
    async fn remove(&self, id: Uuid) -> Result<()> { self.repo.delete(id).await }
}
```

No hay `shared()` ni `new()` con un `static` global: el aislamiento de los tests lo
dan `MemoryBackend` y `TestApp` (RF-160), y el `Repo<Task>` se inyecta desde el
contenedor (§12.1) a través de las dos impls de `modules/tasks/mod.rs` (§6.3, §17).

### 25.4 Arranque

El `main.rs` es el de §14.3. La URL viene **solo** del entorno (RF-063), en un
`.env` no versionado:

```bash
# todo-app-ddd/.env — NO se commitea
DATABASE_URL=postgres://postgres:<clave>@localhost:5433/todo_db
```

**Puerto 5433, no 5432.** En la máquina de desarrollo hay dos PostgreSQL: el
servicio nativo de Windows (`postgresql-x64-17`) y Docker. Los dos publican 5432 y
el nativo gana la conexión, así que un contenedor en 5432 es inalcanzable desde el
host — el síntoma es un `FATAL` de autenticación con mensajes en un codepage que no
es UTF-8, que sqlx reporta como «non-UTF-8 string for its error message». La
instancia de pruebas es el contenedor `rdd-pg` (`postgres:15-alpine`, BD `todo_db`)
publicado en **5433**; ni el servicio nativo ni `todo-pg` se tocan.

`App::new().database(url)` no conecta: `.run()` llama a `connect().await`, que
resuelve el esquema `postgres://` por el registro de §12.6 y conecta el pool antes
de abrir el socket (RF-111, RF-119). Sin `.env` la app **no** arranca en memoria:
cae en la URL de respaldo de §14.3, que lleva `CAMBIAR` por contraseña y falla al
conectar. Solo `RDD_MEMORY=1` fuerza memoria, y tiene prioridad sobre la URL
(RF-015).

### 25.5 Esquema de la tabla

El ejemplo crea su tabla con SQL plano en
`todo-app-ddd/migrations/0001_tasks.sql`. Se aplica con `rdd migrate`, que
mantiene el historial y es reutilizable en CI/CD; Prisma podrá generar estos
archivos desde `schema.prisma` cuando entre.

```sql
CREATE TABLE IF NOT EXISTS tasks (
    id    UUID PRIMARY KEY,
    title TEXT    NOT NULL,
    done  BOOLEAN NOT NULL DEFAULT FALSE
);
```

Sin `created_at`: `Value` no tiene variante temporal (**V15**) y una columna
`TIMESTAMPTZ` rompería el round-trip — el adaptador la rechazaría al leer
(RF-187) y ligar un `String` enviaría el OID de `TEXT`, que la columna no acepta.
La columna entra cuando V15 se resuelva, no antes.

### 25.6 Verificación (aceptación de la fase 0.2)

```bash
docker start rdd-pg                                    # PostgreSQL local, puerto 5433
rdd migrate                                             # paso explícito antes de desplegar/arrancar
cargo run -p todo-app-ddd                              # o: rdd run

curl -X POST localhost:3000/tasks \
     -H 'content-type: application/json' -d '{"title":"Comprar leche"}'
curl localhost:3000/tasks                              # la tarea aparece
psql "$DATABASE_URL" -c 'SELECT id, title, done FROM tasks;'   # está en la BD

# reiniciar la app y repetir el GET: la tarea SIGUE ahí (eso es la aceptación)
curl -X PUT localhost:3000/tasks/<id> -H 'content-type: application/json' -d '{"done":true}'
curl -X DELETE localhost:3000/tasks/<id>
curl -i localhost:3000/tasks/<id>                      # 404 Problem Details
```

### 25.7 Flujo de trabajo del desarrollador

```bash
rdd new todo-app-ddd && cd todo-app-ddd
rdd g module task-items              # nuevo módulo con el árbol de §5
rdd migrate                          # antes del primer arranque y de cada despliegue
rdd run                              # servidor (RDD_MEMORY=1 para memoria)
rdd check                            # reglas de arquitectura (CI)
```

### 25.8 Cambiar de plataforma (sin tocar el código de aplicación)

```toml
# Cargo.toml — Axum (por defecto)
rdd = { package = "rdd-framework", version = "..." }

# Cargo.toml — plataforma propia
# rdd = { package = "rdd-framework", version = "...", default-features = false, features = ["hyper"] }
```

```rust
// main.rs
App::new()
    .database(env("DATABASE_URL"))
    .middleware(Cors::from_config()?)
    .middleware(Logger::default())
    .module(tasks::module())
    // Axum:   .run("0.0.0.0:3000")
    // Hyper:  .run_on(HyperPlatform::new(), "0.0.0.0:3000")
    // Axum con una capa Tower propia de la plataforma:
    .run_on(AxumPlatform::new().layer(CompressionLayer::new()), "0.0.0.0:3000")
    .await
```

---

## 26. Anexo: el demo autenticado `example/todo-app`

### 26.1 Qué es y dónde vive

`example/todo-app/` es un demo para aprender el framework: una API TODO con
registro e inicio de sesión por JWT, autorización por roles, CORS y rate limit.
Es miembro del workspace (RF-193) y **lo genera el CLI** —`rdd new todo-app
--database sqlite` ejecutado dentro de `example/`— igual que §25.1: no se mantiene
un árbol alternativo a mano.

No es el banco de pruebas de la fase 0.2, que es `todo-app-ddd/` en la raíz (§25),
ni mete autenticación en el framework. §2.2 sigue declarando la autenticación
completa fuera de alcance: lo que el demo demuestra es que el mecanismo de
middlewares (§11), `Ext<T>` (RF-083) y los errores 401/403 del núcleo bastan para
escribirla **en la aplicación**. Si algún día se extrae a un crate `rdd-auth`,
este ejemplo es el punto de partida, no al revés.

### 26.2 Estructura

El árbol de §5 con cuatro módulos: `tasks`, el que genera el CLI, `users`, añadido
con `rdd g module users` y completado a mano, `files`, añadido para `--upload`
(§26.13), y `catch_demo`, un módulo mínimo para el fallo de `--catch` (§26.14).
El nombre
es `users` para que el agregado salga `User` por la regla de
singularización (RF-005); su controller publica `/auth/register`, `/auth/login` y
`/users/me`.

```
example/todo-app/
├── client/                     # página pública servida por --static (§26.11)
│   ├── index.html
│   └── assets/
│       ├── app.js
│       └── style.css
├── migrations/
│   ├── 0001_tasks.sql          # lo genera el CLI (RF-192)
│   ├── 0002_users.sql          # lo añade el demo
│   ├── 0003_jobs.sql           # tabla de la cola, DDL de SqliteQueue::SCHEMA (§26.12)
│   └── 0004_catch.sql          # tablas del store SQL, DDL de SqlCatchStore::SCHEMA (§26.14)
├── src/
│   ├── config/
│   │   ├── catch_config.rs      # DSN, entorno, release, tags y store SQL/Redis de --catch (§26.14)
│   │   ├── explorer_config.rs  # identidad del Bearer de preview (§26.9)
│   │   ├── graphql_config.rs   # ruta, explorer y max_depth (§26.9)
│   │   ├── jobs_config.rs      # concurrencia, lease y reintentos del worker (§26.12)
│   │   ├── jwt_config.rs       # secreto, expiración y ADMIN_EMAIL, solo del entorno
│   │   ├── mcp_config.rs       # MCP_ALLOWED_ORIGINS para el montaje /mcp (§26.8)
│   │   ├── openapi_config.rs   # ruta, UI y políticas de /api-docs (§26.10)
│   │   ├── static_config.rs    # directorio, prefijo y políticas de --static (§26.11)
│   │   └── upload_config.rs    # driver, bucket y límite de --upload (§26.13)
│   ├── graphql/                # raíces del esquema, una por archivo (§26.9)
│   │   ├── mod.rs
│   │   ├── mutation.rs
│   │   ├── query.rs
│   │   └── subscription.rs
│   ├── middleware/             # transversal de la app, no es un módulo
│   │   ├── mod.rs
│   │   ├── catch_breadcrumb.rs  # breadcrumb por petición para --catch (§26.14)
│   │   ├── jwt.rs              # JwtMiddleware: identifica, no rechaza
│   │   ├── require_auth.rs     # RequireAuth: 401 si no hay sesión
│   │   ├── require_mcp.rs      # authorize(&Request) para /mcp y /api-docs
│   │   ├── require_role.rs     # RequireRole: 403 si el rol no alcanza
│   │   └── task_events.rs      # difunde los cambios de tareas al hub
│   ├── modules/
│   │   ├── users/              # las cuatro capas de §5
│   │   ├── files/              # las cuatro capas de §5, para --upload (§26.13)
│   │   ├── catch_demo/         # solo presentation/: POST /catch-demo/fail (§26.14)
│   │   └── tasks/              # el del CLI, con los guards puestos
│   │       └── presentation/
│   │           ├── task_feed.rs     # canal /ws/tasks (§26.7)
│   │           ├── task_graphql.rs  # contrato GraphQL del módulo (§26.9)
│   │           └── task_tools.rs    # tools MCP de §26.7
│   ├── openapi/                # documento OpenAPI 3.1 del demo (§26.10)
│   │   └── mod.rs
│   ├── worker/                 # worker de §10.12, no es un módulo
│   │   ├── mod.rs
│   │   └── complete_task.rs    # handler de tasks.complete
│   └── main.rs
└── tests/
    ├── acceptance.rs           # 401, 403, 429 y preflight
    ├── catch.rs                # K-10: el binario con --catch (§26.14)
    ├── graphql.rs              # G-09: el binario con --graphql
    ├── jobs.rs                 # J-08: el binario con --worker
    ├── mcp_stdio.rs            # M-09: el binario con --mcp
    ├── mcp_http.rs             # M-16: el binario con --mcp-http
    ├── static_files.rs         # S-08: el binario con --static
    └── upload.rs               # U-08: el binario con --upload
```

`src/middleware/` y `config/jwt_config.rs` los añade el demo, no el CLI: no todos
los proyectos necesitan middlewares propios y el scaffold no debe generar
configuración de seguridad por omisión (RF-006, RN-030). Son código funcional, no
placeholders, así que RF-004 no se relaja. Ningún archivo del demo queda en
blanco: cada uno lleva código y un comentario que explica qué pinta ahí.

**Cómo no violar RA-004.** `JwtMiddleware` es transversal: lo mismo lo usa `users`
que `tasks`, y un módulo no puede importar archivos internos de otro. Por eso vive
fuera de `modules/` y toma `Session` y `Role` de la **API pública** del módulo
`users` —lo que `users/mod.rs` re-exporta con `pub use`—, que es exactamente lo que
RA-004 permite. `tasks/presentation/` importa `Session` por esa misma vía.

### 26.3 La receta JWT (a nivel de aplicación)

Cuatro piezas, todas con API que ya existe:

1. **`JwtMiddleware`** implementa `Middleware` (§11.1) y es **global**. Lee
   `Authorization: Bearer <token>` y, si es válido, mete la identidad en las
   extensiones (`req.extensions_mut().insert(session)`, RF-083). Si no hay
   cabecera, o el token es inválido o expiró, **sigue igual sin sesión**: no
   rechaza. Identifica, no autoriza.
2. **`RequireAuth`** es el que rechaza: montado por controller, devuelve
   `Err(Error::Unauthorized)` sin llamar a `next` (RF-082) cuando no hay sesión en
   las extensiones, y el núcleo lo materializa como 401 con Problem Details
   (§10.3).
3. **`Ext<Session>`** en el handler lee la identidad. El controller no vuelve a
   mirar la cabecera.
4. **`RequireRole`** lee la sesión y devuelve `Err(Error::Forbidden)` → 403 si el
   rol no alcanza. Se monta por ruta con
   `#[middleware(RequireRole::new(Role::Admin))]` (§11.4, RF-086).

Separar identificar (1) de exigir (2) lo fuerza el orden de RF-080 —global →
módulo → controller → ruta—: un JWT global que rechazara sin token dejaría fuera
`/auth/register`, `/auth/login` y `/health`, y un JWT de controller correría
**después** del `RateLimit` global, que entonces no tendría identidad con qué
contar (RF-109). Con el desdoble, `RateLimit` ve la sesión cuando la hay y
`RequireAuth` decide qué rutas la exigen.

```rust
// main.rs — los tres globales, en este orden (§26.4)
let tokens = modules::users::tokens();
App::new()
    .middleware(Cors::from_config().map_err(|err| Error::Internal(err.into()))?)
    .middleware(JwtMiddleware::new(Arc::new(tokens.clone())))
    .middleware(
        RateLimit::new(100, Duration::from_secs(60), rate_key)
            .map_err(|err| Error::Internal(err.into()))?,
    )
    .module(modules::users::module(tokens))
```

`CorsConfigError` y `RateLimitConfigError` no tienen `From` hacia `rdd::Error`, así
que el `?` del snippet necesita el `map_err`: son fallos de configuración, o sea
500 (RF-041), y no un 400 que culparía al cliente de algo que puso el operador.

El codec se construye **una vez en `main.rs`** y se le pasa al módulo, que lo
registra como singleton del contenedor. No lo construye la fábrica del módulo:
`std::env::set_var` es `unsafe` en edition 2024 y el workspace prohíbe `unsafe`
(RF-143), así que un test no puede inyectar `JWT_SECRET` por el entorno. Recibirlo
como parámetro es lo que deja probar el login con un secreto de prueba.

```rust
#[controller("/tasks")]
#[middleware(RequireAuth)]
impl TasksController {
    #[get("/")]
    async fn list(
        svc: TasksService,
        session: Ext<Session>,
        query: Query<QueryTaskDto>,
    ) -> Result<Vec<TaskResponse>> {
        svc.list_of(session.id, query.q, query.done).await
    }

    #[delete("/:id")]
    #[middleware(RequireRole::new(Role::Admin))]
    async fn remove(svc: TasksService, session: Ext<Session>, id: Path<Uuid>) -> Result<()> {
        svc.remove_of(session.id, *id).await
    }
}
```

El dueño viaja en el `session` del handler al caso de uso, no en el DTO: si viniera
en el cuerpo, el cliente elegiría de quién es la tarea.

El secreto y la expiración vienen **solo del entorno** (`JWT_SECRET`,
`JWT_TTL_SECS`), nunca del código ni de `rdd.toml` (RF-063, RN-030). Las
contraseñas se guardan con `argon2`, nunca en claro ni con un hash reversible.
`User` no deriva `Deserialize` (RF-031): la entrada son `RegisterDto` y `LoginDto`.
Las dependencias del demo —`jsonwebtoken` y `argon2`— no las arrastra el núcleo
(RA-011, RA-014).

**De dónde sale el `admin`.** `RegisterDto` NO lleva campo `role`: dejar que el
cliente lo elija sería una escalada de privilegios. El registro nace siempre
`user`, salvo que el correo coincida con `ADMIN_EMAIL` (tercera variable de
`jwt_config.rs`, comparada sin distinguir mayúsculas). Es la única vía de
bootstrap del demo: no hay endpoint para cambiar el rol ni un usuario sembrado
con contraseña conocida en el SQL. Sin `ADMIN_EMAIL` puesta, nadie es admin y la
comprobación 4 de §26.6 se verifica solo en su mitad 403.

**Identificar y autorizar son dos pasos.** El codec de tokens es un puerto del
dominio `users` (`TokenCodec`, con `issue` y `verify`); su adaptador HS256 vive en
`users/infrastructure/` y se publica con `pub use` desde `users/mod.rs`, que es lo
que RA-004 permite importar a `src/middleware/jwt.rs`. Así el `Claims` del JWT se
escribe una sola vez: si emisión y verificación tuvieran cada una su copia,
cambiar un campo rompería el login en silencio.

### 26.4 Orden de los middlewares

Cadena efectiva de una ruta protegida. Los tres primeros son globales y se
registran en ese orden; `RequireAuth` es de controller y `RequireRole` de ruta
(RF-080):

```
CORS ─► JwtMiddleware ─► RateLimit ─► [módulo] ─► RequireAuth ─► RequireRole ─► handler
```

- **CORS primero** (RF-085): el preflight `OPTIONS` se responde 204 sin pasar por
  la autenticación (RF-094). Invertir el orden rompe el navegador: el preflight
  viaja sin credenciales, así que un 401 ahí impide la petición real para siempre.
- **RateLimit después de identificar**: su clave es la identidad autenticada
  (`user:<id>`), no una cabecera que el cliente pueda cambiar (RF-109). Sin
  identidad la clave es `anonymous`, de modo que registro y login también quedan
  limitados.
- El 429 lleva Problem Details, `Retry-After` y `RateLimit-*` (RF-107). CORS lo
  cubre porque es global y envuelve también el fallback (RF-081).

`RequireAuth` se monta por controller, no global: `/auth/register`, `/auth/login`
y `/health` tienen que seguir siendo públicos. `JwtMiddleware` sí es global porque
solo identifica y no rechaza nada (§26.3).

### 26.5 Persistencia

SQLite (RF-111), el motor predeterminado del CLI: no necesita servidor, así que el
demo se verifica completo sin Docker ni red. `User` y `Task` implementan
`Aggregate` + `Persist` a mano (RF-006) sobre `Repo<T>`. `users` guarda
`id, email, password_hash, role`; `tasks` gana `owner_id` para que cada quien vea
solo las suyas. Filtrar por dueño es responsabilidad del **caso de uso**, no del
controller: el controller no decide nada (§5.1). Ninguna columna temporal
(RF-187, V15).

`0002_users.sql` crea `users` y añade `owner_id` a `tasks` con `ALTER TABLE`. Es
seguro porque `rdd migrate` lleva la cuenta en `_sqlx_migrations` y no reaplica
(§14.1); el demo parte de una base vacía, así que no hay filas anteriores que
queden sin dueño. `email` lleva `UNIQUE`: la carrera entre dos registros del
mismo correo la resuelve la base, y el adaptador la traduce a 409 (RF-042).

**Rol y dueño son dos autorizaciones distintas.** `RequireRole` decide si la
identidad puede ejecutar la operación (`DELETE` exige `admin`); el caso de uso
decide si el recurso es suyo. Un admin tampoco borra tareas ajenas: recibe 404,
igual que cualquier otro, porque el recurso no existe *para él* (§26.6,
comprobación 8).

### 26.6 Verificación

| ID | Requisito |
|---|---|
| RF-193 | Los ejemplos de `example/` DEBEN ser miembros del workspace y pasar la puerta completa: `cargo test --workspace`, `cargo clippy --all-targets -- -D warnings` y `cargo fmt --all -- --check`. Un ejemplo fuera del workspace se pudra sin que nada lo detecte. |

Aceptación del demo, sobre SQLite y sin servidor:

1. `rdd migrate` crea `tasks` y `users`; `cargo run` arranca.
2. `POST /auth/register` → 201; `POST /auth/login` → 200 con un JWT.
3. `GET /tasks` sin token → **401** con Problem Details; con token → 200.
4. `DELETE /tasks/:id` con rol `user` → **403**; con rol `admin` → 204.
5. `OPTIONS /tasks` con `Origin` y `Access-Control-Request-Method` → **204** con
   las cabeceras de RF-096 y **sin** pasar por `JwtMiddleware` (C-09).
6. Superar el límite → **429** con `Retry-After` y `RateLimit-*` (RF-107).
7. Reiniciar la app: el usuario y las tareas siguen ahí.
8. Un usuario no ve las tareas de otro ni las borra: 404, no 403, para no revelar
   que el recurso existe.

### 26.7 Servidor MCP del demo

`example/todo-app --mcp` arranca el mismo contenedor **sin abrir puerto** y expone
tres tools sobre stdio (§10.6, §10.7). En este modo el proceso es la identidad: no
hay JWT ni cabecera que mirar; el dueño de las tareas sale de `MCP_OWNER_ID`
(UUID) y, si no está puesta, es `Uuid::nil()`. La identidad viaja en las
extensiones del `ToolContext` (RF-228, ADR-25), así que las tools no guardan un
`owner`: leen `Session` del contexto, igual que un handler (`Ext<Session>`). En
`--mcp-http` (§26.8) la siembra el `JwtMiddleware` global, sin cambiar la tool. El
filtro por dueño sigue en el caso de uso (§26.5), así que las tools no pueden ver
tareas de otro aunque el cliente pida un id ajeno: reciben el mismo 404 del REST.

Las tools viven en `presentation/`, como el controller (RA-019), y llaman al alias
`TasksService`; no tocan `Repo` ni `infrastructure` (RA-003):

```rust
// modules/tasks/presentation/task_tools.rs
pub struct CreateTask;

impl Tool for CreateTask {
    fn name(&self) -> &str { "create_task" }
    fn description(&self) -> &str { "Crea una tarea del usuario autenticado." }
    fn input_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": { "title": { "type": "string", "maxLength": 200 } },
            "required": ["title"],
            "additionalProperties": false
        })
    }

    fn call(
        &self,
        args: serde_json::Value,
        ctx: ToolContext,
    ) -> rdd::http::BoxFuture<'static, rdd::Result<CallToolResult>> {
        let session = ctx.ext::<Session>().ok_or(Error::Unauthorized)?;
        let svc = ctx.resolve::<TasksService>()?;
        Box::pin(async move {
            let title = args
                .get("title")
                .and_then(serde_json::Value::as_str)
                .ok_or_else(|| Error::invalid("falta `title`"))?;
            let task = svc.create(session.id, title.to_owned(), None).await?;
            let body = serde_json::to_value(TaskResponse::from(task))
                .map_err(|err| Error::internal(err.into()))?;
            Ok(CallToolResult::json(body))
        })
    }
}
```

Ni la tool ni el registro guardan servicios o dueños: el `ToolContext` trae el
contenedor y las extensiones de la petición (RF-228), así que un mismo
`McpServer` sirve a todos los usuarios y a los dos transportes. `ListTasks`
recibe `{done?: bool}` y devuelve el arreglo de `TaskResponse`; `CompleteTask`
recibe `{id: uuid}` y llama a `update_of(session.id, id, None, Some(true))`.

```rust
// main.rs — después de elegir `RDD_MEMORY`
let server = McpServer::new("todo-app", env!("CARGO_PKG_VERSION"))
    .tool(CreateTask)?
    .tool(ListTasks)?
    .tool(CompleteTask)?;

if std::env::args().skip(1).any(|arg| arg == "--mcp") {
    let built = app.connect().await?.build()?;
    let owner = std::env::var("MCP_OWNER_ID")
        .ok()
        .and_then(|value| value.parse::<Uuid>().ok())
        .unwrap_or(Uuid::nil());
    let mut ext = rdd::mcp::Extensions::new();
    ext.insert(Arc::clone(&built.container));
    ext.insert(Session { id: owner, email: "mcp@local".into(), role: Role::User });
    return rdd::mcp::serve_stdio_with(server, ext).await;
}
```

`.connect().await?` es lo que falta en el camino REST: `.run()` lo hace por dentro
(RF-119), pero el modo stdio no abre socket y tiene que conectar el backend a
mano. Con `RDD_MEMORY=1` no hay URL que resolver y el contenedor usa
`MemoryBackend`.

**Verificación (M-09).** `tests/mcp_stdio.rs` lanza el binario real con
`env!("CARGO_BIN_EXE_todo-app")`, `--mcp` y `RDD_MEMORY=1`, escribe por `stdin`
`initialize`, `notifications/initialized`, `tools/list`, un `tools/call` de
`create_task` y otro de `list_tasks`; lee una línea JSON por respuesta, comprueba
que la tarea creada aparece en la lista, que cada línea de `stdout` es JSON y que
al cerrar `stdin` el proceso termina con código 0. Los logs de arranque van a
`stderr` (RF-219).

### 26.8 MCP por HTTP del demo

`example/todo-app --mcp-http` arranca el servidor REST normal y monta `/mcp` en el
mismo router y el mismo contenedor (§10.8). A diferencia de stdio, la identidad ya
no es el proceso: `JwtMiddleware` sigue siendo global e identifica, `RateLimit`
cuenta por usuario con la misma clave de §26.3 y `require_session` es el
`authorize` que exige sesión en `/mcp` (RF-231). Las tools no cambian: leen
`Session` y resuelven `TasksService` del `ToolContext` (§26.7).

```rust
// main.rs — el mismo `server` de §26.7
let mcp = McpHttp::new(server).config(
    McpHttpConfig::new()
        .allowed_origins(config::mcp_config::allowed_origins())
        .authorize(require_session),
);
return app.run_on(AxumPlatform::new().mcp(mcp), &addr).await;
```

`require_session` vive en `src/middleware/require_mcp.rs` y es la única pieza
nueva. No es un `Middleware`: corre después de la cadena global y antes de tocar
el protocolo (RP-029), así que ve la `Session` que dejó `JwtMiddleware` y no
necesita repetir CORS ni el rate limit:

```rust
pub fn require_session(req: &rdd::http::Request) -> rdd::Result<()> {
    req.ext::<Session>().map(|_| ()).ok_or(Error::Unauthorized)
}
```

`config/mcp_config.rs` lee `MCP_ALLOWED_ORIGINS` (lista separada por comas) y, sin
ella, no permite ningún origen de navegador (RF-228). Una lista fija en el código
sería una lista que se desincroniza del despliegue; y reutilizar la de `[cors]`
obligaría a `rdd-mcp` a parsear `rdd.toml`, que no es su trabajo.

El preflight de CORS lo responde la cadena global aunque `/mcp` no esté en la
tabla de rutas: `prepare` la ejecuta para todos los métodos (RP-028), y solo si
ningún middleware cortocircuita llega al `McpHttp`. Los orígenes de CORS y los de
MCP se configuran por separado a propósito: el primero decide qué lee un
navegador, el segundo qué puede invocar `/mcp`, y un origen permitido para el REST
no tiene por qué serlo para las tools.

**Verificación (M-16).** `tests/mcp_http.rs` levanta el binario real en un puerto
efímero, registra dos usuarios por REST, obtiene sus JWT, inicializa una sesión
`/mcp` por usuario y crea una tarea con cada uno. Comprueba que cada `list_tasks`
solo devuelve la suya, que sin `Bearer` la respuesta es 401 antes de tocar el
protocolo, que un `Origin` no permitido es 403 y que `DELETE /mcp` deja la sesión
en 404. El proceso se apaga con la señal de siempre; el modo HTTP no depende de
`MCP_OWNER_ID`.

### 26.9 GraphQL del demo

`example/todo-app --graphql` monta `/graphql` sobre el mismo servidor REST y el
mismo contenedor (§10.9). La identidad la sigue poniendo `JwtMiddleware`, el
`authorize` es el mismo `require_session` de §26.8 y los resolutores entran por
los casos de uso, no por los DTOs HTTP. La feature se activa en el
`Cargo.toml` del demo:

```toml
rdd = { workspace = true, features = ["socket", "mcp", "mcp-http", "graphql"] }
```

El tipo GraphQL de salida vive en `modules/tasks/presentation/task_graphql.rs`,
al lado de `TaskResponse` y sin duplicar la regla de negocio:

```rust
// modules/tasks/presentation/task_graphql.rs
use rdd::{GraphqlInput, GraphqlObject};
use uuid::Uuid;

use super::dto::TaskResponse;

/// Tarea tal como la ve un cliente GraphQL; `owner_id` no se publica.
#[derive(GraphqlObject)]
pub struct Task {
    pub id: Uuid,
    pub title: String,
    pub done: bool,
}

/// Entrada de `createTask`; el resto de los campos los fija el caso de uso.
#[derive(GraphqlInput)]
pub struct CreateTaskInput {
    pub title: String,
}

impl From<TaskResponse> for Task {
    fn from(item: TaskResponse) -> Self {
        Self {
            id: item.id,
            title: item.title,
            done: item.done,
        }
    }
}
```

`modules/tasks/mod.rs` reexporta `Task` como `GraphqlTask` para no chocar con el
agregado y `CreateTaskInput` como parte del contrato del módulo (RA-004), y
reexporta también `TaskResponse` para que la suscripción deserialice el evento
del hub; `TaskFeed` gana un `pub fn subscribe(&self)` que delega en
`self.hub.subscribe(TOPIC)` (§10.5).

Las raíces se organizan en `src/graphql/`, un archivo por raíz, porque la macro
emite un `impl GraphqlRoot` por bloque anotado y no admite dos sobre el mismo
tipo: `mod.rs` solo reexporta y la raíz de composición sigue siendo el único
sitio que puede nombrar usuarios y tareas a la vez (RA-004). Publicar raíces por
módulo exigiría cambiar la macro y RF-240.

```rust
// src/graphql/mod.rs — raíces del esquema (§10.9)
mod mutation;
mod query;
mod subscription;

pub use self::mutation::Mutation;
pub use self::query::Query;
pub use self::subscription::Subscription;
```

```rust
// src/graphql/query.rs — consultas (§10.9)
use rdd::graphql::{GraphqlContext, graphql_object};
use rdd::prelude::*;

use crate::modules::tasks::{GraphqlTask, TaskResponse, TasksService};
use crate::modules::users::Session;

#[derive(Default)]
pub struct Query;

#[graphql_object(query)]
impl Query {
    /// Tareas del dueño del token.
    async fn tasks(&self, ctx: &GraphqlContext) -> Result<Vec<GraphqlTask>> {
        let session = ctx.ext::<Session>().ok_or(Error::Unauthorized)?;
        let svc = ctx.resolve::<TasksService>()?;
        let tasks = svc.list_of(session.id, None, None).await?;
        Ok(tasks
            .into_iter()
            .map(|task| GraphqlTask::from(TaskResponse::from(task)))
            .collect())
    }
}
```

```rust
// src/graphql/mutation.rs — mutaciones (§10.9)
use rdd::graphql::{GraphqlContext, graphql_object};
use rdd::prelude::*;
use uuid::Uuid;

use crate::modules::tasks::{CreateTaskInput, GraphqlTask, TaskResponse, TasksService};
use crate::modules::users::Session;

#[derive(Default)]
pub struct Mutation;

#[graphql_object(mutation)]
impl Mutation {
    async fn create_task(
        &self,
        ctx: &GraphqlContext,
        input: CreateTaskInput,
    ) -> Result<GraphqlTask> {
        let session = ctx.ext::<Session>().ok_or(Error::Unauthorized)?;
        let svc = ctx.resolve::<TasksService>()?;
        let task = svc.create(session.id, input.title, None).await?;
        Ok(TaskResponse::from(task).into())
    }

    async fn complete_task(&self, ctx: &GraphqlContext, id: Uuid) -> Result<GraphqlTask> {
        let session = ctx.ext::<Session>().ok_or(Error::Unauthorized)?;
        let svc = ctx.resolve::<TasksService>()?;
        let task = svc.update_of(session.id, id, None, Some(true)).await?;
        Ok(TaskResponse::from(task).into())
    }
}
```

```rust
// src/graphql/subscription.rs — suscripciones (§10.9)
use rdd::Payload;
use rdd::graphql::{GraphqlContext, GraphqlStream, graphql_object};
use rdd::prelude::*;

use crate::modules::tasks::{GraphqlTask, TaskFeed, TaskResponse};
use crate::modules::users::Session;

#[derive(Default)]
pub struct Subscription;

#[graphql_object(subscription)]
impl Subscription {
    /// Cambios de las tareas del dueño del token, uno por evento del hub.
    async fn task_changed(
        &self,
        ctx: &GraphqlContext,
    ) -> Result<GraphqlStream<GraphqlTask>> {
        let session = ctx.ext::<Session>().ok_or(Error::Unauthorized)?;
        let feed = ctx
            .get::<TaskFeed>()
            .ok_or_else(|| Error::internal(anyhow::anyhow!("falta TaskFeed")))?;
        let (tx, rx) = tokio::sync::mpsc::channel(64);
        let mut events = feed.subscribe();
        tokio::spawn(async move {
            while let Ok(Payload::Json(event)) = events.recv().await {
                let Some(task) = event.get("task") else { continue };
                let Ok(task) = serde_json::from_value::<TaskResponse>(task.clone()) else {
                    continue;
                };
                // El hub es de todos: el filtro por dueño va aquí (§26.5).
                if task.owner_id != session.id {
                    continue;
                }
                if tx.send(GraphqlTask::from(task)).await.is_err() {
                    break; // el cliente desconectó (RF-238)
                }
            }
        });
        Ok(GraphqlStream::new(rx))
    }
}
```

El montaje reutiliza el guardián de §26.8 y no duplica CORS, JWT ni rate limit:
la cadena global ya corrió en `prepare` (RP-030). El demo activa
`public_explorer(true)`: `GET /graphql` sin `query` sirve el explorer sin token,
mientras que las operaciones siguen pidiendo el `Bearer` en la caja de cabeceras
del explorer (RF-239, RF-241).

```rust
// main.rs — los montajes opcionales se acumulan sobre el mismo router
let mut platform = AxumPlatform::new();
let mut mounted = false;

if std::env::args().skip(1).any(|arg| arg == "--mcp-http") {
    platform = platform.mcp(mcp);
    mounted = true;
}

if std::env::args().skip(1).any(|arg| arg == "--graphql") {
    let schema = Schema::builder()
        .query(graphql::Query)
        .mutation(graphql::Mutation)
        .subscription(graphql::Subscription)
        .build()?;
    let gql = config::graphql_config::load();
    let graphql = GraphqlHttp::new(schema).config(
        GraphqlHttpConfig::new()
            .path(gql.path)
            .explorer(gql.explorer)
            .public_explorer(gql.public_explorer)
            .max_depth(gql.max_depth)
            .authorize(require_session),
    );
    platform = platform.graphql(graphql);
    mounted = true;
}

if std::env::args().skip(1).any(|arg| arg == "--openapi") {
    let docs = config::openapi_config::load();
    let openapi = OpenApiHttp::new(openapi::document()).config(
        OpenApiHttpConfig::new()
            .path(docs.path)
            .docs(docs.docs)
            .public_docs(docs.public_docs)
            .aliases(docs.aliases)
            .strict_routes(docs.strict_routes)
            .authorize(require_session),
    );
    platform = platform.openapi(openapi);
    mounted = true;
}

if mounted {
    return app.run_on(platform, &addr).await;
}

app.run(&addr).await
```

El montaje sale de `config/graphql_config.rs`, que centraliza las cuatro opciones
de `GraphqlHttpConfig` (§10.9, RF-242) como variables de entorno:
`GRAPHQL_PATH` (`/graphql` por defecto), `GRAPHQL_EXPLORER` (`true`),
`GRAPHQL_PUBLIC_EXPLORER` (`true` en el demo) y `GRAPHQL_MAX_DEPTH` (`16`).
El demo conserva el explorer público para que G-09 pueda abrir el documento sin
token; en producción basta `GRAPHQL_EXPLORER=false` para que una petición ya
autorizada reciba 404 (RF-241) —sin credenciales, `authorize` responde 401
antes— o `GRAPHQL_PUBLIC_EXPLORER=false` para exigir `authorize` también al
documento.

```rust
// config/graphql_config.rs — montaje de `/graphql` (§26.9)
pub fn load() -> GraphqlConfig {
    GraphqlConfig {
        path: super::env_or("GRAPHQL_PATH", "/graphql"),
        explorer: super::env_or("GRAPHQL_EXPLORER", "true") == "true",
        public_explorer: super::env_or("GRAPHQL_PUBLIC_EXPLORER", "true") == "true",
        max_depth: super::env_or("GRAPHQL_MAX_DEPTH", "16")
            .parse()
            .unwrap_or(16),
    }
}
```

El filtro por dueño del caso de uso (§26.5) sigue decidiendo: `complete_task`
sobre una tarea ajena devuelve `errors` con el mensaje del 404, y la suscripción
no entrega eventos ajenos aunque el hub los difunda a todos.

Para probar el explorer sin registro ni login, `--explorer-token` imprime en
stdout un `Bearer` firmado con el mismo `JWT_SECRET` para una identidad de
preview y sigue arrancando (combinado con `--graphql`). La identidad sale del
nuevo initializer `config/explorer_config.rs`, ajustable por
`EXPLORER_USER_ID` y `EXPLORER_EMAIL`; el UUID fijo conserva las tareas del
explorer entre arranques. El token no se registra en la base y caduca con
`JWT_TTL_SECS` (§26.3).

El binario reconoce siete argumentos: `--mcp` (stdio, sin puerto),
`--explorer-token` (imprime el Bearer y sigue), `--mcp-http` (`/mcp`),
`--graphql` (`GRAPHQL_PATH`), `--openapi` (`OPENAPI_PATH`, §26.10), `--static`
(`STATIC_MOUNT`, §26.11) y `--worker` (cola de §26.12). `--mcp` sigue siendo
excluyente porque no abre puerto; los cuatro montajes de servidor se **acumulan**
sobre un solo `AxumPlatform`, así que `--graphql --openapi --static` sirve el
explorer, la documentación y la página del demo a la vez, y `--worker` se
combina con ellos porque el worker corre junto al servidor y comparte la base. El README del demo mantiene el listado y los ejemplos
de combinación.

```rust
// config/explorer_config.rs — identidad del token de explorer (§26.9)
pub fn identity() -> (Uuid, String) {
    let id = super::env_opt("EXPLORER_USER_ID")
        .and_then(|value| value.parse::<Uuid>().ok())
        .unwrap_or_else(|| Uuid::from_u128(DEFAULT_USER_ID));
    let email = super::env_opt("EXPLORER_EMAIL").unwrap_or_else(|| DEFAULT_EMAIL.to_owned());
    (id, email)
}
```

```text
$ EXPLORER_EMAIL=ana@local todo-app --graphql --explorer-token
EXPLORER_TOKEN=eyJ…
```

**Verificación (G-09).** `tests/graphql.rs` levanta el binario real con
`--graphql` y `RDD_MEMORY=1` en un puerto efímero, registra a ana y beto por REST,
y con cada JWT ejecuta `mutation { createTask(input: {title: "…"}) { id } }` y
`query { tasks { id title done } }` por POST. Comprueba que cada uno ve solo las
suyas, que completar una tarea ajena devuelve `errors` y no cambia nada, que
`GET /graphql` sin `query` sirve el HTML del explorer sin token porque el demo
activa `public_explorer`, que sin `Bearer` el POST y la suscripción responden 401,
y que una suscripción `taskChanged` recibe el evento del propio usuario y no el
del otro cuando ambos crean tareas mientras está abierta.

### 26.10 OpenAPI del demo

`example/todo-app --openapi` monta la documentación en `/api-docs`, con alias
`/docs` y `/swagger`, sobre el mismo servidor REST y el mismo contenedor (§10.10).
El documento no se deriva de los controllers: es una raíz de composición que
declara las diez rutas que monta `main`, sus DTOs y sus respuestas, y la
plataforma comprueba al arrancar que cubra exactamente las rutas montadas
(RF-248). La feature se añade al `Cargo.toml` del demo:

```toml
rdd = { workspace = true, features = ["socket", "mcp", "mcp-http", "graphql", "openapi"] }
```

El documento vive en `src/openapi/mod.rs` y usa los DTOs como esquemas con
`$ref` a `components.schemas`; el dueño sale de la sesión y por eso
`Task.owner_id` documenta la respuesta, no un cuerpo de entrada:

```rust
// src/openapi/mod.rs — documento del demo (§10.10)
pub fn document() -> OpenApi {
    OpenApiBuilder::new("todo-app", env!("CARGO_PKG_VERSION"))
        .description("Demo de rdd: TODO con JWT, roles, CORS, rate limit, GraphQL y MCP.")
        .server(Server::new("/").description("Este servidor"))
        .tag(Tag::new("app").description("Bienvenida y estado del servicio"))
        .tag(Tag::new("auth").description("Registro, login y cuenta de la sesión"))
        .tag(Tag::new("tasks").description("Tareas del dueño del token"))
        .schema("Problem", /* Problem Details (RFC 9457) */)
        .schema("Task", /* id, title, done, owner_id */)
        // …
        .operation(
            "get",
            "/tasks",
            Operation::new("listTasks", "Lista las tareas del dueño")
                .tag("tasks")
                .bearer()
                .parameter(
                    Parameter::query("q", json!({ "type": "string" }))
                        .description("Filtra por texto del título"),
                )
                .parameter(
                    Parameter::query("done", json!({ "type": "boolean" }))
                        .description("Filtra por estado"),
                )
                .json_response(200, "Tareas del dueño", array_of("Task"))
                .json_response(401, "Falta el token o no es válido", reference("Problem")),
        )
        // GET /health, POST /auth/register, POST /auth/login, GET /users/me,
        // POST /tasks, GET/PUT/DELETE /tasks/{id} …
        .build()
}
```

`GET /` y `/health` van sin `bearer()`; `/auth/register` y `/auth/login` no lo
llevan porque crean la sesión; `/users/me` y todo `/tasks` sí. `DELETE
/tasks/{id}` documenta 204 sin cuerpo, 401, 403 (`RequireRole` exige `admin`) y
404. La ruta documentada es `{id}` y el documento normaliza a `:id` al comparar
con las rutas montadas, así que no hay dos sintaxis que mantener.

El montaje sale de `config/openapi_config.rs`:

```rust
// config/openapi_config.rs — política de `/api-docs` (§10.10, RF-250)
pub fn load() -> OpenApiConfig {
    OpenApiConfig {
        path: super::env_or("OPENAPI_PATH", "/api-docs"),
        docs: super::env_or("OPENAPI_DOCS", "true") == "true",
        public_docs: super::env_or("OPENAPI_PUBLIC_DOCS", "true") == "true",
        aliases: super::env_or("OPENAPI_ALIASES", "/docs,/swagger")
            .split(',')
            .map(str::trim)
            .filter(|alias| !alias.is_empty())
            .map(str::to_owned)
            .collect(),
        strict_routes: super::env_or("OPENAPI_STRICT", "true") == "true",
    }
}
```

`public_docs(true)` es una decisión de demo: el documento se lee sin JWT para que
quien evalúa el framework vea la API, mientras las operaciones que lance desde
*Try it* siguen exigiendo el `Bearer` en la caja de cabeceras (el mismo token de
`--explorer-token` sirve para las dos UIs). En producción se pone
`OPENAPI_PUBLIC_DOCS=false` y `authorize` protege UI y JSON. `strict_routes(true)`
es el valor recomendado: una ruta nueva sin documentar aborta el arranque en vez
de publicarse sin contrato; `OPENAPI_STRICT=false` solo avisa.

**Verificación.** La prueba unitaria `documenta_las_diez_rutas_del_demo` valida el
documento y comprueba que declara diez operaciones; O-05 comprueba que el
arranque rechaza un documento que no cubre las rutas montadas y una ruta
documentada que no existe; O-06 que la UI no ocupa una ruta de la app. En vivo,
`GET /api-docs`, `/docs` y `/swagger` sirven la misma UI sin red,
`GET /api-docs/openapi.json` devuelve el documento y *Try it* ejecuta
`listTasks` con el Bearer pegado en Cabeceras.

### 26.11 Archivos estáticos del demo

`example/todo-app --static` sirve `client/` en `/site` sobre el mismo servidor
REST y el mismo contenedor (§10.11). El modo se acumula con `--mcp-http`,
`--graphql` y `--openapi`: un solo proceso puede servir la página, el explorer,
la documentación y la API. La feature se añade al `Cargo.toml` del demo:

```toml
rdd = { workspace = true, features = ["socket", "mcp", "mcp-http", "graphql", "openapi", "static-files"] }
```

`client/index.html` es la página pública del demo y usa rutas **absolutas**
(`/site/assets/style.css`, `/site/assets/app.js`): con un montaje en `/site`, una
ruta relativa se resolvería contra `/site/` y funcionaría, pero al pedir `/site`
sin barra final se rompería, así que la página no depende de la barra. Sus
assets viven bajo `/site/assets`, que es el prefijo inmutable por defecto; la
página hace un `fetch` a `/health` para mostrar el estado del servicio.

El montaje sale de `config/static_config.rs`:

```rust
// config/static_config.rs — política de `--static` (§10.11, RF-255)
pub struct StaticConfig {
    pub dir: String,
    pub mount: String,
    pub spa: bool,
    pub public: bool,
    pub dotfiles: bool,
}

pub fn load() -> StaticConfig {
    StaticConfig {
        dir: super::env_or("STATIC_DIR", "client"),
        mount: super::env_or("STATIC_MOUNT", "/site"),
        spa: super::env_or("STATIC_SPA", "false") == "true",
        public: super::env_or("STATIC_PUBLIC", "true") == "true",
        dotfiles: super::env_or("STATIC_DOTFILES", "false") == "true",
    }
}
```

| Variable | Por defecto | Efecto |
|---|---|---|
| `STATIC_DIR` | `client` | Directorio servido; se canonicaliza al arrancar y debe existir |
| `STATIC_MOUNT` | `/site` | Prefijo literal del montaje |
| `STATIC_SPA` | `false` | Devuelve el índice ante una ruta sin extensión y `Accept: text/html` |
| `STATIC_PUBLIC` | `true` | `false` activa `require_session` después de la cadena global |
| `STATIC_DOTFILES` | `false` | `true` permite servir archivos y carpetas que empiezan por punto |

El bloque de `main.rs` construye el montaje junto a los demás y lo acumula en el
mismo `AxumPlatform`:

```rust
// main.rs — `--static` (§10.11, §26.11)
if std::env::args().skip(1).any(|arg| arg == "--static") {
    let site = config::static_config::load();
    let files = StaticFiles::new(&site.dir)
        .and_then(|files| {
            files.config(
                StaticFilesConfig::new()
                    .mount(site.mount)
                    .spa(site.spa)
                    .public(site.public)
                    .dotfiles(site.dotfiles)
                    .authorize(require_session),
            )
        })
        .map_err(Error::internal)?;
    platform = platform.static_files(files);
    mounted = true;
}
```

`STATIC_PUBLIC=true` es una decisión de demo, igual que el explorer y el
documento: la página se lee sin JWT para que quien evalúa el framework vea el
sitio, y la API que consume sigue exigiendo el token. En producción se pone
`STATIC_PUBLIC=false` y `authorize` protege el directorio; la cadena global corre
igual en los dos casos, así que CORS y RateLimit también cubren los assets.

**Sin hot reload.** No hay watcher ni recarga automática: al editar un archivo de
`client/`, basta con recargar el navegador y el servidor devuelve la versión
actual del disco, porque cada petición lee el archivo. El índice y los archivos
fuera de `/assets` llevan `Cache-Control: no-cache`, de modo que el navegador
revalida con el `ETag` y recibe 304 si nada cambió; los assets bajo `/assets` son
inmutables por contrato, así que en desarrollo conviene servir un nombre distinto
o cambiar `STATIC_MOUNT`/el prefijo inmutable si se edita un archivo cacheado.

**Verificación.** S-08 levanta el binario con `--static` y comprueba que
`GET /site/` devuelve la página, que el CSS sale con su MIME, que `HEAD` de
`app.js` no lleva cuerpo y que una ruta inexistente responde 404 en Problem
Details. En vivo, `GET /site/` muestra la portada, `/site/assets/style.css` y
`/site/assets/app.js` se sirven con su tipo y `/site/no-existe` responde 404.

### 26.12 Trabajos en segundo plano del demo

`example/todo-app --worker` ejecuta el worker de §10.12 junto al servidor REST,
sobre la misma base SQLite del demo. El modo se acumula con `--graphql`,
`--openapi` y `--static`; `--mcp` sigue siendo excluyente porque no abre puerto.
La feature se añade al `Cargo.toml` del demo:

```toml
rdd = { workspace = true, features = ["socket", "mcp", "mcp-http", "graphql", "openapi", "static-files", "jobs-sqlite"] }
```

La tabla la crea una migración versionada, no el arranque: el DDL es el de
`SqliteQueue::SCHEMA` (§10.12) y `rdd migrate` lo registra en
`migrations/0003_jobs.sql`. `SqliteQueue::connect` comprueba que existe y falla
nombrando esa migración si falta (RF-266).

La política del worker sale de `config/jobs_config.rs`:

```rust
// config/jobs_config.rs — política de `--worker` (§10.12, RF-265)
pub struct JobsConfig {
    pub concurrency: usize,
    pub lease_secs: u64,
    pub max_attempts: u32,
    pub backoff_ms: u64,
    pub shutdown_grace_secs: u64,
}

pub fn load() -> JobsConfig {
    JobsConfig {
        concurrency: super::env_or("WORKER_CONCURRENCY", "4").parse().unwrap_or(4),
        lease_secs: super::env_or("WORKER_LEASE_SECS", "30").parse().unwrap_or(30),
        max_attempts: super::env_or("WORKER_MAX_ATTEMPTS", "3").parse().unwrap_or(3),
        backoff_ms: super::env_or("WORKER_BACKOFF_MS", "500").parse().unwrap_or(500),
        shutdown_grace_secs: super::env_or("WORKER_SHUTDOWN_GRACE_SECS", "30")
            .parse()
            .unwrap_or(30),
    }
}
```

| Variable | Por defecto | Efecto |
|---|---|---|
| `WORKER_CONCURRENCY` | `4` | Trabajos ejecutados a la vez |
| `WORKER_LEASE_SECS` | `30` | Vigencia del *lease*; un trabajo sin `complete` vuelve a ser elegible al vencer |
| `WORKER_MAX_ATTEMPTS` | `3` | Intentos antes de pasar a `dead` |
| `WORKER_BACKOFF_MS` | `500` | Base de la espera exponencial entre intentos |
| `WORKER_SHUTDOWN_GRACE_SECS` | `30` | Espera máxima a los trabajos en curso al apagar |

El trabajo y su handler viven en `src/worker/`, fuera de `modules/`, porque la
cola es transversal: el handler llama al caso de uso público del módulo `tasks`
(RA-004) y no duplica la regla de negocio.

```rust
// worker/complete_task.rs — handler de `tasks.complete` (§10.12)
use rdd::jobs::{BoxFuture, Job, JobContext, JobHandler};
use rdd::Result;
use uuid::Uuid;

use crate::modules::tasks::TasksService;

#[derive(serde::Serialize, serde::Deserialize)]
pub struct CompleteTask {
    pub task_id: Uuid,
    pub owner_id: Uuid,
}

impl Job for CompleteTask {
    const KIND: &'static str = "tasks.complete";
}

pub struct CompleteTaskHandler;

impl JobHandler<CompleteTask> for CompleteTaskHandler {
    fn handle(&self, job: CompleteTask, ctx: JobContext) -> BoxFuture<'static, Result<()>> {
        Box::pin(async move {
            // Repetir la completación no cambia nada: el handler es idempotente.
            let svc = ctx.resolve::<TasksService>()?;
            svc.update_of(job.owner_id, job.task_id, None, Some(true))
                .await?;
            Ok(())
        })
    }
}
```

El controller gana una ruta asíncrona al lado de la síncrona: `PUT` sigue
completando en el acto y `POST /tasks/:id/complete` encola y responde **202** con
el `JobId`. La ruta lee la tarea con `get_of` (lectura filtrada por dueño, 404 si
es ajena) y usa `complete:<task_id>` como clave de idempotencia, de modo que dos
peticiones seguidas no crean dos trabajos. El módulo registra la cola como
`TaskQueue`, un envoltorio clonable de `Arc<dyn Queue>`, en el mismo contenedor
que resuelve el handler.

```rust
// modules/tasks/presentation/tasks_controller.rs — completación asíncrona (§26.12)
#[post("/:id/complete", status = 202)]
async fn complete_async(
    svc: TasksService,
    queue: TaskQueue,
    session: Session,
    id: Path<Uuid>,
) -> Result<Json<serde_json::Value>> {
    let task = svc.get_of(session.id, *id).await?;
    let job_id = queue
        .enqueue(
            NewJob::new(&CompleteTask {
                task_id: task.id,
                owner_id: session.id,
            })
            .idempotency_key(format!("tasks.complete:{}", task.id)),
        )
        .await?;
    Ok(Json(serde_json::json!({ "job_id": job_id.0 })))
}
```

El bloque de `main.rs` se ejecuta antes de arrancar el servidor, para que
`--worker` se combine con los montajes. El worker no abre puerto y comparte el
`ShutdownSignal` de la plataforma (RF-265, RF-267):

```rust
// main.rs — `--worker` (§10.12, §26.12)
if std::env::args().skip(1).any(|arg| arg == "--worker") {
    let jobs = config::jobs_config::load();
    let queue = SqliteQueue::connect(&database_url).await?;
    let worker = Worker::new(queue)
        .register::<CompleteTask>(CompleteTaskHandler)
        .config(
            WorkerConfig::new()
                .concurrency(jobs.concurrency)
                .lease(Duration::from_secs(jobs.lease_secs))
                .max_attempts(jobs.max_attempts)
                .backoff(Duration::from_millis(jobs.backoff_ms))
                .shutdown_grace(Duration::from_secs(jobs.shutdown_grace_secs)),
        );
    tokio::spawn(worker.run(shutdown.clone()));
}
```

**Sin Redis ni broker.** El demo no necesita infraestructura extra: la cola es
una tabla en la misma base SQLite y el worker corre en el mismo proceso. Redis y
los brokers quedan para un adaptador posterior sobre el mismo puerto `Queue`
(§2.2, ADR-33), y no hay cron, prioridad ni cancelación.

**Verificación (J-08).** `tests/jobs.rs` levanta el binario con `--worker` y
`RDD_MEMORY=1` en un puerto efímero, registra dos usuarios y crea una tarea con
cada uno. Comprueba que `POST /tasks/:id/complete` responde 202 con un `job_id`,
que la tarea queda `done` al consultarla por REST, que repetir la petición no
crea un trabajo nuevo y que el usuario B no completa la tarea de A. Con el mismo
binario sin `--worker`, `PUT /tasks/:id/complete` sigue respondiendo 200 de forma
síncrona. Al apagar con la señal de siempre, el worker termina lo que tenía en
curso dentro de `WORKER_SHUTDOWN_GRACE_SECS`.

### 26.13 Subida de archivos del demo

`example/todo-app --upload` monta el puerto de §10.13 en un módulo `files` y
expone la subida por HTTP. El modo se acumula con `--graphql`, `--openapi`,
`--static` y `--worker`; el binario habilita las cuatro nubes para que
`UPLOAD_DRIVER` elija en tiempo de ejecución:

```toml
rdd = { workspace = true, features = ["socket", "mcp", "mcp-http", "graphql", "openapi", "static-files", "jobs-sqlite", "upload-aws", "upload-azure", "upload-gcs", "upload-r2"] }
```

El demo no guarda metadata en la base: el objeto y sus cabeceras son la única
fuente. La clave es `files/{owner_id}/{id}`, donde `id` es un `Uuid` generado por
el servidor; el controller **nunca** acepta una clave del cliente, así que no hay
traversal ni acceso cruzado. Como el endpoint necesita el cuerpo binario y
`IntoResponse` cubre `Serialize`, `GET /files/:id` devuelve **metadata** en JSON y
no los bytes; descargar el objeto queda como extensión posterior (RF-277,
RF-278).

La política sale de `config/upload_config.rs`:

```rust
// config/upload_config.rs — driver y límite de `--upload` (§10.13, RF-277)
use rdd::upload::{AzureBlobStorage, GcsStorage, MemoryStorage, ObjectStorage, S3Storage};
use rdd::{Error, Result};
use std::sync::Arc;

pub fn max_bytes() -> usize {
    super::env_or("UPLOAD_MAX_BYTES", "8388608").parse().unwrap_or(8 * 1024 * 1024)
}

pub fn storage() -> Result<Arc<dyn ObjectStorage>> {
    let driver = super::env_or("UPLOAD_DRIVER", "memory");
    let config_err = |err| Error::Internal(err.into()); // fallo del operador (RF-041)
    match driver.as_str() {
        "memory" => Ok(Arc::new(MemoryStorage::with_max_bytes(max_bytes()))),
        "aws" => S3Storage::from_env().map(|s| Arc::new(s) as Arc<dyn ObjectStorage>)
            .map_err(config_err),
        "azure" => AzureBlobStorage::from_env().map(|s| Arc::new(s) as Arc<dyn ObjectStorage>)
            .map_err(config_err),
        "gcs" => GcsStorage::from_env().map(|s| Arc::new(s) as Arc<dyn ObjectStorage>)
            .map_err(config_err),
        other => Err(Error::internal(anyhow::anyhow!("UPLOAD_DRIVER desconocido: {other}"))),
    }
}
```

| Variable | Por defecto | Efecto |
|---|---|---|
| `UPLOAD_DRIVER` | `memory` | `memory`, `aws`, `azure` o `gcs`; con una nube se leen sus variables de §10.13 |
| `UPLOAD_MAX_BYTES` | `8388608` | Límite del objeto y del cuerpo de la petición mientras `--upload` está activo |

```rust
// main.rs — `--upload` (§10.13, §26.13)
if std::env::args().skip(1).any(|arg| arg == "--upload") {
    let storage = config::upload_config::storage()?;
    app = app
        .body_limit(config::upload_config::max_bytes())
        .module(modules::files::module(storage));
}
```

El módulo sigue las cuatro capas de §5 aunque no tenga tabla: `domain/file.rs`
valida el nombre original como value object (sin `/`, `\` ni controles y hasta
255 bytes), `application/files_use_cases.rs` construye la clave y llama al
puerto, `infrastructure/file_store.rs` envuelve el `Arc<dyn ObjectStorage>` para
resolverlo del contenedor y `presentation/files_controller.rs` publica las rutas.
El handler lee el nombre y el tipo por cabecera y el cuerpo con el extractor
`Bytes`:

```rust
// modules/files/presentation/files_controller.rs (§26.13)
#[controller("/files")]
pub struct FilesController;

#[post("", status = 201)]
async fn upload(
    svc: FilesService,
    session: Session,
    x_file_name: Header<String>,
    content_type: Header<String>,
    body: Bytes,
) -> Result<Json<FileMeta>> {
    svc.upload_of(session.id, FileName::parse(&x_file_name)?, content_type.clone(), body)
        .await
        .map(Json)
}

#[get("/:id")]
async fn meta(svc: FilesService, session: Session, id: Path<Uuid>) -> Result<Json<FileMeta>> {
    svc.meta_of(session.id, *id).await
}

#[delete("/:id", status = 204)]
async fn remove(svc: FilesService, session: Session, id: Path<Uuid>) -> Result<()> {
    svc.remove_of(session.id, *id).await
}
```

**Verificación (U-08).** `tests/upload.rs` levanta el binario con `--upload` y
`UPLOAD_DRIVER=memory` en un puerto efímero, registra dos usuarios y sube un
archivo con `POST /files` (`Content-Type: application/octet-stream`,
`X-File-Name: notas.txt`). Comprueba que responde 201 con `id`, `size` y
`content_type`, que `GET /files/:id` devuelve la misma metadata, que el usuario B
recibe 404 al leer o borrar el archivo de A, que `DELETE` responde 204 y el
`GET` posterior 404, que un cuerpo mayor que `UPLOAD_MAX_BYTES` responde 413 y
que sin `--upload` las tres rutas no existen. La lectura y el borrado reales del
objeto se cubren en U-01 y, con emulador, en U-07.

### 26.14 Captura de errores del demo

`example/todo-app --catch` inicializa el hub de §10.14, instala el gancho de
pánicos y monta el dashboard en `/rdd-catch`. El modo se acumula con `--graphql`,
`--openapi`, `--static`, `--worker` y `--upload`; el binario suma las tres
features de captura para que `REDIS_URL` decida el store en tiempo de ejecución:

```toml
rdd = { workspace = true, features = ["socket", "mcp", "mcp-http", "graphql", "openapi", "static-files", "jobs-sqlite", "upload-aws", "upload-azure", "upload-gcs", "upload-r2", "catch", "catch-redis", "catch-webhook"] }
```

Sin `REDIS_URL` los eventos viven en `SqlCatchStore`, que usa el **mismo
adaptador de BD que la app**: SQLite por defecto y, si `DATABASE_URL` apunta a
PostgreSQL u otro motor de §12, ese motor sin tocar `rdd-catch`. Así el
dashboard y la captura comparten base y los eventos sobreviven a un reinicio.
Con `REDIS_URL` el store es `RedisCatchStore` y el dashboard puede apuntar a la
misma instancia desde otro proceso; con `RDD_MEMORY` el adaptador es el
`MemoryBackend` del núcleo y el store SQL vive solo en memoria, igual que el
resto de la app. La migración `migrations/0004_catch.sql` crea las dos tablas
con el DDL de `SqlCatchStore::SCHEMA`; si faltan, el arranque de `--catch` falla
con un error que nombra la migración. La inicialización ocurre antes de abrir el
socket: un DSN mal formado, una conexión Redis rechazada o una tabla ausente
fallan el arranque (RF-119).

La política sale de `config/catch_config.rs`, que recibe el adaptador ya
conectado:

```rust
// config/catch_config.rs — store y configuración de `--catch` (§10.14, §26.14)
use std::sync::Arc;

use rdd::catch::{CatchConfig, CatchStore, RedisCatchStore, RedisClient, SqlCatchStore};
use rdd::db::DbAdapter;
use rdd::{Error, Result};

pub async fn load(
    adapter: Arc<dyn DbAdapter>,
) -> Result<(CatchConfig, Arc<dyn CatchStore>)> {
    let config = CatchConfig::from_env().map_err(|err| Error::Internal(err.into()))?;
    if let Some(url) = super::env_opt("REDIS_URL") {
        let client = RedisClient::connect(&url).map_err(|err| Error::Internal(err.into()))?;
        let store = RedisCatchStore::new(client).map_err(|err| Error::Internal(err.into()))?;
        // Una instancia caída se descubre al arrancar, no en la primera captura.
        store
            .ping()
            .await
            .map_err(|err| Error::Internal(err.into()))?;
        return Ok((config, Arc::new(store)));
    }
    let max = super::env_or("CATCH_MAX_EVENTS", "10000")
        .parse()
        .unwrap_or(10_000);
    let store = SqlCatchStore::new(adapter).max_events(max);
    // Sin las tablas, el arranque falla aquí y no en la primera petición.
    store.settings().await.map_err(|err| {
        Error::internal(anyhow::anyhow!(
            "store SQL de rdd-catch no disponible ({err}): aplica migrations/0004_catch.sql"
        ))
    })?;
    Ok((config, Arc::new(store)))
}
```

| Variable | Por defecto | Efecto |
|---|---|---|
| `DATABASE_URL` | `sqlite://todo-app.db` | Motor del store SQL: SQLite, PostgreSQL o cualquier adaptador de §12 |
| `REDIS_URL` | — | Con valor, `RedisCatchStore` en `redis://[:contraseña@]host:puerto[/db]`; sin él, store SQL |
| `CATCH_MAX_EVENTS` | `10000` | Tope del store SQL o en memoria; con Redis lo impone `RDD_CATCH_RETENTION_HOURS` |
| `RDD_CATCH_DSN` | — | Opcional; con DSN los eventos viajan a `POST {base}/api/{project_id}/store` y el dashboard local solo ve los que reciba su ingesta |
| `RDD_CATCH_ENVIRONMENT` | `development` | Entorno de todos los eventos |
| `RDD_CATCH_RELEASE` | versión del binario | Release de todos los eventos |
| `RDD_CATCH_TAGS` | — | Tags globales `clave=valor,clave=valor` |
| `RDD_CATCH_SAMPLE_RATE` | `1.0` | Muestreo determinista acotado a `[0, 1]` |
| `RDD_CATCH_RETENTION_HOURS` | `720` | Retención que el dashboard usa al podar y al crear los ajustes |
| `RDD_CATCH_PUBLIC_KEY` | `todo-app-public` | Clave pública de la ingesta cuando no hay DSN |
| `RDD_CATCH_PROJECT` | `todo-app` | Proyecto de la ingesta cuando no hay DSN |

`main.rs` inicializa el hub, registra la breadcrumb por petición y monta el
dashboard protegido por el JWT de administración:

El adaptador se resuelve una vez y se comparte entre la app y la captura, para
que no haya dos conexiones ni dos motores distintos:

```rust
// main.rs — un adaptador para la app y para `--catch` (§26.14)
let adapter: Arc<dyn DbAdapter> = if std::env::var("RDD_MEMORY").is_ok() {
    Arc::new(rdd::db::MemoryBackend::new())
} else {
    rdd::db::connect(&config::database_config::url()).await?
};
let app = App::new()
    // ... CORS, JWT, RateLimit, módulos y montajes ...
    .adapter(Arc::clone(&adapter));
```

```rust
// main.rs — `--catch` (§10.14, §26.14)
if std::env::args().skip(1).any(|arg| arg == "--catch") {
    let (config, store) = config::catch_config::load(Arc::clone(&adapter)).await?;
    rdd::catch::init(config, Arc::clone(&store))?;
    rdd::catch::install_panic_hook();
    let (key, project) = config::catch_config::ingest_key();
    let dashboard = rdd::catch::CatchHttp::new(store, rdd::catch::CatchHttpConfig::new()
        .ingest_key(key, project)
        .authorize(|req: &rdd::http::Request| match req.ext::<Session>() {
            Some(session) if session.role.satisfies(Role::Admin) => Ok(()),
            Some(_) => Err(Error::Forbidden),
            None => Err(Error::Unauthorized),
        }));
    platform = platform.catch(dashboard);
    mounted = true;
    app = app
        .middleware(middleware::catch_breadcrumb::CatchBreadcrumbs)
        .module(modules::catch_demo::module());
}
```

`JwtMiddleware` es global (§26.4), así que cuando `prepare` llega a `authorize`
la `Session` ya está en las extensiones: un visitante sin Bearer recibe 401, un
usuario autenticado 403 y solo un admin ve el dashboard y su API. La ingesta por
DSN no pasa por `authorize`: se autentica dentro de `CatchHttp` con
`x-rdd-catch-auth` (RF-288). `ingest_key` publica la clave y el proyecto cuando no
hay `RDD_CATCH_DSN`: el demo los toma de `RDD_CATCH_PUBLIC_KEY` y
`RDD_CATCH_PROJECT` (`todo-app-public` y `todo-app` por defecto). El Bearer se
pega en el panel de conexión de la UI y vive en `sessionStorage`; no se escribe
en la URL ni en el HTML.

`middleware/catch_breadcrumb.rs` deja una breadcrumb por petición identificada,
para que el error que ocurra después la lleve en su evento:

```rust
// middleware/catch_breadcrumb.rs — breadcrumb por petición (§26.14)
use std::future::Future;
use std::pin::Pin;

use rdd::http::NextArc;
use rdd::prelude::*;

pub struct CatchBreadcrumbs;

impl Middleware for CatchBreadcrumbs {
    fn handle<'a>(
        &'a self,
        req: Request,
        next: NextArc,
    ) -> Pin<Box<dyn Future<Output = Result<Response>> + Send + 'a>> {
        // El scope vive en un task-local y debe envolver el resto de la cadena:
        // abrirlo solo durante la inserción dejaría al handler fuera de él.
        Box::pin(rdd::catch::in_scope(async move {
            let method = req.method().clone();
            let path = req.uri().path().to_owned();
            rdd::catch::scope(|scope| {
                scope.add_breadcrumb(
                    Breadcrumb::new("http", format!("{method} {path}"))
                        .level(Level::Info),
                );
            });
            next(req).await
        }))
    }
}
```

Se registra al final de la cadena global, después de `RateLimit`: una petición
rechazada por el limitador no llega a la ruta y no necesita breadcrumb, y una que
sí llega deja el suyo antes de cualquier handler. El módulo `catch_demo` no tiene
tabla: expone un único `POST /catch-demo/fail` que construye un error, lo
captura con `rdd::catch::catch_err` y lo devuelve como `500` en Problem Details:

```rust
// modules/catch_demo/presentation/catch_demo_controller.rs (§26.14)
#[controller("/catch-demo")]
impl CatchDemoController {
    #[post("/fail", status = 500)]
    async fn fail() -> Result<()> {
        let err = anyhow::anyhow!("fallo de demostración de rdd-catch");
        rdd::catch::catch_err(&err);
        Err(Error::Internal(err))
    }
}
```

La ruta se documenta en OpenAPI solo cuando coinciden `--catch` y `--openapi`;
sin `--openapi` el documento no existe y sin `--catch` la ruta no se registra.
El dashboard no se documenta: es HTML y su contrato es el de §10.14.

**Verificación (K-10).** `tests/catch.rs` levanta el binario con `--catch
--openapi`, `REDIS_URL` sin definir y una base SQLite temporal preparada con
`migrations/0001_tasks.sql`, `0002_users.sql` y `0004_catch.sql`. Registra un
admin y un usuario, comprueba que sin Bearer `GET /rdd-catch` responde 401, que
el usuario recibe 403 y que el admin recibe el HTML con la app embebida y sin
`src`/`href` externos. Con el token del usuario, `POST /catch-demo/fail`
responde 500; con el del admin,
`GET /rdd-catch/api/issues` lista una incidencia con su huella,
`GET /rdd-catch/api/issues/:fingerprint` devuelve el detalle con stack y
breadcrumbs, y `GET /rdd-catch/api/overview` cuenta un evento y una incidencia.
El test configura un webhook contra un listener local, lo prueba desde
`POST /rdd-catch/api/settings/webhooks/test` y verifica la firma HMAC del cuerpo
recibido. La ingesta responde 401 sin `x-rdd-catch-auth` y con una clave ajena,
y 200 con la clave y el proyecto correctos. El test detiene y vuelve a arrancar
el binario sobre el mismo archivo SQLite: la incidencia sigue en el dashboard, lo
que prueba que el store es SQL y no memoria. Arrancar `--catch` con una base sin
`0004_catch.sql` falla nombrando la migración. Sin `--catch`, `/rdd-catch` y
`/catch-demo/fail` no existen. El caso K-07 cubre Redis cuando hay `REDIS_URL` y
K-11 cubre `SqlCatchStore` sobre `MemoryBackend`.
