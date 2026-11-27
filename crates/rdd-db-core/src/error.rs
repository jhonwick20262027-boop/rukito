//! Errores del codec RDoc (§3.2, §7.8).
//!
//! El codec trata los bytes como entrada hostil: longitudes y offsets se validan
//! antes de reservar memoria o leer.

/// Error de codificación o decodificación de un documento RDoc.
#[derive(Debug, thiserror::Error)]
pub enum RDocError {
    /// El documento supera el límite de 16 MiB.
    #[error("documento demasiado grande: {0} bytes (máximo 16 MiB)")]
    TooLarge(usize),
    /// El primer byte no es el magic del formato.
    #[error("magic inválido: 0x{0:02X}")]
    BadMagic(u8),
    /// La versión del formato no la entiende este codec.
    #[error("versión de formato no soportada: {0}")]
    UnsupportedVersion(u8),
    /// Faltan bytes para completar la estructura declarada.
    #[error("documento truncado: se esperaban {expected} bytes y hay {actual}")]
    Truncated {
        /// Bytes que la estructura declara necesitar.
        expected: usize,
        /// Bytes realmente disponibles.
        actual: usize,
    },
    /// Un offset de la tabla de campos apunta fuera del documento.
    #[error("offset fuera de rango: {0}")]
    BadOffset(u32),
    /// Los field_id no están estrictamente ordenados.
    #[error("campo {0} duplicado o desordenado")]
    BadFieldOrder(u32),
    /// El byte de tipo no corresponde a ningún tipo conocido.
    #[error("tipo de valor desconocido: {0}")]
    BadType(u8),
    /// Hay más campos o elementos de los que la cabecera puede representar.
    #[error("demasiados campos o elementos: {0}")]
    TooManyFields(usize),
    /// Un campo de texto no es UTF-8 válido.
    #[error("UTF-8 inválido: {0}")]
    BadUtf8(#[from] std::str::Utf8Error),
}

/// Resultado del codec RDoc.
pub type Result<T> = std::result::Result<T, RDocError>;
