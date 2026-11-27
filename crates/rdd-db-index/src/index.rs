//! Índices M4 (§13.4): tipos e encoding de claves para SQL eficiente.
//!
//! Task 4.1: tipos de índice y encoding de claves.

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

/// Tipo de índice.
#[derive(Clone, Debug, PartialEq)]
pub enum IndexType {
    /// B-Tree estándar: busca rango, orden y dedup por clave.
    BTree,
    /// Hash índice: busca exacta rápida.
    Hash,
    /// Índice único: restricción UNIQUE, falla si hay duplicados.
    Unique,
    /// Índice parcial: solo documentos que cumplen un predicado.
    Partial,
    /// Índice compuesto: múltiples columnas como clave.
    Composite,
}

/// Columnas que conforman un índice.
#[derive(Clone, Debug, PartialEq)]
pub struct IndexKey {
    /// Nombres de columnas.
    pub columns: Vec<String>,
    /// Tipo de índice.
    pub index_type: IndexType,
    /// Predicado para índices parciales (opcional).
    pub predicate: Option<Predicate>,
}

/// Predicado para filtrar en índices parciales.
#[derive(Clone, Debug, PartialEq)]
pub enum Predicate {
    /// Columna NOT NULL y valor específico.
    Eq(String, Value),
    /// Columna NOT NULL y campo True.
    IsTrue(String),
    /// Custom rule by field name (opcional, para extensiones futuras).
    Custom(String),
}

/// Encodifica un índice clave: secuencia de columnas en orden.
pub fn encode_index_key(values: &[Value]) -> Vec<u8> {
    let mut out = Vec::with_capacity(values.len() * 12);
    for v in values {
        // Tag byte + value bytes (aligned)
        out.push(match v {
            Value::Null => 0,
            Value::Bool(_) => 1,
            Value::I64(_) => 2,
            Value::U64(_) => 3,
            Value::F64(_) => 4,
            Value::Text(_) => 5,
            Value::Bytes(_) => 6,
            Value::Uuid(_) => 7,
            Value::Timestamp(_) => 8,
        });
        let mut val_bytes = Vec::new();
        encode_val(v, &mut val_bytes);
        out.extend_from_slice(&val_bytes);
        // Ensure 8-byte alignment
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
        Value::Uuid(u) => out.extend_from_slice(&u[..]),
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
        assert_ne!(IndexType::BTree, IndexType::Unique);
        assert_ne!(IndexType::Hash, IndexType::Unique);
        assert_ne!(IndexType::Partial, IndexType::Composite);
    }

    #[test]
    fn index_type_unique_exists() {
        assert!(matches!(IndexType::Unique, IndexType::Unique));
    }

    #[test]
    fn index_type_partial_exists() {
        assert!(matches!(IndexType::Partial, IndexType::Partial));
    }
}