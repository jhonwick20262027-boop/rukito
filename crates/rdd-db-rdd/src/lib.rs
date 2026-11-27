//! Puente entre el motor rdd-db y el puerto `DbAdapter` de rdd (§11.2).
//!
//! La Fase 0 declara el esquema `rdd-db://` en el registro de adaptadores;
//! la implementación completa (`get`/`all`/`save`/`delete`) llega en M2.

/// Declara el esquema `rdd-db://` en el registro de adaptadores (§12.6).
pub fn register() {
    rdd_core::db::declare(&["rdd-db"], "rdd-db-rdd", "rdd-db");
}

pub mod adapter;

#[cfg(test)]
mod tests {
    use super::*;
    use rdd_core::db::Value;
    use rdd_core::db::Row;

    #[test]
    fn adapter_registers_rdd_db_scheme() {
        // Verify the declare function works without panic
        register();
    }
}