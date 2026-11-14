-- Captura de errores del demo (§10.14, §26.14).
-- Copia exacta de `SqlCatchStore::SCHEMA`; el servidor no migra al arrancar
-- (RF-117), así que `--catch` falla al arrancar si estas tablas no existen y
-- nombra esta migración.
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
