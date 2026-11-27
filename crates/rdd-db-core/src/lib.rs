//! # rdd-db-core
//!
//! Formato de documento **RDoc** (§3.2), tipos base y codec del motor rdd-db.
//!
//! El documento es autodescriptivo: la tabla de campos permite leer un campo sin
//! deserializar el resto. El crate no conoce `rdd-core` ni ningún driver: el motor
//! es independiente y solo `rdd-db-rdd` cruza al puerto `DbAdapter` (RA-014).

pub mod doc;
pub mod error;
pub mod types;

pub use doc::{Doc, MAX_DOC_BYTES, RDocView};
pub use error::{RDocError, Result};
pub use types::{FieldDictionary, FieldId, Value};
