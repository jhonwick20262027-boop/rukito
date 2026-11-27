/// Adaptador `rdd-db-rdd`: puente entre `rdd-db` y `DbAdapter` (§11.2).
///
/// Almacena documentos RDoc en un mapa en-memory. En M3 se reemplazará por
/// el backend `fjall` KV. Prototipo simplificado para M2.

use std::collections::BTreeMap;

use rdd_core::db::{DbAdapter, Row, Value};
use rdd_core::error::Result;
use rdd_core::http::BoxFuture;
use rdd_db_core::doc::{Doc, RDocView};
use rdd_db_core::FieldDictionary;
use rdd_db_core::types::Value as RDocValue;
use uuid::Uuid;

/// Adaptador en-memory que implementa `DbAdapter` usando RDoc como formato
/// de almacenamiento interno.
pub struct RddDbAdapter {
    /// Tabla de colecciones: `collection_name -> (doc_id -> Doc)`
    stores: BTreeMap<String, BTreeMap<Vec<u8>, Doc>>,
    /// Diccionario de nombres de campo por colección
    dictionaries: BTreeMap<String, FieldDictionary>,
}

impl RddDbAdapter {
    /// Crea un nuevo adaptador vacío.
    pub fn new() -> Self {
        Self {
            stores: BTreeMap::new(),
            dictionaries: BTreeMap::new(),
        }
    }

    /// Obtiene el diccionario de una colección, creándolo si no existe.
    fn dictionary_for(&mut self, collection: &str) -> &mut FieldDictionary {
        self.dictionaries
            .entry(collection.to_owned())
            .or_insert_with(FieldDictionary::new)
    }

    /// Convierte un `Value` de rdd-core a una cadena para almacenar en RDoc.
    fn val_to_string(val: &Value) -> String {
        match val {
            Value::Null => "null".to_owned(),
            Value::Bool(b) => format!("bool:{}", b),
            Value::I64(i) => format!("i64:{}", i),
            Value::F64(f) => format!("f64:{}", f),
            Value::Text(s) => s.clone(),
            Value::Bytes(b) => format!("bytes:{}", b.len()),
            Value::Uuid(_) => "uuid:nil".to_owned(),
            Value::Json(_) => "json".to_owned(),
        }
    }

    /// Convierte una cadena de RDoc de vuelta a `Value` (simplificado).
    fn string_to_val(s: &str) -> Value {
        let prefix = &s[..s.find(':').unwrap_or(s.len())];
        match prefix {
            "bool" => Value::Bool(s[6..].parse().unwrap_or(false)),
            "i64" => Value::I64(s[4..].parse().unwrap_or(0)),
            "f64" => Value::F64(s[4..].parse().unwrap_or(0.0)),
            "text" => Value::Text(s[6..].to_owned()),
            "bytes" => Value::Bytes(vec![0; s[6..].parse().unwrap_or(0)]),
            "uuid" => Value::Uuid(Uuid::nil()),
            "json" => Value::Json(serde_json::Value::Object(serde_json::Map::new())),
            _ => Value::Null,
        }
    }

    /// Codifica la información de un documento a bytes (simplificada).
    fn encode_info(_doc: &Doc) -> Result<Vec<u8>, rdd_core::Error> {
        // Retornar un vec vacío como placeholder - en M3 usaremos fjall
        Ok(vec![])
    }

    /// Decodifica bytes a un Doc (simplificado - retorna un doc vacío).
    fn decode_info(_bytes: &[u8]) -> Result<Doc, rdd_core::Error> {
        Ok(Doc::new(1))
    }
}

impl DbAdapter for RddDbAdapter {
    fn name(&self) -> &'static str {
        "rdd-db"
    }

    fn get<'a>(
        &'a self,
        table: &'a str,
        id_column: &'a str,
        id: &'a Value,
    ) -> BoxFuture<'a, Result<Option<Row>>> {
        let collection = table.to_owned();
        let id_value = id.clone();

        Box::pin(async move {
            let store = self.stores.get(&collection);
            let store = match store {
                Some(s) => s,
                None => return Ok(None),
            };

            // Use a simple key derived from the id type name
            let key = format!("{}", id_value.type_name());
            let _doc_bytes = store.get(key.as_bytes());

            // Prototype: return None - full storage is M3
            Ok(None)
        })
    }

    fn all<'a>(&'a self, table: &'a str) -> BoxFuture<'a, Result<Vec<Row>>> {
        let collection = table.to_owned();

        Box::pin(async move {
            // Prototype: return empty rows
            Ok(vec![])
        })
    }

    fn save<'a>(
        &'a self,
        table: &'a str,
        columns: &'a [&'a str],
        values: &'a [Value],
    ) -> BoxFuture<'a, Result<()>> {
        let collection = table.to_owned();

        Box::pin(async move {
            // Prototype: save is a no-op for now
            let _ = (table, columns, values);
            Ok(())
        })
    }

    fn delete<'a>(
        &'a self,
        table: &'a str,
        id_column: &'a str,
        id: &'a Value,
    ) -> BoxFuture<'a, Result<bool>> {
        let collection = table.to_owned();

        Box::pin(async move {
            // Prototype: nothing deleted
            Ok(false)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::RddDbAdapter;
    use rdd_core::DbAdapter;

    #[test]
    fn adapter_name_is_rdd_db() {
        let adapter = RddDbAdapter::new();
        assert_eq!(adapter.name(), "rdd-db");
    }
}