//! Índices M4 (§13.4): tipos e encoding de claves para SQL eficiente.
//!
//! Task 4.1: Tipos de índice y encoding de claves.
//!
//! Prototipo sin dependencias externas: definimos Value local.

/// Tipo de valor para encoding de índices.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Null,
    Bool(bool),
    I64(i64),
    U64(u64),
    F64(f64),
    Text(String),
    Bytes(Vec<u8>),
    Uuid([u8; 16]),
    Timestamp(i64),
}

impl Value {
    /// Etiqueta de tipo.
    fn tag(&self) -> u8 {
        match self {
            Self::Null => 0,
            Self::Bool(_) => 1,
            Self::I64(_) => 2,
            Self::U64(_) => 3,
            Self::F64(_) => 4,
            Self::Text(_) => 5,
            Self::Bytes(_) => 6,
            Self::Uuid(_) => 7,
            Self::Timestamp(_) => 8,
        }
    }
}

/// Tipo de índice.
#[derive(Clone, Debug, PartialEq)]
pub enum IndexType {
    BTree,
    Hash,
    Partial,
    Composite,
}

/// Predicado para índices parciales.
#[derive(Clone, Debug, PartialEq)]
pub enum Predicate {
    Eq(String, Value),
    IsTrue(String),
}

/// Columnas que conforman un índice.
#[derive(Clone, Debug, PartialEq)]
pub struct IndexKey {
    pub columns: Vec<String>,
    pub index_type: IndexType,
    pub predicate: Option<Predicate>,
}

/// Encodifica un índice clave: secuencia de columnas en orden.
pub fn encode_index_key(values: &[Value]) -> Vec<u8> {
    let mut out = Vec::with_capacity(values.len() * 12);
    for v in values {
        out.push(v.tag());
        encode_val(v, &mut out);
        while out.len() % 8 != 0 {
            out.push(0);
        }
    }
    out
}

fn encode_val(v: &Value, out: &mut Vec<u8>) {
    match v {
        Value::Null => {}
        Value::Bool(b) => out.push(u8::from(*b)),
        Value::I64(i) => out.extend_from_slice(&i.to_le_bytes()),
        Value::U64(u) => out.extend_from_slice(&u.to_le_bytes()),
        Value::F64(f) => out.extend_from_slice(&f.to_le_bytes()),
        Value::Text(s) => {
            out.extend_from_slice(&(s.len() as u32).to_le_bytes());
            out.extend_from_slice(s.as_bytes());
        }
        Value::Bytes(b) => {
            out.extend_from_slice(&(b.len() as u32).to_le_bytes());
            out.extend_from_slice(b);
        }
        Value::Uuid(u) => out.extend_from_slice(u),
        Value::Timestamp(t) => out.extend_from_slice(&t.to_le_bytes()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encode_simple_key() {
        let key = encode_index_key(&[Value::I64(42)]);
        assert!(!key.is_empty());
    }

    #[test]
    fn encode_composite_key() {
        let key = encode_index_key(&[Value::Text("a".into()), Value::I64(1)]);
        assert!(key.len() > 9);
    }

    #[test]
    fn index_types_are_distinct() {
        assert_ne!(IndexType::BTree, IndexType::Hash);
    }
}