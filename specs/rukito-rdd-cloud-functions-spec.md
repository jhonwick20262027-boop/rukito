# Rukito RDD Cloud Functions

## Propuesta de extensión arquitectónica y especificación inicial

**Estado:** Propuesta técnica para revisión\
**Proyecto:** Rukito RDD\
**Objetivo:** Incorporar capacidades de Cloud Functions al ecosistema
Rukito RDD sin crear un segundo framework ni romper la arquitectura
existente.

------------------------------------------------------------------------

## 1. Resumen ejecutivo

Este documento propone una extensión de Rukito RDD para permitir que los
desarrolladores definan, desplieguen y ejecuten funciones bajo demanda,
mediante endpoints HTTP y, en futuras versiones, invocaciones
asíncronas.

La experiencia de desarrollo debe sentirse nativa de RDD: convenciones
consistentes, integración con sus abstracciones, CLI y crates
existentes.

La propuesta **no plantea reescribir Rukito en Rust**: Rukito ya está
desarrollado en Rust. Se propone ampliar el ecosistema mediante crates
independientes y contratos públicos compatibles con la arquitectura
actual.

La implementación debe comenzar con un runtime de procesos aislados y
evolucionar, cuando los contratos y restricciones estén validados, hacia
WebAssembly/Wasmtime y opcionalmente MicroVMs.

> Importante: este documento es una propuesta de diseño basada en la
> documentación pública y el contexto disponible. Antes de implementar,
> hay que contrastar nombres, APIs, traits, macros, ciclo de vida y
> dependencias con el código fuente real de Rukito. Los nombres de
> crates y firmas de ejemplo son provisionales.

## 2. Objetivos

### 2.1 Objetivos funcionales

-   Definir funciones usando una API idiomática de Rukito.
-   Ejecutar funciones bajo demanda.
-   Exponer funciones mediante rutas HTTP.
-   Desplegar versiones identificables e inmutables.
-   Administrar variables y secretos por proyecto/función.
-   Configurar límites de ejecución.
-   Obtener logs, métricas y errores por invocación.
-   Permitir ejecuciones síncronas y asíncronas.
-   Escalar workers de manera independiente del Gateway.
-   Mantener compatibilidad con los módulos y extensiones actuales de
    RDD.

### 2.2 Objetivos no funcionales

-   Aislamiento entre funciones y proyectos.
-   Límites verificables de CPU, memoria, tiempo y concurrencia.
-   No bloquear el runtime HTTP principal.
-   Despliegues reproducibles y versionados.
-   Observabilidad desde el primer MVP.
-   Separación entre plano de control y plano de ejecución.
-   Seguridad por defecto: mínimo privilegio.

### 2.3 Fuera del alcance inicial

-   Crear una plataforma multi-región.
-   Garantizar compatibilidad WASM con cualquier crate del ecosistema
    Rust.
-   Ejecutar código arbitrario de terceros sin aislamiento reforzado.
-   Implementar facturación comercial completa.
-   Replicar todas las características de Supabase Edge Functions desde
    la primera versión.

## 3. Principios de diseño

1.  **No modificar innecesariamente `rdd-core`.** El core debe seguir
    siendo pequeño y no acoplarse al proveedor de ejecución.
2.  **Extensiones mediante crates.** Runtime, CLI, worker y adaptadores
    deben tener responsabilidades separadas.
3.  **Contratos explícitos.** La función recibe un contexto y una
    petición mediante tipos estables.
4.  **Separación de control y ejecución.** El plano de control gestiona
    proyectos, despliegues y versiones; el plano de ejecución invoca
    código.
5.  **Aislamiento real.** Un límite lógico en una API no sustituye el
    aislamiento del sistema operativo o de la virtualización.
6.  **Evolución por etapas.** Primero validar el contrato y el modelo
    operativo; después optimizar el arranque y el aislamiento.
7.  **Compatibilidad con RDD.** Reutilizar autenticación, logging,
    manejo de errores, jobs y abstracciones existentes cuando sea
    técnicamente correcto.

## 4. Arquitectura propuesta

### 4.1 Vista general

``` text
                    Developer
                        |
                    Rukito CLI
                        |
                Build / Package
                        |
                 Control Plane
          +-------------+-------------+
          |             |             |
       Projects      Registry     Deployments
          |             |             |
          +-------------+-------------+
                        |
                 Artifact Storage
                        |
                    Gateway
             Auth / Routing / Limits
                        |
                    Dispatcher
                        |
                 Queue (async only)
                        |
                 Execution Workers
             +----------+----------+
             |          |          |
          Worker 1   Worker 2   Worker N
             |          |          |
          Runtime    Runtime    Runtime
             +----------+----------+
                        |
               Logs / Metrics / Traces
```

### 4.2 Plano de control (Control Plane)

Responsable de operaciones administrativas y de despliegue:

-   Crear y administrar proyectos.
-   Registrar funciones.
-   Gestionar versiones y despliegues.
-   Validar configuración y permisos.
-   Publicar artefactos.
-   Gestionar secretos y variables.
-   Consultar estado de workers y despliegues.

El plano de control no debe ejecutar directamente el código de usuario.

### 4.3 Plano de ejecución (Execution Plane)

Responsable de recibir invocaciones y ejecutar funciones:

-   Resolver proyecto, función y versión.
-   Validar autorización de invocación.
-   Aplicar rate limits y cuotas.
-   Seleccionar un worker.
-   Preparar el contexto de ejecución.
-   Ejecutar con límites.
-   Capturar resultado, logs y métricas.
-   Liberar recursos.

### 4.4 Gateway

Responsabilidades:

-   Resolver rutas de funciones.
-   Validar JWT/API keys según la política configurada.
-   Aplicar límites de tamaño de request.
-   Aplicar rate limiting.
-   Propagar un `request_id`/`invocation_id`.
-   Enviar la invocación al dispatcher.
-   Normalizar respuestas y errores.

Ruta pública propuesta:

``` http
POST /functions/{function_name}
```

Ruta versionada opcional:

``` http
POST /functions/{function_name}/versions/{version}
```

La ruta exacta debe alinearse con el router y las convenciones HTTP ya
implementadas en RDD.

## 5. Organización de crates

Los nombres son sugeridos y deben ajustarse a la nomenclatura real del
workspace.

``` text
crates/
├── rdd-core/
├── rdd-macros/
├── rdd-axum/
├── rdd-jobs/
├── rdd-upload/
│
├── rdd-functions/
│   ├── src/
│   │   ├── lib.rs
│   │   ├── function.rs
│   │   ├── context.rs
│   │   ├── request.rs
│   │   ├── response.rs
│   │   ├── error.rs
│   │   └── registry.rs
│
├── rdd-functions-runtime/
│   ├── src/
│   │   ├── lib.rs
│   │   ├── executor.rs
│   │   ├── lifecycle.rs
│   │   ├── limits.rs
│   │   └── isolation.rs
│
├── rdd-functions-worker/
│   ├── src/
│   │   ├── lib.rs
│   │   ├── worker.rs
│   │   ├── dispatcher.rs
│   │   └── health.rs
│
└── rdd-functions-cli/
    └── src/
        ├── main.rs
        └── commands/
```

### 5.1 `rdd-functions`

Define el contrato público para desarrollar funciones. No debe depender
de detalles concretos de Firecracker, Docker o Wasmtime.

Responsabilidades:

-   Tipos de request/response.
-   Contexto de invocación.
-   Errores normalizados.
-   Contrato de función.
-   Registro y metadatos.

### 5.2 `rdd-functions-runtime`

Abstrae la ejecución y el ciclo de vida:

-   Cargar artefactos.
-   Crear entornos de ejecución.
-   Aplicar límites.
-   Cancelar ejecuciones.
-   Capturar resultados.
-   Liberar recursos.

### 5.3 `rdd-functions-worker`

Proceso desplegable que consume invocaciones y ejecuta funciones. Debe
poder escalar independientemente del Gateway.

### 5.4 `rdd-functions-cli`

Integra los comandos de funciones con el CLI existente, sin crear una
segunda herramienta de línea de comandos si `rdd-cli` ya ofrece un
mecanismo de subcomandos.

## 6. API pública propuesta

La sintaxis siguiente es ilustrativa. Debe implementarse con las macros,
tipos y convenciones reales de RDD.

``` rust
use rdd::functions::prelude::*;

#[cloud_function]
pub async fn hello(
    ctx: FunctionContext,
    req: FunctionRequest,
) -> FunctionResult {
    Ok(FunctionResponse::json(serde_json::json!({
        "message": "Hello from Rukito",
        "request_id": ctx.request_id(),
        "method": req.method()
    })))
}
```

### 6.1 Contrato conceptual

``` rust
pub trait CloudFunction: Send + Sync + 'static {
    async fn call(
        &self,
        context: FunctionContext,
        request: FunctionRequest,
    ) -> FunctionResult;
}
```

La sintaxis de `async fn` en traits depende de la versión de Rust y de
las decisiones de compatibilidad del proyecto. Se puede usar
`async-trait` o un tipo de future explícito si la MSRV lo requiere.

### 6.2 FunctionContext

Debe ofrecer únicamente capacidades explícitas:

``` rust
pub struct FunctionContext {
    invocation_id: InvocationId,
    project_id: ProjectId,
    function_name: String,
    version: String,
    deadline: Instant,
}
```

API conceptual:

``` rust
impl FunctionContext {
    pub fn invocation_id(&self) -> &InvocationId;
    pub fn project_id(&self) -> &ProjectId;
    pub fn function_name(&self) -> &str;
    pub fn version(&self) -> &str;
    pub fn remaining_time(&self) -> Duration;
    pub fn logger(&self) -> &FunctionLogger;
}
```

No exponer secretos indiscriminadamente. El acceso a secretos debe ser
explícito y sujeto a permisos.

### 6.3 Request y Response

La API debe permitir:

-   Método HTTP.
-   Headers permitidos.
-   Query parameters.
-   Body con límite de tamaño.
-   Identificador de invocación.
-   Status code.
-   Headers de respuesta permitidos.
-   Body JSON o binario, según soporte.

Evitar copiar sin necesidad todo el objeto interno del servidor HTTP al
contrato portable de la función.

## 7. Modelo de ejecución e aislamiento

### 7.1 Etapa 1: proceso aislado

Para el primer MVP se recomienda ejecutar cada función como un proceso
separado, empaquetado en una imagen de contenedor o entorno equivalente.

Ventajas:

-   Compatible con ejecutables Rust nativos.
-   No exige portar inmediatamente todo el framework a WASI.
-   Permite probar el contrato de funciones.
-   Facilita separar el worker del servidor principal.

Requisitos mínimos:

-   Usuario no privilegiado.
-   Filesystem de solo lectura cuando sea posible.
-   Directorio temporal limitado.
-   Límites de memoria y CPU.
-   Timeout y terminación forzada.
-   Límites de procesos y descriptores.
-   Seccomp/AppArmor o controles equivalentes.
-   Red deshabilitada por defecto o con allowlist.
-   Sin acceso al socket Docker ni al host.
-   Secretos entregados solo a la función autorizada.

**Advertencia:** un contenedor comparte el kernel del host; no equivale
a una MicroVM. Para código multi-tenant no confiable, debe evaluarse
aislamiento reforzado antes de ofrecerlo como entorno seguro.

### 7.2 Etapa 2: WebAssembly con Wasmtime

Integrar Wasmtime detrás de una interfaz de runtime:

``` rust
pub trait FunctionExecutor: Send + Sync {
    async fn execute(
        &self,
        artifact: FunctionArtifact,
        invocation: Invocation,
        limits: ExecutionLimits,
    ) -> Result<InvocationOutput, ExecutionError>;
}
```

El runtime WASM debe controlar:

-   Memoria máxima.
-   Fuel o presupuesto de ejecución.
-   Interrupción por deadline.
-   WASI y capacidades disponibles.
-   Acceso a filesystem.
-   Acceso a red mediante interfaces explícitas.
-   Límites de concurrencia.

No asumir que cualquier crate Rust compila a WASM. El target, WASI y las
dependencias permitidas deben documentarse y probarse.

### 7.3 Etapa 3: MicroVM

Evaluar Firecracker u otra tecnología de MicroVM para workloads que
requieran aislamiento reforzado.

No es requisito del MVP. Añadir MicroVM implica gestionar imágenes,
kernel, snapshots, networking, almacenamiento, ciclo de vida y capacidad
del host.

## 8. Ciclo de vida de una invocación

``` text
HTTP Request
    |
    v
Gateway
    |
    v
Resolve project/function/version
    |
    v
Authentication & authorization
    |
    v
Rate limit / request validation
    |
    v
Dispatcher
    |
    v
Select worker
    |
    v
Prepare isolated execution context
    |
    v
Execute function
    |
    +----> Success: serialize response
    |
    +----> Error: normalize error
    |
    v
Persist logs and metrics
    |
    v
Release execution resources
    |
    v
HTTP Response
```

Cada invocación debe tener un identificador único y correlacionable con
logs, trazas y métricas.

## 9. Despliegue y CLI

Si `rdd-cli` ya existe, añadir subcomandos a su estructura actual.

Comandos propuestos:

``` bash
rdd functions new hello
rdd functions dev
rdd functions list
rdd functions deploy hello
rdd functions deploy hello --env production
rdd functions logs hello
rdd functions invoke hello
rdd functions secrets set API_KEY
```

### 9.1 Estructura de proyecto sugerida

``` text
my-rukito-app/
├── Cargo.toml
├── rdd.toml
└── functions/
    ├── hello/
    │   ├── Cargo.toml
    │   └── src/
    │       └── lib.rs
    └── webhook/
        ├── Cargo.toml
        └── src/
            └── lib.rs
```

La estructura final debe adaptarse al generador de módulos existente y
evitar introducir convenciones incompatibles.

### 9.2 Configuración propuesta

``` toml
[functions]
runtime = "native-process"
default_timeout_ms = 10000
default_memory_mb = 128
max_request_body_mb = 2

[functions.hello]
entrypoint = "hello"
timeout_ms = 5000
memory_mb = 128
concurrency = 10

[functions.webhook]
entrypoint = "webhook"
timeout_ms = 15000
memory_mb = 256
concurrency = 5
```

La configuración debe validarse antes del despliegue. No permitir que
una función eleve sus límites por encima de las cuotas del proyecto.

## 10. Modelo de datos inicial

Esquema conceptual; adaptar tipos, naming y migraciones al estándar de
persistencia actual.

### projects

-   `id`
-   `name`
-   `created_at`

### functions

-   `id`
-   `project_id`
-   `name`
-   `description`
-   `created_at`

Restricción única sugerida: `(project_id, name)`.

### function_versions

-   `id`
-   `function_id`
-   `version`
-   `artifact_digest`
-   `runtime`
-   `configuration`
-   `created_at`

La versión publicada debe ser inmutable.

### deployments

-   `id`
-   `function_version_id`
-   `environment`
-   `status`
-   `deployed_at`
-   `created_at`

### invocations

-   `id`
-   `function_version_id`
-   `status`
-   `started_at`
-   `finished_at`
-   `duration_ms`
-   `memory_peak_bytes`
-   `error_code`

Evitar guardar bodies sensibles por defecto. Los logs deben tener
políticas de retención y redacción de secretos.

## 11. Seguridad

La seguridad es un requisito central, no una mejora posterior.

### 11.1 Aislamiento

-   Una función no debe leer memoria ni archivos privados de otra.
-   No montar el filesystem del host.
-   No compartir secretos entre proyectos.
-   No ejecutar como root.
-   Limitar CPU, memoria, tiempo, procesos y almacenamiento temporal.
-   Aplicar políticas de red por defecto restrictivas.
-   No permitir acceso al daemon Docker desde la función.
-   Separar credenciales del plano de control y del plano de ejecución.

### 11.2 Autenticación y autorización

-   Validar JWT/API keys en el Gateway según configuración.
-   Separar permisos de administración, despliegue e invocación.
-   Aplicar autorización por proyecto y función.
-   Rotar secretos y evitar registrarlos en logs.
-   Usar TLS en comunicaciones entre servicios.

### 11.3 Abuso y límites

-   Rate limiting por proyecto y función.
-   Límite de invocaciones concurrentes.
-   Límite de tamaño de request y response.
-   Deadline estricto.
-   Cuotas por proyecto.
-   Protección contra loops, forks y agotamiento de recursos.

## 12. Observabilidad

Métricas mínimas:

-   Invocaciones totales.
-   Invocaciones exitosas y fallidas.
-   Latencia p50, p95 y p99.
-   Tiempo de inicialización.
-   Duración de ejecución.
-   Memoria máxima.
-   Workers activos y ocupados.
-   Cola pendiente.
-   Errores por función y versión.

Logs estructurados sugeridos:

``` json
{
  "timestamp": "2026-01-01T12:00:00Z",
  "level": "INFO",
  "project_id": "project_123",
  "function": "hello",
  "version": "v1",
  "invocation_id": "inv_123",
  "duration_ms": 18,
  "status": "success"
}
```

El ejemplo es ilustrativo. No registrar tokens, cookies, secretos ni
payloads sensibles.

## 13. Integración con módulos RDD existentes

Antes de implementar, realizar un mapeo explícito entre capacidades
actuales y las nuevas:

  -----------------------------------------------------------------------
  Capacidad existente                 Posible reutilización
  ----------------------------------- -----------------------------------
  `rdd-core`                          Tipos base y contratos, sin
                                      acoplarlo al runtime

  Macros RDD                          Declaración/registro de funciones
                                      si el diseño actual lo permite

  Adaptador HTTP                      Integración del Gateway con el
                                      servidor existente

  JWT                                 Validación de identidad y
                                      autorización

  `rdd-catch`                         Normalización de errores donde
                                      corresponda

  Logger                              Logs estructurados y correlación

  `rdd-jobs`                          Invocaciones asíncronas si su
                                      semántica y garantías encajan

  `rdd-upload`                        Posible almacenamiento de
                                      artefactos, si ofrece las garantías
                                      necesarias
  -----------------------------------------------------------------------

No asumir que una funcionalidad existente sirve directamente para un
entorno multi-tenant. Revisar sus límites, ciclo de vida, seguridad y
garantías.

## 14. Fases de implementación

### Fase 0 --- Auditoría del framework

Antes de escribir código:

-   Revisar el workspace y crates reales.
-   Identificar MSRV y versiones de Rust.
-   Revisar `App`, `Platform`, router y ciclo de vida.
-   Revisar macros y registro de módulos.
-   Revisar logging, JWT, errores y jobs.
-   Identificar cómo se construyen y distribuyen los binarios.
-   Definir qué partes son públicas y estables.

**Entregable:** documento de compatibilidad y decisiones arquitectónicas
(ADR).

### Fase 1 --- Contrato de funciones

-   Crear tipos de request, response, context y error.
-   Definir el trait o interfaz de ejecución.
-   Implementar registro local.
-   Añadir pruebas unitarias.
-   Crear una función de ejemplo.

**Criterio de aceptación:** una función puede registrarse e invocarse
localmente sin desplegar infraestructura distribuida.

### Fase 2 --- Runtime local

-   Implementar executor de proceso.
-   Aplicar timeout y límites del sistema operativo.
-   Capturar stdout/stderr de forma controlada.
-   Normalizar errores y códigos de salida.
-   Implementar health checks.

**Criterio de aceptación:** una función termina correctamente, falla de
forma controlada y no puede superar los límites configurados.

### Fase 3 --- Gateway y CLI

-   Integrar rutas de invocación.
-   Añadir autenticación y autorización.
-   Implementar `functions dev` e `invoke`.
-   Registrar invocaciones y logs.
-   Validar configuración.

**Criterio de aceptación:** una función local se invoca por HTTP y
produce logs correlacionados.

### Fase 4 --- Deployments y workers

-   Registro de versiones.
-   Almacenamiento de artefactos.
-   Worker separado del Gateway.
-   Dispatcher y cola para invocaciones asíncronas.
-   Despliegues y rollback a versiones anteriores.

**Criterio de aceptación:** el Gateway puede enviar una invocación a un
worker independiente y recuperar el resultado.

### Fase 5 --- Aislamiento WASM

-   Integrar Wasmtime detrás de `FunctionExecutor`.
-   Definir target WASI compatible.
-   Aplicar límites de memoria y fuel.
-   Definir capacidades WASI.
-   Crear suite de pruebas de aislamiento.

**Criterio de aceptación:** funciones compiladas para el target
soportado se ejecutan con límites y permisos verificables.

### Fase 6 --- Escalamiento y MicroVM

-   Escalado horizontal de workers.
-   Gestión de workers calientes.
-   Autoscaling según cola y concurrencia.
-   Evaluación de Firecracker.
-   Pruebas de carga y aislamiento multi-tenant.

**Criterio de aceptación:** despliegue reproducible, aislamiento
validado y escalamiento medido bajo carga.

## 15. Pruebas obligatorias

### Funcionalidad

-   Función exitosa.
-   Función que devuelve error.
-   Función con body inválido.
-   Función inexistente.
-   Versión inexistente.
-   Invocación sin autorización.
-   Invocación con timeout.

### Límites y resiliencia

-   Bucle infinito.
-   Consumo excesivo de memoria.
-   Request demasiado grande.
-   Response demasiado grande.
-   Concurrencia por encima de la cuota.
-   Worker terminado inesperadamente.
-   Artefacto corrupto.
-   Cola saturada.

### Seguridad

-   Intento de leer archivos del host.
-   Intento de acceder a secretos de otro proyecto.
-   Acceso a red no autorizado.
-   Intento de elevar privilegios.
-   Acceso al socket Docker.
-   Fuga de datos entre invocaciones.

Las pruebas deben ejecutarse en el mismo tipo de entorno y configuración
que se ofrecerá en producción.

## 16. Decisiones arquitectónicas pendientes

Estas decisiones deben cerrarse después de auditar el repositorio:

1.  ¿Las funciones serán crates Rust independientes o módulos dentro de
    una aplicación RDD?
2.  ¿El contrato público usará tipos HTTP propios o adaptadores sobre
    los tipos existentes?
3.  ¿El MVP ejecutará binarios nativos en contenedores o procesos con
    aislamiento reforzado?
4.  ¿Qué target WASI y qué dependencias se soportarán?
5.  ¿`rdd-jobs` puede reutilizarse para invocaciones asíncronas o se
    requiere una cola dedicada?
6.  ¿Qué base de datos y object storage utiliza o contempla la
    plataforma?
7.  ¿Cómo se gestionarán secretos y credenciales por proyecto?
8.  ¿Qué garantías de aislamiento se exigirán para código de terceros?

## 17. Recomendación final

La ruta recomendada es:

1.  Auditar Rukito RDD y documentar sus contratos reales.
2.  Diseñar `rdd-functions` como extensión pública y estable.
3.  Implementar un runtime local con un executor intercambiable.
4.  Separar Gateway y Worker.
5.  Añadir despliegues versionados, logs y secretos.
6.  Incorporar Wasmtime cuando el contrato y las dependencias estén
    preparados.
7.  Evaluar MicroVMs cuando el modelo multi-tenant y el nivel de riesgo
    lo justifiquen.

La decisión más importante es mantener el motor intercambiable. El
framework define cómo se desarrolla una función; el runtime define dónde
y bajo qué límites se ejecuta.

Así Rukito puede ofrecer una experiencia de Cloud Functions integrada
sin quedar atado desde el principio a Docker, Wasmtime o Firecracker.

------------------------------------------------------------------------

## 18. Referencias técnicas

-   Rukito RDD --- documentación:
    https://jhonwick20262027-boop.github.io/rukito/
-   Rukito RDD --- repositorio:
    https://github.com/jhonwick20262027-boop/rukito
-   Wasmtime: https://wasmtime.dev/
-   Wasmtime documentation: https://docs.wasmtime.dev/
-   Firecracker: https://firecracker-microvm.github.io/
-   WASI: https://wasi.dev/

**Nota de implementación:** esta especificación no afirma que las APIs,
crates o firmas propuestas existan ya en el repositorio. Deben
reconciliarse con el código fuente antes de abrir PRs o modificar crates
existentes.
