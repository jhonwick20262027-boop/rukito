## Exploration: Codebase Analysis of RDD Framework

### Current State

This exploration investigates the RDD (REST DDD) framework codebase, a Rust workspace project structured as a specification-driven development project. The codebase follows principles similar to NestJS with minimalist philosophy, aiming to guide developers toward DDD organization without forcing advanced patterns.

### Executive Summary

The RDD framework is a mature Rust workspace (v0.15.1-draft) with 30+ crates implementing a hexagonal/DDD architecture. The core principle is "simple first" with a clear separation between `rdd-core` (the framework nucleus) and platform crates (`rdd-axum`, `rdd-hyper`). The project enforces strict dependency rules (RA-011 through RA-026) to prevent circular dependencies between platforms, adapters, and the core. extensive test coverage exists across all crates, with the project being well-documented through its RDD-SPEC.md specification document.

### Detailed Report

#### Architecture and Patterns

**Hexagonal/DDD Architecture**: The framework implements a true hexagonal architecture where:
- **Core (`rdd-core`)**: Defines the abstraction boundaries - `DbAdapter` trait, `HttpApp` struct, `RouteDef`, `Platform` trait, domain types (`Request`, `Response`, `BoxHandler`). The core knows NOTHING about HTTP frameworks, SQL drivers, or external services.
- **Platforms**: `rdd-axum` (default, ⚠️ V1) and `rdd-hyper` (own platform) serve the `HttpApp` defined in the core. They handle server-specific concerns like routing, WebSocket upgrades, and request handling.
- **Adapters**: Each database (SQLite via `rdd-sqlite`, PostgreSQL via `rdd-postgres`, MySQL via `rdd-mysql`) implements the `DbAdapter` port independently, depending only on `rdd-core` and their respective drivers.

**Key Design Principles** (from RDD-SPEC.md):
- P1: Simple first - one crate, one binary, no microservices
- P2: Domain knows nothing about HTTP or SQL
- P3: Minimal core, extras as packages
- P4: Core doesn't depend on any HTTP server
- P5: Clear error messages from macros
- P6: Bounded magic - macros generate predictable, documented code
- P7: Technical honesty - documented limitations, no simulation

#### Dependency Structure (RA-010 to RA-026)

The framework enforces strict one-way dependency rules:

```
rdd-core ← rdd (fachada) ← platforms (axum, hyper)
                                    ↓
                              adapters (sqlite, postgres, mysql, etc.)
```

Critical rules include:
- **RA-011**: `rdd-core`, `rdd-cors`, `rdd-logger` MUST NOT depend on axum/hyper
- **RA-014**: `rdd-core` MUST NOT have any database driver dependencies
- **RA-015**: Adapters depend ONLY on `rdd-core` and their driver (no inter-adapter dependence)
- **RA-017**: `rdd-socket` must NOT depend on platforms, Tower, or WebSocket clients
- **RA-021**: `rdd-axum → rdd-graphql` is allowed, but `rdd-graphql` must NOT depend on platforms

This creates a "dependency sink" where the core is the most abstract layer, and all external concerns flow inward through well-defined ports.

#### Tech Stack

- **Runtime**: Tokio 1.54
- **HTTP**: Axum (default) + Hyper (alternative)
- **SQL**: SQLx 0.9 with SQLite, PostgreSQL, MySQL support
- **Serialization**: Serde + Serde_JSON
- **Tracing**: tracing + tracing-subscriber
- **Testing**: cargo test with 100+ test functions across crates
- **IDs**: UUID
- **Error Handling**: anyhow + thiserror
- **Macros**: syn, quote, proc-macro2

#### Test Infrastructure

Extensive test coverage across the codebase:

- **rdd-core**: 100+ test functions across modules (app, di/container, db/memory, db/row, db/repo, db/value, http/routes, http/extract)
- **All crates** use `cargo test` (Rust built-in test runner)
- **Integration points**: Tests exercise the full stack from domain models through repos and use cases
- **No explicit test framework** beyond cargo test - no Jest, PyTest, etc.

#### Project Structure

```
rdd/
├── Cargo.toml              # workspace config
├── RDD-SPEC.md             # single source of truth
├── crates/
│   ├── rdd/               # façade: re-exports core + macros + platforms
│   ├── rdd-core/          # nucleus: App, DI, middlewares, errors, Repo<T>, DbAdapter, HttpApp, Platform
│   ├── rdd-macros/        # proc-macros
│   ├── rdd-axum/          # default platform (axum + features)
│   ├── rdd-sqlite/        # SQLite adapter (default DB)
│   ├── rdd-postgres/      # PostgreSQL adapter
│   ├── ... (25+ more crates)
│   └── rdd-cli/           # CLI binary `rdd`
├── example/todo-app/      # demo app (§26): TODO con JWT, roles, CORS, rate limit sobre SQLite
├── specs/                 # specification documents
└── todo-app-ddd/          # generated example app
```

#### Areas of Interest for Further Exploration

1. **Module system**: How `.module(...)` registers modules with the `HttpApp`
2. **Middleware composition**: Global, module, controller, and per-route middlewares
3. **Platform abstraction**: The `Platform` trait and how axum/hyper implement it differently
4. **Macro diagnostics**: How `rdd-macros` produce clear error messages
5. **Database adapter pattern**: How `DbAdapter` is implemented across SQLite, PostgreSQL
6. **Real-time features**: `rdd-socket` hub of rooms and presence via SSE (not WebSocket)
7. **MCP implementation**: JSON-RPC 2.0 over stdio and Streamable HTTP

#### Risks and Considerations

1. **Dependency complexity**: 30+ crates with strict dependency rules can be challenging to navigate
2. **Feature fatigue**: Many optional features (graphql, openapi, mcp, socket, upload, etc.) - enabling multiple features requires careful dependency management
3. **SQLite-only default**: The framework defaults to SQLite for local development; PostgreSQL requires explicit configuration
4. **Prisma dependency**: Uses Prisma CLI for schema/migrations; `prisma-client-rust` is unmaintained (§2.2)
5. **No distributed systems**: Hub is local to process; NATS/Kafka/Redis pub-sub are out of scope (§2.2)

### Recommendations

#### For New Development

1. **Start with core only**: Begin with `rdd-core` and `rdd-axum` (default) to understand the fundamental patterns before enabling optional features.

2. **Respect dependency rules**: When adding new crates or features, always verify dependency direction using `cargo tree` - violating RA-011 through RA-026 will cause compilation errors or architectural degradation.

3. **Use the module system**: The `.module(...)` pattern is the primary way to organize application logic. Study the todo-app example for practical usage.

4. **Leverage existing tests**: The codebase has extensive test coverage. New code should follow the same patterns (many `#[test]` and `#[tokio::test]` functions).

5. **Read the spec**: RDD-SPEC.md is the single source of truth. Any discrepancy between code and spec should be resolved by updating the code (per principle: "este documento manda").

#### Suggested Exploration Topics

If you want to dive deeper, these are the most valuable topics:

1. **Module registration and routing**: How modules define routes that get registered with the HttpApp
2. **Middleware chain composition**: Understanding the global → module → controller → per-path middleware hierarchy
3. **Database adapter implementation**: How a new SQL adapter would implement the DbAdapter port
4. **GraphQL integration**: The one-way dependency from rdd-axum → rdd-graphql and how GraphQL routes are mounted
5. **Error handling and Problem Details**: How the framework converts domain errors to HTTP responses

### Artifacts

No files were created or modified during this exploration. The analysis is based entirely on reading existing code and documentation.

### Next Recommended

Given the comprehensive understanding of the codebase, the recommended next step is to:

1. **Choose a specific exploration topic** from the areas identified above, OR
2. **Start a new SDD change** using `/sdd-new <change-name>` to implement a feature following the spec-driven workflow, OR
3. **Run `sdd-explore`** with a more specific topic (e.g., "GraphQL integration", "Module system", "Database adapter pattern")

The codebase is well-structured and documented, making it suitable for incremental feature development following the SDD workflow. The strict dependency rules (RA-011 to RA-026) provide excellent guidance for maintaining architectural integrity as the framework evolves.