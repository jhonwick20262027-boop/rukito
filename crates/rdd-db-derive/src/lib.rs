//! Macros del motor rdd-db (hito M4).
//!
//! La Fase 0 solo registra el punto de entrada. Los accesores tipados que consume
//! el DSL de consultas se generan en M4.

use proc_macro::TokenStream;

/// Genera accesores tipados para un agregado (M4).
///
/// Placeholder de la Fase 0: devuelve un `TokenStream` vacío para que el crate
/// compile y el nombre quede reservado.
#[proc_macro_derive(Aggregate, attributes(rdd_db))]
pub fn derive_aggregate(_input: TokenStream) -> TokenStream {
    TokenStream::new()
}
