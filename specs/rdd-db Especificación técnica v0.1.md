# rdd-db: Especificación técnica v0.1

**Estado:** borrador · **Fecha:** 24 de noviembre de 2026 · **Proyecto:** motor de base de datos documental para el framework rdd

## 1. Resumen

**rdd-db** es un motor de base de datos documental, escrito en Rust, diseñado como complemento nativo del framework rdd (REST + DDD). Se ofrece en dos modos que comparten el mismo núcleo: **embebido** (librería) y **servidor TCP** (acceso por red). Esta especificación cubre el alcance acordado: motor documental, transacciones con rollback, consultas tipadas, live queries y protocolo binario propio sobre TCP con TLS.

**Idea central:** en DDD un *agregado* es la unidad de consistencia. En rdd-db, **un agregado es un documento**, y una transacción típica modifica un único documento de forma atómica. Los números y umbrales de este documento son valores iniciales de diseño, a validar con benchmarks.

### 1.1 Objetivos

- Alto rendimiento en escrituras y lecturas puntuales por ID.
- Formato de documento binario *zero-copy*, idéntico en disco y en el cable.
- Transacciones ACID con aislamiento por snapshot y rollback barato.
- Consultas tipadas en tiempo de compilación, transmitidas como plan (IR), nunca como texto.
- Live queries: el servidor empuja diffs al cliente sin polling.
- Integración directa con rdd: puerto `Repository`, GraphQL/SSE, `rdd-socket`, CLI, migraciones.

### 1.2 No-objetivos (v1)

- Transacciones distribuidas entre varios nodos (two-phase commit).
- Lenguaje de consulta en texto (SQL o similar).
- Consenso y alta disponibilidad automática (se planifica para fase posterior).
- Búsqueda de texto completo y consultas geoespaciales.
- Compatibilidad con el protocolo de MongoDB u otras bases.

## 2. Arquitectura general

### 2.1 Modos de despliegue

| Modo | Descripción | Uso típico |
| --- | --- | --- |
| Embebido | El motor es una librería dentro del proceso | Tests, herramientas, apps de un solo nodo |
| Servidor | Proceso `rdd-db-server` que expone el motor por TCP + TLS | Producción, varias instancias de API |

### 2.2 Estructura del workspace

| Crate | Responsabilidad |
| --- | --- |
| `rdd-db-core` | Formato de documento (RDoc), codec, tipos base |
| `rdd-db-storage` | WAL, memtable, SSTables, compactación, MVCC |
| `rdd-db-index` | Índices secundarios por path |
| `rdd-db-query` | DSL tipado, IR, planificador, ejecutor |
| `rdd-db-tx` | Transacciones, write set, validación de conflictos |
| `rdd-db-live` | Registro de suscripciones y cálculo de diffs |
| `rdd-db-proto` | Frames, mensajes, codec de red |
| `rdd-db-server` | Servidor TCP, autenticación, límites, administración |
| `rdd-db-client` | Cliente async, pool de conexiones |
| `rdd-db-derive` | Macros `#[derive(Aggregate)]` |
| `rdd-db-rdd` | Adaptador del puerto `Repository` de rdd |

### 2.3 Flujo de una petición

1. El cliente construye la consulta con el DSL tipado y la compila a IR.
2. El IR viaja en un frame `QUERY` (o `PREPARE` + `QUERY` con `plan_id`).
3. El servidor valida, planifica y ejecuta sobre un snapshot MVCC.
4. Los documentos se devuelven como bytes crudos en frames `RESULT`, sin re-serialización.
5. El cliente interpreta los bytes con el mismo codec RDoc.

## 3. Modelo de datos y formato de documento

### 3.1 Conceptos

- **Base de datos:** espacio de nombres con sus credenciales y límites.
- **Colección:** conjunto de documentos del mismo tipo de agregado, con `collection_id: u32`.
- **Documento:** registro identificado por `DocId`, con una versión (`commit_ts`).
- **DocId:** 16 bytes, UUIDv7 (ordenable por tiempo). El cliente puede proporcionarlo o dejar que lo genere el motor.

### 3.2 Formato RDoc

Formato binario autodescriptivo. Permite leer un campo sin deserializar el documento completo.

```
+---------+---------+-----------+-----------+-------------+
| magic   | version | flags     | total_len | field_count |
| u8 0xD0 | u8      | u16       | u32       | u16         |
+---------+---------+-----------+-----------+-------------+
| tabla de campos (ordenada por field_id):                |
|   field_id u32 | type u8 | offset u32                   |
+---------------------------------------------------------+
| área de valores (little-endian, alineada a 8 bytes)     |
+---------------------------------------------------------+
```

- **Nombres internados:** los nombres de campo se guardan una sola vez en un diccionario por colección (`field_name → field_id`). El documento solo lleva IDs numéricos.
- **Búsqueda de campo:** búsqueda binaria en la tabla de campos, O(log n), sin copias.
- **Subdocumentos y arrays:** usan la misma estructura recursiva con su propia tabla de offsets.
- **Límite de tamaño:** 16 MiB por documento (igual al tamaño máximo de frame).

### 3.3 Tipos soportados

| Tipo | Representación |
| --- | --- |
| `null`, `bool` | 1 byte |
| `i64`, `u64`, `f64` | 8 bytes little-endian |
| `decimal128` | 16 bytes (para dinero) |
| `string` | longitud `u32` + UTF-8 |
| `bytes` | longitud `u32` + datos |
| `uuid` | 16 bytes |
| `timestamp` | `i64` en microsegundos desde epoch UTC |
| `array` | longitud + tabla de offsets + elementos |
| `document` | RDoc anidado |
| `ref` | `collection_id` + `DocId` (referencia a otro agregado) |

### 3.3.1 Orden de claves

Las claves en el motor KV se codifican para que el orden de bytes coincida con el orden lógico:

```
key = [collection_id u32 BE][doc_id 16 bytes][!commit_ts u64 BE]
```

El timestamp se guarda invertido, de modo que la versión más reciente de un documento aparece primero al recorrer.

### 3.4 Versionado de esquema

Cada documento lleva `schema_version: u16` en su cabecera. Las migraciones de rdd se expresan como funciones `vN → vN+1` sobre el documento y se aplican de forma **perezosa al leer** (y se reescriben al próximo guardado), sin bloquear la base con un `ALTER TABLE` masivo. Una migración eager opcional recorre la colección en segundo plano.

## 4. Almacenamiento

### 4.1 Estrategia por fases

| Fase | Decisión |
| --- | --- |
| MVP | Usar un motor KV existente (`fjall` o `redb`) detrás del trait `KvEngine`, para validar el formato, las consultas y el protocolo |
| v1 | Motor LSM propio, con WAL propio e integración de MVCC |

El trait `KvEngine` aísla el almacenamiento, de modo que el reemplazo no afecta al resto del sistema.

### 4.2 Diseño del LSM propio (v1)

- **WAL** con *group commit*: varias transacciones comparten un único `fsync`. En Linux, backend opcional con `io_uring`.
- **Memtable** como skiplist concurrente, con tamaño objetivo de 64 MiB antes de ser congelada y volcada.
- **SSTables** inmutables: bloques de 4 KiB con compresión LZ4, índice de bloques, *bloom filter* por tabla y checksum por bloque.
- **Compactación** por niveles, en hilos de fondo, con límite de ancho de banda para no degradar la latencia en primer plano.
- **Caché de bloques** propia, con política de reemplazo tipo CLOCK o TinyLFU.

### 4.3 MVCC y recolección de versiones

- Cada commit recibe un `commit_ts` monótono creciente (`u64`).
- Una lectura con `read_ts` ve, por cada documento, la última versión con `commit_ts <= read_ts`.
- Un documento eliminado se guarda como *tombstone* con su propio `commit_ts`.
- Durante la compactación se descartan las versiones anteriores a la **marca de agua mínima**: el menor `read_ts` entre todas las transacciones y suscripciones activas.
- Por eso el servidor limita la duración de las transacciones (ver sección 6.6).

### 4.4 Durabilidad y recuperación

Registro del WAL:

```rust
struct WalRecord {
    commit_ts: u64,
    ops: Vec<Op>,   // todas las escrituras de una transacción
    crc32c: u32,    // cubre todo el registro
}

enum Op {
    Put    { collection: u32, id: DocId, doc: Bytes, expected_version: u64 },
    Delete { collection: u32, id: DocId, expected_version: u64 },
}
```

Al arrancar, el motor reproduce el WAL desde el último punto de control. Un registro con CRC inválido, o truncado por un corte, se descarta completo: una transacción queda **totalmente aplicada o totalmente ausente**.

**Modos de durabilidad configurables:**

| Modo | Comportamiento |
| --- | --- |
| `sync` (por defecto) | El commit responde tras `fsync` del WAL |
| `group` | `fsync` agrupado cada N ms (por defecto 2 ms) |
| `async` | Responde antes del `fsync`; solo para datos no críticos |

## 5. Índices

### 5.1 Tipos

- **Primario:** por `DocId`, siempre presente.
- **Secundario simple:** sobre un path (`direccion.ciudad`).
- **Compuesto:** varios paths ordenados (`estado, creada`).
- **Único:** rechaza duplicados dentro de la colección.
- **Parcial:** solo indexa documentos que cumplen un predicado.
- **Sobre arrays:** una entrada por elemento (multi-key).

### 5.2 Almacenamiento y consistencia

Cada índice es un espacio de claves propio dentro del mismo motor KV:

```
index_key = [index_id u32][valor codificado][doc_id 16][!commit_ts u64]
```

Las entradas de índice se escriben **en el mismo registro WAL** que el documento, así que índice y documento nunca quedan desincronizados tras un fallo. La creación de un índice sobre datos existentes se hace en segundo plano (*backfill*) y el índice solo se usa cuando termina.

## 6. Transacciones y rollback

### 6.1 Niveles

| Nivel | Garantía | Costo |
| --- | --- | --- |
| Un agregado | Atómico por diseño (un registro WAL) | Mínimo |
| Varios agregados, un nodo | Snapshot isolation con control optimista | Medio |
| Varios nodos | Fuera de alcance v1 | N/A |

### 6.2 Ciclo de vida

1. **BEGIN:** se asigna `read_ts` (último commit visible) y un `tx_id`.
2. **Lecturas:** ven el snapshot de `read_ts`, sin bloquear a otros.
3. **Escrituras:** se acumulan en un *write set* local (en el cliente cuando es posible); no tocan el motor.
4. **COMMIT:** validación y aplicación atómica.
5. **ROLLBACK:** se descarta el write set. No existe *undo log*.

### 6.3 Validación al commit

```
sección crítica (serializada por el escritor de commits):
  para cada (colección, id, expected_version) en write_set:
      si versión_actual(doc) != expected_version  →  Conflict
  si modo serializable:
      para cada predicado/clave en read_set:
          si existe un commit posterior a read_ts que lo afecte  →  Conflict
  commit_ts = siguiente()
  escribir WalRecord(commit_ts, ops)  +  fsync según modo de durabilidad
  aplicar a memtable e índices
  publicar commit_ts como visible
```

La sección crítica solo valida versiones en memoria, por lo que es muy corta. El `fsync` se agrupa entre transacciones (group commit).

### 6.4 Aislamiento

- **Snapshot isolation** (por defecto).
- **Serializable (SSI)** opcional por transacción, validando también el read set.

### 6.5 Savepoints

Un savepoint es la longitud actual del write set. `rollback_to(sp)` trunca el buffer local; no genera tráfico de red.

### 6.6 Límites

| Parámetro | Valor inicial |
| --- | --- |
| Duración máxima de transacción | 30 s |
| Operaciones por transacción | 10 000 |
| Tamaño del write set | 64 MiB |
| Transacciones abiertas por conexión | 8 |
| Reintentos automáticos por conflicto (cliente) | 5, con backoff exponencial y jitter |

### 6.7 Idempotencia

`TX_COMMIT` incluye una `idempotency_key` (UUID). El servidor conserva el resultado de las claves recientes (ventana de 10 minutos). Si el cliente pierde la respuesta por un corte de red y reenvía, recibe el resultado original sin duplicar la escritura.

### 6.8 Eventos de dominio (outbox)

El registro WAL de un commit puede incluir **eventos de dominio** del agregado. Se guardan atómicamente con el cambio de estado y el *live-hub* los publica solo después del commit. Nunca se emiten eventos de transacciones abortadas.

## 7. Protocolo de red (TCP + TLS)

### 7.1 Transporte

- TCP con **TLS 1.3 obligatorio por defecto** (`rustls`). El modo sin TLS solo se habilita con una opción explícita, pensada para desarrollo local.
- Puerto por defecto: `7878`.
- `TCP_NODELAY` activado; *keepalive* a nivel de TCP y `PING`/`PONG` a nivel de protocolo.
- Todos los enteros del protocolo son **big-endian**; los payloads de documentos usan RDoc (little-endian, ver sección 3).

### 7.2 Frame

```
+------------+-------------+--------+--------+------------------+
| len  u32   | stream_id   | kind   | flags  | payload          |
|            | u32         | u8     | u8     | len bytes        |
+------------+-------------+--------+--------+------------------+
```

- `len` es el tamaño del payload. Máximo: **16 MiB**; un frame mayor cierra la conexión.
- `stream_id` identifica una operación lógica. Los IDs iniciados por el cliente son impares. El stream `0` es de control de la conexión.
- **Flags:** bit 0 `END_STREAM`, bit 1 `COMPRESSED` (LZ4), bit 2 `MORE` (el mensaje continúa en el siguiente frame).
- Los mensajes mayores que el frame máximo se fragmentan con el flag `MORE`.

### 7.3 Tipos de frame

| Código | Nombre | Dirección | Función |
| --- | --- | --- | --- |
| 0x01 | `HELLO` | C→S | Versión de protocolo y capacidades |
| 0x02 | `HELLO_OK` | S→C | Versión acordada, límites del servidor |
| 0x03 | `AUTH` | C→S | Credenciales (JWT o usuario/clave) y base de datos |
| 0x04 | `AUTH_OK` | S→C | Sesión autenticada |
| 0x10 | `PREPARE` | C→S | Registra un plan IR y pide un `plan_id` |
| 0x11 | `PREPARED` | S→C | Devuelve el `plan_id` |
| 0x12 | `QUERY` | C→S | Ejecuta un plan IR o un `plan_id` con parámetros |
| 0x13 | `RESULT` | S→C | Lote de documentos RDoc |
| 0x20 | `WRITE` | C→S | Escritura de un solo agregado (transacción implícita) |
| 0x21 | `WRITE_OK` | S→C | `commit_ts` y versión resultante |
| 0x30 | `TX_BEGIN` | C→S | Abre una transacción interactiva |
| 0x31 | `TX_BEGIN_OK` | S→C | `tx_id`, `read_ts` |
| 0x32 | `TX_OP` | C→S | Lectura o escritura dentro de la transacción |
| 0x33 | `TX_COMMIT` | C→S | Write set completo + `idempotency_key` |
| 0x34 | `TX_COMMIT_OK` | S→C | `commit_ts` |
| 0x35 | `TX_ROLLBACK` | C→S | Libera la transacción en el servidor |
| 0x40 | `SUBSCRIBE` | C→S | Abre una live query |
| 0x41 | `SUBSCRIBED` | S→C | Confirma y envía el estado inicial |
| 0x42 | `DIFF` | S→C | Cambio incremental |
| 0x43 | `UNSUBSCRIBE` | C→S | Cierra la suscripción |
| 0x50 | `CANCEL` | C→S | Cancela una operación en curso |
| 0x51 | `WINDOW_UPDATE` | ambos | Concede crédito de flujo |
| 0x52 | `PING` | ambos | Comprobación de vida |
| 0x53 | `PONG` | ambos | Respuesta a `PING` |
| 0x7F | `ERROR` | S→C | Error asociado a un stream |

### 7.4 Establecimiento de conexión

1. El cliente abre TCP y completa el handshake TLS.
2. `HELLO` → `HELLO_OK`: negociación de versión y capacidades (compresión, tamaño máximo de frame, número máximo de streams concurrentes).
3. `AUTH` → `AUTH_OK`: autenticación y selección de base de datos.
4. Cualquier frame distinto de `HELLO`/`AUTH` antes de autenticar cierra la conexión. Hay un *timeout* de 5 s para completar el handshake.

### 7.5 Multiplexación y pipelining

- Una conexión admite hasta **256 streams concurrentes** (negociable).
- El cliente puede enviar varias peticiones sin esperar respuesta (*pipelining*).
- Las respuestas de distintos streams pueden intercalarse; las de un mismo stream llegan en orden.

### 7.6 Control de flujo

Control por créditos, por stream y para la conexión completa:

- Cada stream empieza con una ventana de 256 KiB.
- El emisor no puede enviar más payload que el crédito disponible.
- El receptor repone crédito con `WINDOW_UPDATE` a medida que consume.
- Una suscripción lenta solo bloquea su propio stream. Si supera el límite de mensajes pendientes, el servidor la cierra con `ERROR (SLOW_CONSUMER)`.

### 7.7 Errores

Un `ERROR` lleva: `code: u16`, `retryable: bool`, `message: string` y `details` opcionales.

| Código | Nombre | Reintentable |
| --- | --- | --- |
| 1 | `PROTOCOL` | No (cierra la conexión) |
| 2 | `AUTH_FAILED` | No |
| 3 | `PERMISSION_DENIED` | No |
| 10 | `NOT_FOUND` | No |
| 11 | `DUPLICATE_KEY` | No |
| 20 | `CONFLICT` (versión o validación) | Sí |
| 21 | `TX_TIMEOUT` | Sí |
| 30 | `LIMIT_EXCEEDED` | No |
| 31 | `SLOW_CONSUMER` | Sí |
| 40 | `OVERLOADED` | Sí, con backoff |
| 50 | `INTERNAL` | Depende |

### 7.8 Seguridad del parser

El parser del protocolo es la superficie expuesta a la red y debe tratarse como entrada hostil:

- Validación de longitud **antes** de reservar memoria.
- Límites por conexión: bytes pendientes, streams, transacciones abiertas y planes preparados.
- Fuzzing continuo (`cargo-fuzz`) de decodificación de frames, mensajes, IR y RDoc.
- Un frame malformado cierra la conexión; nunca provoca *panic*.
- Verificación de RDoc recibido del cliente (offsets dentro de rango, tipos coherentes) antes de aceptarlo.

### 7.9 Versionado

`HELLO` lleva `major.minor`. Un cambio de `major` rompe compatibilidad; un cambio de `minor` solo añade tipos de frame o campos opcionales, que los extremos antiguos deben ignorar.

## 8. Modelo de consultas

### 8.1 DSL tipado

La consulta se escribe en Rust y el compilador verifica los campos y los tipos. `#[derive(Aggregate)]` genera los accesores:

```rust
let activas = tareas
    .filter(|t| t.estado.eq(Estado::Activa) & t.asignado.eq(user_id))
    .order_by(|t| t.creada.desc())
    .limit(20)
    .fetch()
    .await?;
```

### 8.2 Plan intermedio (IR)

El DSL se compila a un árbol de operadores serializable. Es el único formato de consulta que acepta el servidor:

| Operador | Función |
| --- | --- |
| `Scan(colección)` | Recorrido completo |
| `IndexLookup(índice, rango)` | Búsqueda por índice |
| `Get(id)` | Lectura puntual |
| `Filter(predicado)` | Filtro sobre campos |
| `Project(shape)` | Proyección de campos |
| `Resolve(ref, shape)` | Resuelve una referencia a otro agregado |
| `Sort(clave, dirección)` | Ordenación |
| `Limit(n, offset)` | Paginación |
| `Aggregate(grupo, funciones)` | `count`, `sum`, `min`, `max`, `avg` |

Los valores variables van como **parámetros** separados del plan. Esto elimina por diseño la inyección y permite reutilizar planes.

### 8.3 Planes preparados

`PREPARE` registra un plan por conexión (o por base de datos) y devuelve un `plan_id`. Las ejecuciones posteriores envían solo `plan_id` + parámetros, con un tamaño típico de pocas decenas de bytes.

### 8.4 Consultas por forma (`shape`)

La consulta declara la estructura del resultado, incluyendo agregados referenciados. El servidor resuelve las referencias con `Resolve` en una sola petición, evitando el problema N+1 desde la API:

```rust
tareas.filter(|t| t.estado.eq(Estado::Activa))
      .shape(|t| (t.titulo, t.asignado.resolve(|u| u.nombre)))
```

### 8.5 Planificador

Planificador por reglas en v1: elige el índice con el predicado más selectivo, aplica el filtro restante en memoria y empuja `Limit` hacia abajo. Un optimizador por costos con estadísticas queda para fases posteriores. El comando `explain` devuelve el plan elegido.

### 8.6 Resultados

Los resultados se envían en lotes `RESULT` (hasta el tamaño de frame), con el último marcado `END_STREAM`. Se utiliza paginación por *cursor* (última clave vista), no por `offset`, para evitar degradación en colecciones grandes.

## 9. Live queries

### 9.1 Funcionamiento

1. El cliente envía `SUBSCRIBE` con un plan IR de filtro.
2. El servidor responde con `SUBSCRIBED` y el conjunto inicial (opcional).
3. En cada commit, el *live-hub* evalúa los documentos modificados contra los filtros activos y emite un `DIFF` por cada suscripción afectada.

### 9.2 Tipos de diff

| Tipo | Contenido |
| --- | --- |
| `Added` | Documento nuevo que entra en el resultado |
| `Updated` | Versión anterior y nueva (o solo los campos cambiados) |
| `Removed` | `DocId` del documento que sale del resultado |

Un documento que deja de cumplir el filtro genera `Removed`; uno que empieza a cumplirlo genera `Added`.

### 9.3 Garantías

- **Orden:** los diffs de una suscripción llegan en orden de `commit_ts`.
- **Atomicidad:** todos los cambios de un mismo commit llegan en un único frame `DIFF`.
- **Reanudación:** cada `DIFF` lleva su `commit_ts`. Al reconectar, el cliente envía `SUBSCRIBE` con `resume_from`; si el servidor aún conserva ese tramo del log, reenvía lo perdido; si no, devuelve un nuevo estado inicial.
- **Entrega:** *al menos una vez* con reanudación; los diffs son idempotentes por `(DocId, commit_ts)`.

### 9.4 Límites

Máximo de suscripciones por conexión y por base de datos, tamaño de la cola por suscripción y política `SLOW_CONSUMER` descrita en 7.6. Las suscripciones cuentan para la marca de agua de MVCC (ver 4.3).

## 10. Servidor

### 10.1 Concurrencia

- Runtime **tokio** multi-hilo en v1.
- Una tarea por conexión, con lectura y escritura desacopladas por canales acotados.
- Un único *escritor de commits* serializa la validación; las lecturas no pasan por él.
- Evolución futura: modelo *thread-per-core* con particionado por hash de `DocId`.

### 10.2 Autenticación y autorización

- Autenticación por **JWT** (consistente con rdd) o usuario/clave con hash `argon2`.
- Permisos por base de datos y colección: `read`, `write`, `admin`.
- Los permisos se verifican en el servidor para cada plan antes de ejecutarlo.

### 10.3 Límites y protección

| Recurso | Límite inicial |
| --- | --- |
| Conexiones totales | 10 000 |
| Memoria por consulta | 256 MiB |
| Tiempo máximo por consulta | 30 s |
| Planes preparados por conexión | 1 000 |
| Frames por segundo por conexión | configurable (*rate limit*) |

Cuando el servidor está saturado responde `OVERLOADED` en lugar de encolar sin límite.

### 10.4 Administración

Endpoint HTTP separado (puerto distinto, solo en red interna):

- `/health` (vivo) y `/ready` (listo para tráfico).
- `/metrics` en formato Prometheus.
- Operaciones: crear/eliminar índices, forzar compactación, crear *snapshot*, listar conexiones y transacciones lentas.

### 10.5 Configuración

Archivo `rdd-db.toml`, con sobreescritura por variables de entorno. Ejemplo de secciones: `[server]`, `[tls]`, `[storage]`, `[limits]`, `[auth]`.

### 10.6 Copias de seguridad

- *Snapshot* consistente: se fija un `read_ts` y se copian los SSTables inmutables (casi sin impacto en el servicio).
- Restauración por punto en el tiempo: snapshot + reproducción del WAL hasta un `commit_ts`.

## 11. Cliente e integración con rdd

### 11.1 Cliente

```rust
let db = RddDb::connect("rdd://app@host:7878/mi_app")
    .tls(true)
    .pool_size(16)
    .await?;
```

- Pool de conexiones con reconexión automática y *backoff*.
- Reintentos solo para operaciones idempotentes o con `idempotency_key`.
- API de transacciones por *closure* con reintento ante `CONFLICT` y *rollback* automático al devolver `Err` o al hacer `drop`.

### 11.2 Adaptador para rdd

- El crate `rdd-db-rdd` implementa el puerto `Repository<A: Aggregate>` de la capa de dominio, igual que el patrón puerto/adaptador de `rdd-upload`.
- Cambiar de SQLite a rdd-db es cambiar de adaptador, sin tocar el dominio.

### 11.3 Puntos de integración

| Componente rdd | Integración |
| --- | --- |
| CLI | `rdd g module tareas --store rdd-db` genera agregado y repositorio; `rdd db up` levanta el servidor local |
| Migraciones | Migraciones de esquema de agregado (sección 3.4) |
| GraphQL / SSE | `watch()` alimenta las suscripciones SSE |
| `rdd-socket` | Los diffs se distribuyen por salas WebSocket |
| `rdd-catch` | Almacén de errores como documentos (carga de escritura intensiva) |
| `rdd-bench` | Escenarios comparativos contra SQLite, con p50/p95/p99 |

## 12. Replicación y alta disponibilidad (fase posterior)

1. **Réplica de lectura asíncrona:** el líder envía los registros WAL a seguidores por el mismo protocolo (`REPLICATE`). Los seguidores sirven lecturas con consistencia eventual y reportan su retraso.
2. **Failover manual:** promoción de un seguidor mediante comando de administración.
3. **Consenso (Raft):** evaluación de `openraft` para elección de líder automática y replicación síncrona por quórum.

## 13. Observabilidad y calidad

### 13.1 Métricas clave

Latencia de commit y de consulta (p50/p95/p99), tamaño del group commit, tiempo de `fsync`, conflictos por segundo, versiones retenidas, profundidad de compactación, conexiones activas, suscripciones y *lag* de diffs, rechazos por `OVERLOADED`. Trazas con `tracing`.

### 13.2 Estrategia de pruebas

| Tipo | Herramienta | Qué valida |
| --- | --- | --- |
| Unitarias y de propiedades | `proptest` | Codec RDoc y frames: *round-trip* y ausencia de pánicos |
| Fuzzing | `cargo-fuzz` | Parser de red, IR y RDoc |
| Simulación de fallos | Fallos inyectados en WAL y disco | Recuperación tras cortes en cada punto del commit |
| Concurrencia | `loom` | Entrelazados del escritor de commits y MVCC |
| Red | `turmoil` | Particiones, retrasos, desconexiones a mitad de transacción |
| Invariantes | Test de transferencias | La suma de saldos nunca cambia bajo concurrencia |
| Rendimiento | `criterion` + `rdd-bench` | Regresiones de rendimiento en CI |

### 13.3 Hipótesis de rendimiento (a falsar)

Estas cifras son hipótesis para un solo nodo, no promesas. Cada una debe poder fallar en los benchmarks de la sección 13.4:

- Lectura puntual por ID: p99 inferior a 1 ms sobre red local.
- Escritura de un agregado con `sync`: p99 inferior a 5 ms.
- Escalado casi lineal de lecturas con el número de núcleos.
- Cada hito debe medirse contra SQLite y, si es posible, contra otra base documental en el mismo hardware.

### 13.4 Metodología de benchmarks y criterios de éxito

El LSM propio (M9) solo se construye si M1 y M3 cumplen los umbrales de esta sección. Los umbrales son propuestas: se fijan y se publican antes de medir, para no ajustarlos a los resultados.

**Reglas de metodología**

- Mismo hardware, kernel y sistema de archivos para todos los motores; disco NVMe documentado y gobernador de CPU fijo.
- Mismo nivel de durabilidad: `sync` solo se compara con `sync`. Un modo `async` nunca se enfrenta a un competidor con `fsync`.
- Dos tamaños de datos: uno que cabe en caché y otro de al menos 4 veces la RAM.
- Arranque en frío y estado caliente se miden por separado.
- Mínimo 10 ejecuciones por escenario; se reporta mediana y rango, con p50, p95, p99 y p99.9.
- Latencia con carga abierta (tasa de llegada fija) para evitar *coordinated omission*; throughput con carga cerrada.
- Competidores con configuración razonable para la carga, no con valores por defecto sin ajustar.
- Scripts, configuración y resultados crudos publicados en el repositorio y ejecutables con `rdd-bench`.

**Cargas de trabajo**

| Carga | Descripción |
| --- | --- |
| A | Lectura puntual por ID, distribución Zipfian |
| B | Escritura de agregados (inserción y actualización), documentos de 1 KiB y 10 KiB |
| C | Mixta: 90 % lecturas, 10 % escrituras |
| D | Lectura de un solo campo en documentos de 2 KiB |
| E | Consulta por índice secundario con límite de 20 |
| F | Transferencias concurrentes con invariante de saldos |
| G | Live queries: 1 000 suscripciones, tiempo desde el commit hasta recibir el `DIFF` |

**Criterios por hito**

| Hito | Se compara con | Se continúa si |
| --- | --- | --- |
| M1: formato RDoc | `serde_json`, `bson` | Lectura de un campo (carga D) al menos 5 veces más rápida que `serde_json` y 2 veces más que `bson`; tamaño igual o menor que BSON |
| M3: motor KV | SQLite (WAL, `synchronous=FULL`), redb, fjall, RocksDB | La capa de rdd-db añade como máximo 15 % de p99 sobre el motor KV usado directamente; igual o mejor que SQLite en cargas A, B y C |
| M5: red | MongoDB y PostgreSQL (JSONB) en red local | p99 menor en cargas A y B con la misma durabilidad |
| M9: LSM propio | M3 con el motor KV base | Solo se inicia si el perfil de M3 muestra más de 30 % del tiempo en almacenamiento; se mantiene si mejora al menos 20 % el p99 de las cargas B y C |

**Regla de decisión**

- Si M1 falla, se diagnostica y se corrige el formato antes de seguir.
- Si M3 no alcanza la paridad con SQLite, el motor propio no se justifica por velocidad: el valor del proyecto queda en la integración (DSL tipado, live queries, protocolo, DDD) sobre un motor KV existente.
- Los resultados, favorables o no, se publican con la metodología completa.

## 14. Hoja de ruta

| Hito | Contenido | Resultado verificable |
| --- | --- | --- |
| M1 | RDoc + codec + benchmarks | Lectura de campo sin deserializar; comparativa con `serde_json` |
| M2 | Trait `Repository` en rdd con adaptador in-memory de rdd-db | API validada con un módulo real |
| M3 | Motor KV sobre `fjall`/`redb`, WAL y recuperación | Tests de fallos pasando |
| M4 | Índices secundarios y DSL tipado + IR | Consultas por índice con `explain` |
| M5 | Protocolo, servidor mínimo y cliente | `HELLO`, `AUTH`, `QUERY`, `WRITE` de extremo a extremo; fuzzing en CI |
| M6 | Transacciones MVCC, idempotencia, savepoints | Test de transferencias concurrentes |
| M7 | Live queries y conexión con SSE y `rdd-socket` | Diffs en el explorer GraphQL |
| M8 | TLS, auth, límites, métricas, administración | Despliegue de referencia |
| M9 | LSM propio y group commit | Mejora medible frente a M3 |
| M10 | Réplicas de lectura y backups | Restauración a punto en el tiempo |

## 15. Riesgos

| Riesgo | Impacto | Mitigación |
| --- | --- | --- |
| Complejidad del LSM y la compactación | Alto | Empezar sobre `fjall`/`redb` y reemplazar solo con evidencia de benchmarks |
| Bugs de durabilidad | Muy alto | Simulación de fallos desde M3; no publicar sin ella |
| Parser de red expuesto | Alto | Fuzzing, límites estrictos, TLS por defecto |
| Versiones antiguas acumuladas por transacciones largas | Medio | Límite de duración, marca de agua visible en métricas |
| Cliente lento tumba al servidor | Medio | Control de flujo y `SLOW_CONSUMER` |
| Alcance excesivo | Alto | Respetar los no-objetivos de v1 y entregar por hitos |
| Compatibilidad de protocolo entre versiones | Medio | Negociación en `HELLO`, campos opcionales, política de versiones |

## 16. Decisiones abiertas

1. **Nombre y distribución:** nombre definitivo del motor y de los crates (`rdd-db`).
2. **Motor de partida para M3:** `fjall` (LSM, mejor escritura) o `redb` (B+tree, mejor lectura).
3. **Validación:** confirmar control optimista como estrategia por defecto (recomendado para agregados DDD).
4. **Modo por defecto de durabilidad:** `sync` o `group`.
5. **SQLite en rdd:** si rdd-db pasa a ser el almacén por defecto o queda como opción adicional.
6. **Licencia** del proyecto.
7. **Drivers para otros lenguajes:** qué lenguajes priorizar tras el cliente Rust (el IR facilita TypeScript y Python).

## 17. Alineación con la plataforma y decisiones cerradas

Esta sección hace que el documento sea la especificación completa del motor cuando se lee por separado de la plataforma. Complementa y, si hay conflicto, prevalece sobre la sección 16. La visión de conjunto está en «Rukito RDD: solución consolidada».

### 17.1 Decisiones cerradas

| Decisión abierta (sección 16) | Resolución | Se revisa cuando |
| --- | --- | --- |
| Motor de partida para M3 | `fjall` detrás del trait `KvEngine`; `redb` como alternativa a comparar | Benchmark de M3 |
| Validación de transacciones | Control optimista con reintentos | Si la contención real exige locks |
| Modo de durabilidad por defecto | `sync`; `group` opt-in; `async` solo para datos no críticos | Benchmarks de escritura |
| Relación con SQLite en rdd | rdd-db es una opción adicional; no reemplaza a SQLite como valor por defecto hasta demostrar paridad medida (sección 13.4) | Tras M3 |
| Licencia | Núcleo Apache-2.0 (open core); evaluar BSL solo si aparece riesgo real de reventa como servicio | Antes de la beta pública |
| Drivers de otros lenguajes | Rust y TypeScript primero | Según demanda |
| Nombre del motor | Sigue abierta (decisión no técnica) | Antes de la beta pública |

### 17.2 Autorización por documento (políticas)

El motor debe evaluar políticas por documento; la sección 10.2 solo cubría permisos por colección.

- Una política es un predicado tipado, compilado al IR, sobre el documento y el contexto de autenticación (`auth.sub`, `auth.role` y claims).
- Operaciones: `read`, `insert`, `update` y `delete`. En `update` se evalúa tanto el documento antiguo como el nuevo.
- **Denegar por defecto:** sin política no se permite ninguna operación, salvo al rol `service`.
- En lecturas, la política se añade al plan como filtro obligatorio antes del planificador y se combina con el índice elegido.
- En live queries, se evalúa para cada diff antes de enviarlo. Un documento que deja de ser legible para el usuario se emite como `Removed`.
- Se almacenan en la colección del sistema `_system.policies`, versionadas junto con las migraciones, y se cachean ya compiladas. Un cambio de política invalida la caché en el commit.
- **Hipótesis a falsar (sección 13.4):** el sobrecosto de evaluar políticas en las cargas A, B y C es inferior al 10 % en p99.

### 17.3 Contexto de autenticación en el protocolo

- Las conexiones autenticadas con credencial `service` (gateway y servicios internos) pueden adjuntar un `auth_context` (`sub`, `role`, claims y expiración) en `QUERY`, `WRITE`, `TX_BEGIN` y `SUBSCRIBE`. Se señala con el bit 3 de `flags` (`AUTH_CTX`).
- Las conexiones con otras credenciales no pueden adjuntarlo y se evalúan con su propia identidad.
- El servidor evalúa las políticas con ese contexto. Una operación `service` sin contexto omite las políticas y queda registrada en auditoría.
- Los claims los valida el gateway; rdd-db solo confía en conexiones `service` autenticadas (se recomienda TLS mutuo).

### 17.4 Eventos de dominio y outbox

- Los eventos viajan en el mismo registro WAL que el cambio de estado (sección 6.8).
- Se entregan a los consumidores (live-hub y cola de funciones) **al menos una vez**. La clave de idempotencia es `(commit_ts, índice del evento)`.
- Un stream de tipo `events` en `SUBSCRIBE` permite filtrar por colección y nombre de evento, con reanudación mediante `resume_from`.
- Retención configurable de eventos (por defecto 7 días) para permitir la reanudación.
- Solo los consumidores `service` pueden suscribirse a eventos sin filtrar; los clientes finales reciben diffs ya filtrados por política.

### 17.5 Colecciones del sistema

Prefijos reservados: `_system.*`, `_auth.*`, `_storage.*` y `_functions.*`. Solo son accesibles con credenciales de servicio; los roles `anon` y `authenticated` nunca las leen ni escriben directamente.

### 17.6 API de administración requerida por `rdd-admin`

| Capacidad | Descripción |
| --- | --- |
| Catálogo | Listar colecciones, esquemas y versiones de esquema |
| Índices | Crear y eliminar índices, con *backfill* en segundo plano |
| Migraciones | Aplicar migraciones de agregado, perezosas o eager |
| Políticas | Crear, versionar, simular y desactivar políticas |
| Backups | Snapshots y restauración a un punto en el tiempo |
| Diagnóstico | `explain`, consultas lentas, estadísticas y marca de agua de MVCC |

### 17.7 Adaptadores hacia la plataforma

- `KvEngine`: aísla el almacenamiento (`fjall`, `redb` o LSM propio).
- `ControlStore`: puerto que la plataforma usa para sus metadatos. El crate `rdd-db-rdd` ofrece el adaptador rdd-db, que sustituye al adaptador SQLite cuando el motor alcance madurez.

### 17.8 Efecto sobre la hoja de ruta

- Las políticas por documento (17.2) se incorporan entre M4 y M6.
- El `auth_context` (17.3) entra con el protocolo en M5.
- Los eventos y el outbox (17.4) llegan con las transacciones y las live queries, en M6 y M7.
- La puerta de salida de M1 y M3 sigue siendo la de la sección 13.4; si M3 no alcanza la paridad con SQLite, el valor del motor queda en la integración y no en la velocidad.
