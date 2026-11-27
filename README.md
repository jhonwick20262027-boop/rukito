# rdd

> rdd es un framework REST para Rust con diseño guiado por dominio (DDD). Genera
> APIs organizadas en cuatro capas —domain, application, infrastructure y
> presentation— sobre tipos HTTP neutrales y Problem Details (RFC 9457). El CLI
> crea el proyecto, genera módulos y aplica migraciones; SQLite es la base local
> por defecto y PostgreSQL está soportado mediante adaptadores sobre SQLx.

- Lenguaje: Rust 2024 (MSRV 1.94); runtime tokio.
- Regla de oro: las reglas de negocio viven en el aggregate; el controller nunca
  decide.
- Scaffold por módulo: `domain/`, `application/`, `infrastructure/` y
  `presentation/`, sin carpetas vacías.
- Licencia MIT; repositorio `https://github.com/jhonwick20262027-boop/rukito`.

## Instalación

```powershell
# Linux / macOS
curl -fsSL https://jhonwick20262027-boop.github.io/rukito/install.sh | sh

# Windows (PowerShell)
powershell -NoProfile -Command "iex (irm 'https://raw.githubusercontent.com/jhonwick20262027-boop/rukito/main/docs/install.ps1')"

# Desde el código fuente
cargo install --path crates/rdd-cli
```

Detalles en la [guía de instalación](https://jhonwick20262027-boop.github.io/rukito/guide/instalacion.html).

## Inicio rápido

```powershell
rdd new todo-app
cd todo-app
rdd migrate      # paso obligatorio: el servidor no migra al arrancar (RF-188)
rdd run          # usa `rdd run --memory` para omitir la base de datos
```

## Despliegue serverless

`rdd new <nombre> --serverless --cloud <nube>` añade al proyecto el manifiesto
**`serverless.toml`** (§14.4, RF-293). Es un archivo **cloud-agnóstico**: el
mismo archivo describe el despliegue en todas las nubes soportadas, porque todas
ejecutan la misma imagen de contenedor de la app Rust/Axum.

```powershell
rdd new todo-app --serverless --cloud gcp      # Google Cloud Run
rdd new todo-app --serverless --cloud azure    # Azure Container Apps
rdd new todo-app --serverless --cloud aws      # AWS Lambda (imagen) / App Runner
```

Las dos banderas se exigen mutuamente (RF-293): ni `--serverless` sin `--cloud`
ni `--cloud` sin `--serverless` escriben nada, para no fijar una nube por
defecto que el operador no eligió.

El proyecto generado es el mismo scaffold de siempre —app Axum, `main.rs` y
`config/`—; lo que cambia es el despliegue. La plataforma serverless inyecta el
puerto en la variable `PORT`, que `src/config/app_config.rs` ya lee (§15.1), y el
manifiesto declara el sondeo de arranque en `/health` (§10.3).

### `serverless.toml`

```toml
[serverless]
cloud   = "azure"           # gcp | azure | aws
region  = "eastus"
service = "todo-app"

[serverless.image]
repository = "REGISTRY.azurecr.io/todo-app"
tag        = "latest"

[serverless.runtime]
port     = 3000
port_env = "PORT"           # la plataforma inyecta el puerto aquí
health   = "/health"

[serverless.env]
RUST_LOG = "info"

[serverless.secrets]
names = ["DATABASE_URL"]    # solo nombres; los valores vienen del gestor de la nube

[serverless.migrate]
command = "rdd migrate"     # paso previo obligatorio (RF-188)
```

Reglas que cumple el manifiesto (RF-294):

- **Nunca lleva secretos**: `[serverless.secrets]` solo **nombra** variables
  (`DATABASE_URL`); sus valores viven en el gestor de secretos de cada nube
  (RF-063).
- Las partes de la imagen en **MAYÚSCULAS** —proyecto, registro o cuenta— las
  aporta el operador y el CI/CD las resuelve por variables de entorno antes de
  construir.
- `[serverless.migrate]` recuerda que `rdd migrate` debe ejecutarse **antes** de
  publicar el servicio (RF-188).

## CI/CD por entorno

Los workflows de ejemplo de abajo despliegan a **staging** y **prod** con una
matriz de entornos sobre un mismo `serverless.toml`. El patrón común es:

1. Autenticarse en la nube (se recomienda OIDC/Workload Identity, sin claves
   estáticas).
2. Resolver las partes en MAYÚSCULAS de `serverless.image.repository` con las
   variables del entorno (proyecto/registro/cuenta).
3. Construir y publicar la imagen, etiquetada con `${{ github.sha }}`.
4. **Ejecutar `rdd migrate`** con el `DATABASE_URL` del entorno (paso obligatorio,
   RF-188).
5. Desplegar el servicio y esperar el sondeo de `/health`.

Los valores por entorno (`DATABASE_URL`, proyecto/registro/cuenta) se guardan como
**secrets/variables del environment de GitHub**, nunca en el repositorio (RF-063,
RF-294). Al declarar `environment: ${{ matrix.environment }}`, GitHub resuelve el
valor correcto para cada entorno sin cambiar el YAML.

### Google Cloud Run (`gcp`)

```yaml
name: deploy-gcp
on:
  push:
    branches: [main]
  workflow_dispatch:

jobs:
  deploy:
    runs-on: ubuntu-latest
    strategy:
      matrix:
        environment: [staging, prod]
    environment: ${{ matrix.environment }}
    permissions:
      contents: read
      id-token: write # Workload Identity Federation
    steps:
      - uses: actions/checkout@v4

      - uses: google-github-actions/auth@v2
        with:
          workload_identity_provider: ${{ secrets.GCP_WORKLOAD_IDENTITY_PROVIDER }}
          service_account: ${{ secrets.GCP_SERVICE_ACCOUNT }}

      - uses: google-github-actions/setup-gcloud@v2

      - name: Publicar la imagen
        run: |
          image="gcr.io/${{ secrets.GCP_PROJECT_ID }}/${{ github.event.repository.name }}:${{ github.sha }}"
          gcloud builds submit --tag "$image" .
          echo "IMAGE=$image" >> "$GITHUB_ENV"

      - name: Migrar (paso obligatorio, RF-188)
        run: rdd migrate --database-url "${{ secrets.DATABASE_URL }}"

      - name: Desplegar en Cloud Run
        run: |
          gcloud run deploy "${{ matrix.environment }}-${{ github.event.repository.name }}" \
            --image "$IMAGE" \
            --region "$(grep -m1 '^region' serverless.toml | cut -d'"' -f2)" \
            --set-secrets "DATABASE_URL=DATABASE_URL:latest" \
            --set-env-vars "RUST_LOG=info" \
            --allow-unauthenticated
```

### Azure Container Apps (`azure`)

```yaml
name: deploy-azure
on:
  push:
    branches: [main]
  workflow_dispatch:

jobs:
  deploy:
    runs-on: ubuntu-latest
    strategy:
      matrix:
        environment: [staging, prod]
    environment: ${{ matrix.environment }}
    permissions:
      contents: read
      id-token: write # OIDC federado con Entra ID
    steps:
      - uses: actions/checkout@v4

      - uses: azure/login@v2
        with:
          client-id: ${{ secrets.AZURE_CLIENT_ID }}
          tenant-id: ${{ secrets.AZURE_TENANT_ID }}
          subscription-id: ${{ secrets.AZURE_SUBSCRIPTION_ID }}

      - name: Publicar la imagen
        run: |
          registry="${{ secrets.AZURE_REGISTRY }}"
          image="$registry.azurecr.io/${{ github.event.repository.name }}:${{ github.sha }}"
          az acr build --registry "$registry" --image "${image#*/}" .
          echo "IMAGE=$image" >> "$GITHUB_ENV"

      - name: Migrar (paso obligatorio, RF-188)
        run: rdd migrate --database-url "${{ secrets.DATABASE_URL }}"

      - name: Desplegar en Container Apps
        run: |
          az containerapp up \
            --name "${{ matrix.environment }}-${{ github.event.repository.name }}" \
            --resource-group "${{ secrets.AZURE_RESOURCE_GROUP }}" \
            --image "$IMAGE" \
            --target-port 3000 \
            --env-vars "RUST_LOG=info" \
            --secrets "database-url=${{ secrets.DATABASE_URL }}"
```

### AWS Lambda (imagen de contenedor) / App Runner (`aws`)

```yaml
name: deploy-aws
on:
  push:
    branches: [main]
  workflow_dispatch:

jobs:
  deploy:
    runs-on: ubuntu-latest
    strategy:
      matrix:
        environment: [staging, prod]
    environment: ${{ matrix.environment }}
    permissions:
      contents: read
      id-token: write # OIDC hacia un rol de IAM
    steps:
      - uses: actions/checkout@v4

      - uses: aws-actions/configure-aws-credentials@v4
        with:
          role-to-assume: ${{ secrets.AWS_ROLE_ARN }}
          aws-region: ${{ secrets.AWS_REGION }}

      - name: Publicar la imagen
        run: |
          account="$(aws sts get-caller-identity --query Account --output text)"
          image="$account.dkr.ecr.${AWS_REGION}.amazonaws.com/${{ github.event.repository.name }}:${{ github.sha }}"
          aws ecr get-login-password | docker login --username AWS --password-stdin "${image%/*}"
          docker build -t "$image" .
          docker push "$image"
          echo "IMAGE=$image" >> "$GITHUB_ENV"
        env:
          AWS_REGION: ${{ secrets.AWS_REGION }}

      - name: Migrar (paso obligatorio, RF-188)
        run: rdd migrate --database-url "${{ secrets.DATABASE_URL }}"

      - name: Actualizar la función Lambda
        run: |
          aws lambda update-function-code \
            --function-name "${{ matrix.environment }}-${{ github.event.repository.name }}" \
            --image-uri "$IMAGE"
```

## Documentación

- [Guía rápida](https://jhonwick20262027-boop.github.io/rukito/guide/inicio-rapido.html)
- [Referencia de la CLI](https://jhonwick20262027-boop.github.io/rukito/guide/cli.html)
- [Arquitectura](https://jhonwick20262027-boop.github.io/rukito/guide/arquitectura.html)
- [Especificación completa](https://jhonwick20262027-boop.github.io/rukito/especificacion.html)

## Licencia

MIT. Ver [LICENSE](./LICENSE).
