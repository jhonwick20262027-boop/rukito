//! Casos de M1: formato RDoc (§3.2, §3.3, §3.4).

use proptest::prelude::*;
use rdd_db_core::doc::{Doc, MAX_DOC_BYTES, RDocView};
use rdd_db_core::error::RDocError;
use rdd_db_core::types::{FieldDictionary, Value};

fn finite_f64() -> impl Strategy<Value = f64> {
    prop_oneof![
        prop::num::f64::NORMAL,
        prop::num::f64::SUBNORMAL,
        Just(0.0f64),
    ]
}

proptest! {
    /// Escenarios de ida y vuelta para los tipos escalares.
    #[test]
    fn scalars_round_trip(
        i in any::<i64>(),
        u in any::<u64>(),
        f in finite_f64(),
        b in any::<bool>(),
        text in ".{0,64}",
        bytes in prop::collection::vec(any::<u8>(), 0..64),
        uuid in any::<[u8; 16]>(),
    ) {
        let mut doc = Doc::new(3);
        doc.set(1, Value::I64(i));
        doc.set(2, Value::U64(u));
        doc.set(3, Value::F64(f));
        doc.set(4, Value::Bool(b));
        doc.set(5, Value::String(text.clone()));
        doc.set(6, Value::Bytes(bytes.clone()));
        doc.set(7, Value::Uuid(uuid));
        doc.set(8, Value::Null);

        let encoded = doc.encode().unwrap();
        let decoded = Doc::decode(&encoded).unwrap();

        prop_assert_eq!(decoded.schema_version(), 3);
        prop_assert_eq!(decoded.get(1), Some(&Value::I64(i)));
        prop_assert_eq!(decoded.get(2), Some(&Value::U64(u)));
        prop_assert_eq!(decoded.get(3), Some(&Value::F64(f)));
        prop_assert_eq!(decoded.get(4), Some(&Value::Bool(b)));
        prop_assert_eq!(decoded.get(5), Some(&Value::String(text)));
        prop_assert_eq!(decoded.get(6), Some(&Value::Bytes(bytes)));
        prop_assert_eq!(decoded.get(7), Some(&Value::Uuid(uuid)));
        prop_assert_eq!(decoded.get(8), Some(&Value::Null));
    }
}

#[test]
fn nested_values_round_trip() {
    let inner = Doc::new(1).with(1, Value::String("norte".into()));
    let doc = Doc::new(2)
        .with(1, Value::Decimal128([9; 16]))
        .with(
            2,
            Value::Array(vec![
                Value::I64(1),
                Value::Bool(true),
                Value::String("a".into()),
                Value::Document(inner.clone()),
            ]),
        )
        .with(3, Value::Document(inner))
        .with(4, Value::Ref { collection: 9, id: [7; 16] })
        .with(5, Value::Timestamp(1_700_000_000_000_000));

    let decoded = Doc::decode(&doc.encode().unwrap()).unwrap();
    assert_eq!(decoded, doc);
}

#[test]
fn reads_one_field_without_decoding_the_rest() {
    let mut doc = Doc::new(1);
    doc.set(1, Value::String("x".repeat(1024)));
    doc.set(2, Value::I64(42));
    doc.set(3, Value::Bytes(vec![7; 2048]));

    let bytes = doc.encode().unwrap();
    let view = RDocView::new(&bytes).unwrap();

    assert_eq!(view.field(2).unwrap(), Some(Value::I64(42)));
    assert_eq!(view.field(1).unwrap(), Some(Value::String("x".repeat(1024))));
    assert_eq!(view.field(99).unwrap(), None);
}

#[test]
fn preserves_schema_version() {
    let doc = Doc::new(7).with(1, Value::Bool(true));
    let decoded = Doc::decode(&doc.encode().unwrap()).unwrap();
    assert_eq!(decoded.schema_version(), 7);
}

#[test]
fn rejects_documents_over_16_mib() {
    let mut doc = Doc::new(1);
    doc.set(1, Value::Bytes(vec![0u8; MAX_DOC_BYTES]));
    let error = doc.encode().unwrap_err();
    assert!(matches!(error, RDocError::TooLarge(_)), "{error}");
}

#[test]
fn rejects_out_of_range_offset() {
    let doc = Doc::new(1).with(1, Value::I64(1));
    let mut bytes = doc.encode().unwrap();
    // La primera entrada empieza en HEADER_LEN (12); su offset está en 17..21.
    bytes[17..21].copy_from_slice(&u32::MAX.to_le_bytes());
    let error = RDocView::new(&bytes).unwrap_err();
    assert!(matches!(error, RDocError::BadOffset(_)), "{error}");
}

#[test]
fn rejects_bad_magic_and_truncation() {
    let bytes = Doc::new(1).with(1, Value::I64(1)).encode().unwrap();

    let mut bad_magic = bytes.clone();
    bad_magic[0] = 0x00;
    assert!(matches!(
        RDocView::new(&bad_magic).unwrap_err(),
        RDocError::BadMagic(0)
    ));

    let truncated = &bytes[..bytes.len() - 1];
    assert!(matches!(
        RDocView::new(truncated).unwrap_err(),
        RDocError::Truncated { .. }
    ));
}

#[test]
fn values_are_packed_without_per_value_padding() {
    let doc = Doc::new(1)
        .with(1, Value::String("ab".into()))
        .with(2, Value::String("cd".into()));

    let bytes = doc.encode().unwrap();

    // Cabecera 12 + 2 entradas de 9 = 30, alineado a 32.
    let values_start = 32;
    // Cada valor ocupa u32 de longitud + 2 bytes: 6, sin relleno intermedio.
    assert_eq!(
        bytes.len(),
        values_start + 6 + 6,
        "los valores no deben rellenarse individualmente hasta 8 bytes"
    );
}

#[test]
fn empty_document_round_trips() {
    let doc = Doc::new(0);
    let encoded = doc.encode().unwrap();
    let decoded = Doc::decode(&encoded).unwrap();
    assert!(decoded.is_empty());
    assert_eq!(decoded, doc);
}

#[test]
fn field_table_is_sorted_regardless_of_insertion_order() {
    let doc = Doc::new(1)
        .with(30, Value::String("c".into()))
        .with(10, Value::String("a".into()))
        .with(20, Value::String("b".into()));

    let bytes = doc.encode().unwrap();
    let view = RDocView::new(&bytes).unwrap();
    let ids: Vec<_> = view.ids().collect();
    assert_eq!(ids, vec![10, 20, 30]);
    assert_eq!(view.field(20).unwrap(), Some(Value::String("b".into())));
}

#[test]
fn empty_array_and_document_round_trip() {
    let doc = Doc::new(1)
        .with(1, Value::Array(vec![]))
        .with(2, Value::Document(Doc::new(0)));
    let decoded = Doc::decode(&doc.encode().unwrap()).unwrap();
    assert_eq!(decoded, doc);
}

#[test]
fn interns_field_names() {
    let mut dictionary = FieldDictionary::new();
    let title = dictionary.intern("titulo");
    let again = dictionary.intern("titulo");
    let status = dictionary.intern("estado");

    assert_eq!(title, again);
    assert_ne!(title, status);
    assert_eq!(dictionary.name(title), Some("titulo"));
    assert_eq!(dictionary.name(status), Some("estado"));
    assert_eq!(dictionary.id("titulo"), Some(title));
    assert_eq!(dictionary.len(), 2);
}
