//! Benchmark de M1: lectura de un campo y tamaño frente a `serde_json` y BSON.
//!
//! Gate de §13.4 (carga D): la lectura de un campo debe ser **al menos 5 veces**
//! más rápida que `serde_json` y **2 veces** más rápida que BSON, y el documento
//! debe ocupar **igual o menos** que BSON.
//!
//! Se ejecuta con `cargo bench -p rdd-db-core`. No usa `criterion` todavía para
//! no añadir una dependencia pesada en la Fase 0; mide con `std::time::Instant`.

use std::time::Instant;

use rdd_db_core::doc::{Doc, RDocView};
use rdd_db_core::types::Value;

const ITERATIONS: u32 = 100_000;
/// Campo que se lee en la comparativa de lectura (el 17 de 32).
const TARGET_FIELD: u32 = 17;
const TARGET_NAME: &str = "valor-17";

fn main() {
    // Mismo contenido lógico en los tres formatos: 32 campos de texto.
    let mut doc = Doc::new(1);
    for id in 1..=32 {
        doc.set(id, Value::String(format!("valor-{id}")));
    }
    let rdoc_bytes = doc.encode().unwrap();
    let view = RDocView::new(&rdoc_bytes).unwrap();

    let json_text = {
        let mut map = serde_json::Map::new();
        for id in 1..=32 {
            map.insert(format!("valor-{id}"), serde_json::Value::from(format!("valor-{id}")));
        }
        serde_json::Value::Object(map).to_string()
    };

    let bson_doc = {
        let mut map = bson::Document::new();
        for id in 1..=32 {
            map.insert(format!("valor-{id}"), bson::Bson::String(format!("valor-{id}")));
        }
        map
    };
    let bson_bytes = bson::to_vec(&bson_doc).unwrap();

    // --- Lectura de un campo ---
    let start = Instant::now();
    for _ in 0..ITERATIONS {
        std::hint::black_box(view.field(TARGET_FIELD).unwrap());
    }
    let rdoc = start.elapsed();

    let start = Instant::now();
    for _ in 0..ITERATIONS {
        let parsed: serde_json::Value = serde_json::from_str(&json_text).unwrap();
        std::hint::black_box(parsed.get(TARGET_NAME));
    }
    let serde = start.elapsed();

    let start = Instant::now();
    for _ in 0..ITERATIONS {
        let parsed: bson::Document = bson::from_slice(&bson_bytes).unwrap();
        std::hint::black_box(parsed.get(TARGET_NAME));
    }
    let bson_read = start.elapsed();

    println!("== Lectura de un campo ({ITERATIONS} iteraciones) ==");
    println!("RDoc:       {:>10?} ({:?}/op)", rdoc, rdoc / ITERATIONS);
    println!("serde_json: {:>10?} ({:?}/op)", serde, serde / ITERATIONS);
    println!("bson:       {:>10?} ({:?}/op)", bson_read, bson_read / ITERATIONS);

    let vs_json = serde.as_secs_f64() / rdoc.as_secs_f64();
    let vs_bson = bson_read.as_secs_f64() / rdoc.as_secs_f64();
    println!("\n== Gate M1 (§13.4) ==");
    println!(
        "  lectura vs serde_json: {vs_json:.2}x  (exige >= 5x)  {}",
        pass(vs_json >= 5.0)
    );
    println!(
        "  lectura vs bson:       {vs_bson:.2}x  (exige >= 2x)  {}",
        pass(vs_bson >= 2.0)
    );

    // --- Tamaño del documento ---
    let rdoc_len = rdoc_bytes.len();
    let json_len = json_text.len();
    let bson_len = bson_bytes.len();
    println!("\n== Tamaño del documento ==");
    println!("RDoc:       {rdoc_len:>6} bytes");
    println!("serde_json: {json_len:>6} bytes");
    println!("bson:       {bson_len:>6} bytes");
    println!(
        "  tamaño vs bson: {:+.1}%  (exige <= 0%)  {}",
        (rdoc_len as f64 / bson_len as f64 - 1.0) * 100.0,
        pass(rdoc_len <= bson_len)
    );
}

fn pass(ok: bool) -> &'static str {
    if ok { "PASA" } else { "FALLA" }
}
