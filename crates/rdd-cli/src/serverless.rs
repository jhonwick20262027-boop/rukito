//! `rdd new --serverless --cloud <nube>` (§14.4, RF-293).
//!
//! Genera `serverless.toml`, el manifiesto transversal que describe el despliegue
//! por contenedor en las nubes soportadas. Es el único artefacto del scaffold
//! serverless: el CI/CD y los comandos de despliegue leen ese archivo, así que el
//! mecanismo es el mismo para `gcp`, `azure` y `aws` (RF-294).

use crate::files::GeneratedFile;
use crate::templates::render;

/// Nube destino del despliegue serverless (§14.4, RF-293).
///
/// Todas despliegan la misma imagen contenedora del proyecto, por eso comparten
/// el manifiesto y solo cambian los valores por defecto.
#[derive(Clone, Copy, Debug, PartialEq, Eq, clap::ValueEnum)]
pub enum Cloud {
    /// Google Cloud Run.
    Gcp,
    /// Azure Container Apps.
    Azure,
    /// AWS Lambda (imagen de contenedor) o App Runner.
    Aws,
}

impl Cloud {
    /// Valor de `--cloud` y de `[serverless].cloud`.
    pub fn id(self) -> &'static str {
        match self {
            Self::Gcp => "gcp",
            Self::Azure => "azure",
            Self::Aws => "aws",
        }
    }

    /// Región por defecto; el operador la ajusta en el manifiesto.
    pub fn region(self) -> &'static str {
        match self {
            Self::Gcp => "us-central1",
            Self::Azure => "eastus",
            Self::Aws => "us-east-1",
        }
    }

    /// Repositorio de imagen por defecto. Las partes en MAYÚSCULAS las aporta el
    /// operador (proyecto, registro o cuenta) y el CI/CD las resuelve por
    /// variables de entorno antes de construir.
    pub fn image_repository(self, package: &str) -> String {
        match self {
            Self::Gcp => format!("gcr.io/PROJECT_ID/{package}"),
            Self::Azure => format!("REGISTRY.azurecr.io/{package}"),
            Self::Aws => format!("ACCOUNT.dkr.ecr.REGION.amazonaws.com/{package}"),
        }
    }

    /// Comando de despliegue que sugiere `rdd new` para esta nube.
    pub fn deploy_command(self) -> &'static str {
        match self {
            Self::Gcp => "gcloud run deploy",
            Self::Azure => "az containerapp up",
            Self::Aws => "aws lambda update-function-code",
        }
    }
}

/// El manifiesto `serverless.toml` de la nube elegida (RF-293, RF-294).
pub fn manifest(package: &str, cloud: Cloud) -> GeneratedFile {
    let repository = cloud.image_repository(package);
    let contents = render(
        SERVERLESS_TOML,
        &[
            ("package", package),
            ("cloud", cloud.id()),
            ("region", cloud.region()),
            ("image_repository", repository.as_str()),
        ],
    );
    GeneratedFile::new("serverless.toml", contents)
}

/// Manifiesto transversal. Es TOML válido y NUNCA lleva secretos: en
/// `[serverless.secrets]` solo van NOMBRES de variables (RF-063, RF-294).
const SERVERLESS_TOML: &str = r#"# Manifiesto de despliegue serverless (§14.4, RF-293).
#
# Un solo archivo cloud-agnóstico: lo leen el CI/CD y los comandos de despliegue
# para construir la imagen, migrar y publicar el servicio. La nube la fija
# `rdd new --serverless --cloud <nube>` (RF-293) y el archivo NUNCA lleva
# secretos: solo NOMBRES de variables (RF-063, RF-294).

[serverless]
# gcp | azure | aws
cloud   = "@cloud@"
region  = "@region@"
service = "@package@"

[serverless.image]
# Las partes en MAYÚSCULAS las aporta el operador (proyecto, registro o cuenta);
# el CI/CD las sustituye por variables de entorno antes de construir y publicar.
repository = "@image_repository@"
tag        = "latest"

[serverless.runtime]
# La plataforma serverless inyecta el puerto en `port_env`; la app lo lee del
# entorno (§15.1). `health` es el sondeo de arranque (§10.3).
port     = 3000
port_env = "PORT"
health   = "/health"

[serverless.env]
# Variables no secretas que recibe el servicio. Los secretos NO van aquí (RF-063).
RUST_LOG = "info"

[serverless.secrets]
# Solo NOMBRES; los valores viven en el gestor de secretos de la nube (RF-294).
names = ["DATABASE_URL"]

[serverless.migrate]
# Paso previo obligatorio: el servidor no migra al arrancar (RF-188).
command = "rdd migrate"
"#;

#[cfg(test)]
mod tests {
    use super::*;

    const CLOUDS: [Cloud; 3] = [Cloud::Gcp, Cloud::Azure, Cloud::Aws];

    fn text(cloud: Cloud) -> String {
        manifest("todo-app", cloud).contents
    }

    #[test]
    fn writes_the_manifest_at_the_project_root() {
        let file = manifest("todo-app", Cloud::Gcp);
        assert_eq!(
            file.path.to_string_lossy().replace('\\', "/"),
            "serverless.toml"
        );
    }

    #[test]
    fn the_manifest_is_valid_toml() {
        for cloud in CLOUDS {
            let text = text(cloud);
            toml::from_str::<toml::Value>(&text)
                .unwrap_or_else(|err| panic!("{cloud:?} genera TOML inválido: {err}"));
        }
    }

    #[test]
    fn the_manifest_names_the_chosen_cloud_and_service() {
        for cloud in CLOUDS {
            let value: toml::Value = toml::from_str(&text(cloud)).unwrap();
            let section = &value["serverless"];
            assert_eq!(section["cloud"].as_str(), Some(cloud.id()));
            assert_eq!(section["region"].as_str(), Some(cloud.region()));
            assert_eq!(section["service"].as_str(), Some("todo-app"));
            assert_eq!(
                section["image"]["repository"].as_str(),
                Some(cloud.image_repository("todo-app").as_str())
            );
        }
    }

    #[test]
    fn the_manifest_carries_no_secret_values() {
        for cloud in CLOUDS {
            let value: toml::Value = toml::from_str(&text(cloud)).unwrap();
            let secrets = &value["serverless"]["secrets"];
            assert_eq!(
                secrets["names"].as_array().map(Vec::len),
                Some(1),
                "{cloud:?}: se espera solo el nombre DATABASE_URL"
            );
            // Ninguna clave de valor: un secreto solo se nombra, nunca se escribe.
            assert!(secrets.get("values").is_none(), "{cloud:?}");
            assert!(secrets.get("url").is_none(), "{cloud:?}");
        }
    }

    #[test]
    fn leaves_no_manifest_token_unreplaced() {
        for cloud in CLOUDS {
            let text = text(cloud);
            let mut rest = text.as_str();
            while let Some(start) = rest.find('@') {
                let after = &rest[start + 1..];
                if let Some(end) = after.find('@') {
                    let name = &after[..end];
                    assert!(
                        name.is_empty()
                            || !name.bytes().all(|b| b.is_ascii_lowercase() || b == b'_'),
                        "{cloud:?}: quedó el token @{name}@ sin sustituir"
                    );
                }
                rest = after;
            }
        }
    }

    #[test]
    fn the_defaults_are_distinct_per_cloud() {
        let ids: Vec<&str> = CLOUDS.iter().map(|cloud| cloud.id()).collect();
        assert_eq!(ids, ["gcp", "azure", "aws"]);
        let regions: Vec<&str> = CLOUDS.iter().map(|cloud| cloud.region()).collect();
        assert_eq!(regions, ["us-central1", "eastus", "us-east-1"]);
    }
}
