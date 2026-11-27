//! Formato RDoc (§3.2): cabecera, tabla de campos y área de valores.
//!
//! ```text
//! +---------+---------+-------+-----------+-------------+----------------+
//! | magic   | version | flags | total_len | field_count | schema_version |
//! | u8 0xD0 | u8      | u16   | u32       | u16         | u16            |
//! +---------+---------+-------+-----------+-------------+----------------+
//! | tabla de campos (ordenada por field_id):                            |
//! |   field_id u32 | type u8 | offset u32                              |
//! +---------------------------------------------------------------------+
//! | área de valores (little-endian, alineada a 8 bytes)                 |
//! +---------------------------------------------------------------------+
//! ```

use std::collections::BTreeMap;

use crate::error::{RDocError, Result};
use crate::types::{FieldId, Value, valid_tag};

/// Byte de identificación del formato.
pub const MAGIC: u8 = 0xD0;
/// Versión del formato que entiende este codec.
pub const FORMAT_VERSION: u8 = 1;
/// Longitud de la cabecera.
pub const HEADER_LEN: usize = 12;
/// Longitud de una entrada de la tabla de campos.
pub const FIELD_ENTRY_LEN: usize = 9;
/// Límite de 16 MiB por documento (§3.2).
pub const MAX_DOC_BYTES: usize = 16 * 1024 * 1024;

fn align8(n: usize) -> usize {
    (n + 7) & !7
}

/// Documento RDoc en memoria.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Doc {
    schema_version: u16,
    fields: BTreeMap<FieldId, Value>,
}

impl Doc {
    /// Documento vacío con la versión de esquema indicada.
    pub fn new(schema_version: u16) -> Self {
        Self {
            schema_version,
            fields: BTreeMap::new(),
        }
    }

    /// Versión de esquema del documento (§3.4).
    pub fn schema_version(&self) -> u16 {
        self.schema_version
    }

    /// Inserta un campo y devuelve el documento (encadenable).
    pub fn with(mut self, field: FieldId, value: Value) -> Self {
        self.fields.insert(field, value);
        self
    }

    /// Inserta o reemplaza un campo.
    pub fn set(&mut self, field: FieldId, value: Value) {
        self.fields.insert(field, value);
    }

    /// Valor del campo, si existe.
    pub fn get(&self, field: FieldId) -> Option<&Value> {
        self.fields.get(&field)
    }

    /// Número de campos.
    pub fn len(&self) -> usize {
        self.fields.len()
    }

    /// Cierto si el documento no tiene campos.
    pub fn is_empty(&self) -> bool {
        self.fields.is_empty()
    }

    /// Itera los campos en orden de id.
    pub fn iter(&self) -> impl Iterator<Item = (FieldId, &Value)> {
        self.fields.iter().map(|(id, value)| (*id, value))
    }

    /// Codifica el documento a bytes RDoc.
    pub fn encode(&self) -> Result<Vec<u8>> {
        let count = self.fields.len();
        if count > u16::MAX as usize {
            return Err(RDocError::TooManyFields(count));
        }
        let table_end = HEADER_LEN + FIELD_ENTRY_LEN * count;
        let values_start = align8(table_end);

        let mut values = Vec::new();
        let mut entries: Vec<(FieldId, u8, u32)> = Vec::with_capacity(count);
        for (id, value) in &self.fields {
            let relative = values.len();
            let tag = value.tag();
            encode_value(value, &mut values)?;
            entries.push((*id, tag, (values_start + relative) as u32));
        }

        let total = values_start + values.len();
        if total > MAX_DOC_BYTES {
            return Err(RDocError::TooLarge(total));
        }

        let mut out = Vec::with_capacity(total);
        out.push(MAGIC);
        out.push(FORMAT_VERSION);
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&(total as u32).to_le_bytes());
        out.extend_from_slice(&(count as u16).to_le_bytes());
        out.extend_from_slice(&self.schema_version.to_le_bytes());
        for (id, tag, offset) in &entries {
            out.extend_from_slice(&id.to_le_bytes());
            out.push(*tag);
            out.extend_from_slice(&offset.to_le_bytes());
        }
        while out.len() < values_start {
            out.push(0);
        }
        out.extend_from_slice(&values);
        Ok(out)
    }

    /// Decodifica un documento completo.
    pub fn decode(bytes: &[u8]) -> Result<Self> {
        let view = RDocView::new(bytes)?;
        let mut doc = Doc::new(view.schema_version());
        for id in view.ids() {
            if let Some(value) = view.field(id)? {
                doc.fields.insert(id, value);
            }
        }
        Ok(doc)
    }
}

#[derive(Clone, Copy, Debug)]
struct Entry {
    id: FieldId,
    tag: u8,
    offset: usize,
}

/// Vista de solo lectura sobre bytes RDoc que lee un campo sin decodificar el resto.
#[derive(Debug)]
pub struct RDocView<'a> {
    bytes: &'a [u8],
    schema_version: u16,
    entries: Vec<Entry>,
}

impl<'a> RDocView<'a> {
    /// Valida la cabecera y la tabla de campos sin decodificar los valores.
    pub fn new(bytes: &'a [u8]) -> Result<Self> {
        if bytes.len() > MAX_DOC_BYTES {
            return Err(RDocError::TooLarge(bytes.len()));
        }
        if bytes.len() < HEADER_LEN {
            return Err(RDocError::Truncated {
                expected: HEADER_LEN,
                actual: bytes.len(),
            });
        }
        if bytes[0] != MAGIC {
            return Err(RDocError::BadMagic(bytes[0]));
        }
        if bytes[1] != FORMAT_VERSION {
            return Err(RDocError::UnsupportedVersion(bytes[1]));
        }
        let total_len = u32::from_le_bytes(bytes[4..8].try_into().unwrap()) as usize;
        if total_len != bytes.len() {
            return Err(RDocError::Truncated {
                expected: total_len,
                actual: bytes.len(),
            });
        }
        let field_count = u16::from_le_bytes(bytes[8..10].try_into().unwrap()) as usize;
        let schema_version = u16::from_le_bytes(bytes[10..12].try_into().unwrap());
        let table_end = HEADER_LEN + FIELD_ENTRY_LEN * field_count;
        if table_end > bytes.len() {
            return Err(RDocError::Truncated {
                expected: table_end,
                actual: bytes.len(),
            });
        }
        let values_start = align8(table_end);
        if values_start > bytes.len() {
            return Err(RDocError::Truncated {
                expected: values_start,
                actual: bytes.len(),
            });
        }

        let mut entries = Vec::with_capacity(field_count);
        let mut previous: Option<FieldId> = None;
        for index in 0..field_count {
            let base = HEADER_LEN + index * FIELD_ENTRY_LEN;
            let id = u32::from_le_bytes(bytes[base..base + 4].try_into().unwrap());
            let tag = bytes[base + 4];
            let offset =
                u32::from_le_bytes(bytes[base + 5..base + 9].try_into().unwrap()) as usize;
            if let Some(prev) = previous
                && id <= prev
            {
                return Err(RDocError::BadFieldOrder(id));
            }
            previous = Some(id);
            if !valid_tag(tag) {
                return Err(RDocError::BadType(tag));
            }
            if offset < values_start || offset > bytes.len() {
                return Err(RDocError::BadOffset(offset as u32));
            }
            entries.push(Entry { id, tag, offset });
        }

        Ok(Self {
            bytes,
            schema_version,
            entries,
        })
    }

    /// Versión de esquema declarada en la cabecera.
    pub fn schema_version(&self) -> u16 {
        self.schema_version
    }

    /// Número de campos.
    pub fn field_count(&self) -> usize {
        self.entries.len()
    }

    /// Ids de campo en orden ascendente.
    pub fn ids(&self) -> impl Iterator<Item = FieldId> + '_ {
        self.entries.iter().map(|entry| entry.id)
    }

    /// Lee un campo por id sin decodificar los demás.
    pub fn field(&self, id: FieldId) -> Result<Option<Value>> {
        match self.entries.binary_search_by_key(&id, |entry| entry.id) {
            Ok(index) => {
                let entry = self.entries[index];
                let (value, _) = decode_value(entry.tag, self.bytes, entry.offset)?;
                Ok(Some(value))
            }
            Err(_) => Ok(None),
        }
    }
}

fn encode_value(value: &Value, out: &mut Vec<u8>) -> Result<()> {
    match value {
        Value::Null => {}
        Value::Bool(v) => out.push(u8::from(*v)),
        Value::I64(v) => out.extend_from_slice(&v.to_le_bytes()),
        Value::U64(v) => out.extend_from_slice(&v.to_le_bytes()),
        Value::F64(v) => out.extend_from_slice(&v.to_le_bytes()),
        Value::Decimal128(v) => out.extend_from_slice(v),
        Value::String(v) => {
            let data = v.as_bytes();
            out.extend_from_slice(&(data.len() as u32).to_le_bytes());
            out.extend_from_slice(data);
        }
        Value::Bytes(v) => {
            out.extend_from_slice(&(v.len() as u32).to_le_bytes());
            out.extend_from_slice(v);
        }
        Value::Uuid(v) => out.extend_from_slice(v),
        Value::Timestamp(v) => out.extend_from_slice(&v.to_le_bytes()),
        Value::Array(items) => {
            if items.len() > u32::MAX as usize {
                return Err(RDocError::TooManyFields(items.len()));
            }
            out.extend_from_slice(&(items.len() as u32).to_le_bytes());
            for item in items {
                out.push(item.tag());
                encode_value(item, out)?;
            }
        }
        Value::Document(doc) => {
            let nested = doc.encode()?;
            out.extend_from_slice(&(nested.len() as u32).to_le_bytes());
            out.extend_from_slice(&nested);
        }
        Value::Ref { collection, id } => {
            out.extend_from_slice(&collection.to_le_bytes());
            out.extend_from_slice(id);
        }
    }
    Ok(())
}

fn decode_value(tag: u8, bytes: &[u8], offset: usize) -> Result<(Value, usize)> {
    match tag {
        crate::types::TAG_NULL => Ok((Value::Null, 0)),
        crate::types::TAG_BOOL => {
            let data = read(bytes, offset, 1)?;
            Ok((Value::Bool(data[0] != 0), 1))
        }
        crate::types::TAG_I64 => {
            let data = read(bytes, offset, 8)?;
            Ok((Value::I64(i64::from_le_bytes(data.try_into().unwrap())), 8))
        }
        crate::types::TAG_U64 => {
            let data = read(bytes, offset, 8)?;
            Ok((Value::U64(u64::from_le_bytes(data.try_into().unwrap())), 8))
        }
        crate::types::TAG_F64 => {
            let data = read(bytes, offset, 8)?;
            Ok((Value::F64(f64::from_le_bytes(data.try_into().unwrap())), 8))
        }
        crate::types::TAG_DECIMAL128 => {
            let data = read(bytes, offset, 16)?;
            let mut value = [0u8; 16];
            value.copy_from_slice(data);
            Ok((Value::Decimal128(value), 16))
        }
        crate::types::TAG_STRING => {
            let len = read_u32(bytes, offset)? as usize;
            let data = read(bytes, offset + 4, len)?;
            let text = std::str::from_utf8(data)?.to_owned();
            Ok((Value::String(text), 4 + len))
        }
        crate::types::TAG_BYTES => {
            let len = read_u32(bytes, offset)? as usize;
            let data = read(bytes, offset + 4, len)?;
            Ok((Value::Bytes(data.to_vec()), 4 + len))
        }
        crate::types::TAG_UUID => {
            let data = read(bytes, offset, 16)?;
            let mut value = [0u8; 16];
            value.copy_from_slice(data);
            Ok((Value::Uuid(value), 16))
        }
        crate::types::TAG_TIMESTAMP => {
            let data = read(bytes, offset, 8)?;
            Ok((Value::Timestamp(i64::from_le_bytes(data.try_into().unwrap())), 8))
        }
        crate::types::TAG_ARRAY => {
            let count = read_u32(bytes, offset)? as usize;
            let mut position = offset + 4;
            let mut items = Vec::with_capacity(count.min(1024));
            for _ in 0..count {
                let item_tag = read(bytes, position, 1)?[0];
                position += 1;
                let (item, used) = decode_value(item_tag, bytes, position)?;
                position += used;
                items.push(item);
            }
            Ok((Value::Array(items), position - offset))
        }
        crate::types::TAG_DOCUMENT => {
            let len = read_u32(bytes, offset)? as usize;
            let data = read(bytes, offset + 4, len)?;
            Ok((Value::Document(Doc::decode(data)?), 4 + len))
        }
        crate::types::TAG_REF => {
            let data = read(bytes, offset, 20)?;
            let collection = u32::from_le_bytes(data[0..4].try_into().unwrap());
            let mut id = [0u8; 16];
            id.copy_from_slice(&data[4..20]);
            Ok((Value::Ref { collection, id }, 20))
        }
        other => Err(RDocError::BadType(other)),
    }
}

fn read_u32(bytes: &[u8], offset: usize) -> Result<u32> {
    let data = read(bytes, offset, 4)?;
    Ok(u32::from_le_bytes(data.try_into().unwrap()))
}

fn read(bytes: &[u8], offset: usize, len: usize) -> Result<&[u8]> {
    let end = offset
        .checked_add(len)
        .ok_or(RDocError::BadOffset(offset as u32))?;
    bytes.get(offset..end).ok_or(RDocError::Truncated {
        expected: end,
        actual: bytes.len(),
    })
}
