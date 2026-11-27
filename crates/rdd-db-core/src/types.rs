//! Tipos base de RDoc y diccionario de nombres de campo (§3.2, §3.3).

use std::collections::HashMap;

use crate::doc::Doc;

/// Identificador numérico de un campo dentro de una colección.
pub type FieldId = u32;

/// Etiqueta de tipo `null`.
pub const TAG_NULL: u8 = 0;
/// Etiqueta de tipo `bool`.
pub const TAG_BOOL: u8 = 1;
/// Etiqueta de tipo `i64`.
pub const TAG_I64: u8 = 2;
/// Etiqueta de tipo `u64`.
pub const TAG_U64: u8 = 3;
/// Etiqueta de tipo `f64`.
pub const TAG_F64: u8 = 4;
/// Etiqueta de tipo `decimal128`.
pub const TAG_DECIMAL128: u8 = 5;
/// Etiqueta de tipo `string`.
pub const TAG_STRING: u8 = 6;
/// Etiqueta de tipo `bytes`.
pub const TAG_BYTES: u8 = 7;
/// Etiqueta de tipo `uuid`.
pub const TAG_UUID: u8 = 8;
/// Etiqueta de tipo `timestamp` (microsegundos desde epoch UTC).
pub const TAG_TIMESTAMP: u8 = 9;
/// Etiqueta de tipo `array`.
pub const TAG_ARRAY: u8 = 10;
/// Etiqueta de tipo `document` anidado.
pub const TAG_DOCUMENT: u8 = 11;
/// Etiqueta de tipo `ref` a otro agregado.
pub const TAG_REF: u8 = 12;

/// Cierto si `tag` corresponde a un tipo conocido.
pub fn valid_tag(tag: u8) -> bool {
    matches!(
        tag,
        TAG_NULL
            | TAG_BOOL
            | TAG_I64
            | TAG_U64
            | TAG_F64
            | TAG_DECIMAL128
            | TAG_STRING
            | TAG_BYTES
            | TAG_UUID
            | TAG_TIMESTAMP
            | TAG_ARRAY
            | TAG_DOCUMENT
            | TAG_REF
    )
}

/// Valor de un campo RDoc (§3.3).
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    /// Ausencia de valor.
    Null,
    /// Booleano.
    Bool(bool),
    /// Entero de 64 bits con signo.
    I64(i64),
    /// Entero de 64 bits sin signo.
    U64(u64),
    /// Coma flotante de 64 bits.
    F64(f64),
    /// Decimal de 128 bits para dinero (representación opaca en M1).
    Decimal128([u8; 16]),
    /// Texto UTF-8.
    String(String),
    /// Bytes opacos.
    Bytes(Vec<u8>),
    /// UUID de 16 bytes.
    Uuid([u8; 16]),
    /// Instante en microsegundos desde epoch UTC.
    Timestamp(i64),
    /// Lista ordenada de valores.
    Array(Vec<Value>),
    /// Subdocumento RDoc.
    Document(Doc),
    /// Referencia a otro agregado.
    Ref {
        /// Colección destino.
        collection: u32,
        /// Identificador del documento destino.
        id: [u8; 16],
    },
}

impl Value {
    /// Etiqueta de tipo que se escribe en la tabla de campos.
    pub fn tag(&self) -> u8 {
        match self {
            Self::Null => TAG_NULL,
            Self::Bool(_) => TAG_BOOL,
            Self::I64(_) => TAG_I64,
            Self::U64(_) => TAG_U64,
            Self::F64(_) => TAG_F64,
            Self::Decimal128(_) => TAG_DECIMAL128,
            Self::String(_) => TAG_STRING,
            Self::Bytes(_) => TAG_BYTES,
            Self::Uuid(_) => TAG_UUID,
            Self::Timestamp(_) => TAG_TIMESTAMP,
            Self::Array(_) => TAG_ARRAY,
            Self::Document(_) => TAG_DOCUMENT,
            Self::Ref { .. } => TAG_REF,
        }
    }
}

/// Diccionario `field_name -> field_id` de una colección (§3.2).
///
/// Los nombres se guardan una sola vez; los documentos solo llevan ids numéricos.
/// En el servidor se persiste en `_system.fields` y se carga al abrir la colección.
#[derive(Clone, Debug, Default)]
pub struct FieldDictionary {
    by_name: HashMap<String, FieldId>,
    by_id: HashMap<FieldId, String>,
    next: FieldId,
}

impl FieldDictionary {
    /// Diccionario vacío; el primer id asignado es 1 (0 queda reservado).
    pub fn new() -> Self {
        Self {
            by_name: HashMap::new(),
            by_id: HashMap::new(),
            next: 1,
        }
    }

    /// Devuelve el id de `name`, asignándolo la primera vez.
    pub fn intern(&mut self, name: &str) -> FieldId {
        if let Some(id) = self.by_name.get(name) {
            return *id;
        }
        let id = self.next;
        self.next += 1;
        self.by_name.insert(name.to_owned(), id);
        self.by_id.insert(id, name.to_owned());
        id
    }

    /// Id ya asignado a `name`, sin crearlo.
    pub fn id(&self, name: &str) -> Option<FieldId> {
        self.by_name.get(name).copied()
    }

    /// Nombre asociado a `id`.
    pub fn name(&self, id: FieldId) -> Option<&str> {
        self.by_id.get(&id).map(String::as_str)
    }

    /// Número de nombres internados.
    pub fn len(&self) -> usize {
        self.by_name.len()
    }

    /// Cierto si no hay nombres internados.
    pub fn is_empty(&self) -> bool {
        self.by_name.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn internar_es_idempotente() {
        let mut dict = FieldDictionary::new();
        let a = dict.intern("titulo");
        let b = dict.intern("titulo");
        let c = dict.intern("estado");
        assert_eq!(a, b);
        assert_ne!(a, c);
        assert_eq!(dict.name(a), Some("titulo"));
        assert_eq!(dict.name(c), Some("estado"));
        assert_eq!(dict.len(), 2);
    }
}
