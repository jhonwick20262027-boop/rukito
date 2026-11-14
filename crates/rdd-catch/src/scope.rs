//! Scope por tarea de Tokio (§10.14, RF-281).
//!
//! `in_scope` abre un scope aislado para el futuro que envuelve; `scope` muta el
//! scope activo. Sin scope activo, el cierre trabaja sobre uno temporal para no
//! perder el valor de retorno ni entrar en pánico.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::future::Future;

use crate::event::{Breadcrumb, RequestInfo, User};

tokio::task_local! {
    static CURRENT: RefCell<Scope>;
}

/// Datos que acompañan a los eventos capturados dentro de su tarea.
#[derive(Clone, Debug)]
pub struct Scope {
    pub(crate) user: Option<User>,
    pub(crate) tags: BTreeMap<String, String>,
    pub(crate) extra: BTreeMap<String, serde_json::Value>,
    pub(crate) request: Option<RequestInfo>,
    pub(crate) breadcrumbs: Vec<Breadcrumb>,
    pub(crate) max_breadcrumbs: usize,
}

impl Default for Scope {
    fn default() -> Self {
        Self::with_max_breadcrumbs(32)
    }
}

impl Scope {
    /// Scope vacío con el anillo de 32 breadcrumbs.
    pub fn new() -> Self {
        Self::default()
    }

    pub(crate) fn with_max_breadcrumbs(max: usize) -> Self {
        Self {
            user: None,
            tags: BTreeMap::new(),
            extra: BTreeMap::new(),
            request: None,
            breadcrumbs: Vec::new(),
            max_breadcrumbs: max,
        }
    }

    /// Usuario afectado.
    pub fn set_user(&mut self, id: impl Into<String>, email: Option<String>) {
        self.user = Some(User {
            id: id.into(),
            email,
        });
    }

    /// Tag propio del scope.
    pub fn set_tag(&mut self, key: impl Into<String>, value: impl Into<String>) {
        self.tags.insert(key.into(), value.into());
    }

    /// Dato libre.
    pub fn set_extra(&mut self, key: impl Into<String>, value: serde_json::Value) {
        self.extra.insert(key.into(), value);
    }

    /// Petición asociada.
    pub fn set_request(&mut self, request: RequestInfo) {
        self.request = Some(request);
    }

    /// Añade una breadcrumb respetando el tope del anillo.
    pub fn add_breadcrumb(&mut self, breadcrumb: Breadcrumb) {
        if self.max_breadcrumbs == 0 {
            return;
        }
        self.breadcrumbs.push(breadcrumb);
        if self.breadcrumbs.len() > self.max_breadcrumbs {
            let excess = self.breadcrumbs.len() - self.max_breadcrumbs;
            self.breadcrumbs.drain(0..excess);
        }
    }
}

/// Ejecuta el cierre sobre el scope activo o uno temporal.
pub(crate) fn with_current<R>(max: usize, f: impl FnOnce(&mut Scope) -> R) -> R {
    if CURRENT.try_with(|_| ()).is_err() {
        return f(&mut Scope::with_max_breadcrumbs(max));
    }
    CURRENT.with(|slot| f(&mut slot.borrow_mut()))
}

/// Copia del scope activo, si el futuro corre dentro de `in_scope`.
pub(crate) fn snapshot() -> Option<Scope> {
    CURRENT.try_with(|slot| slot.borrow().clone()).ok()
}

/// Abre un scope aislado alrededor del futuro.
pub(crate) fn run<F>(max: usize, f: F) -> impl Future<Output = F::Output> + Send
where
    F: Future + Send,
{
    CURRENT.scope(RefCell::new(Scope::with_max_breadcrumbs(max)), f)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn el_anillo_respeta_el_tope() {
        let mut scope = Scope::with_max_breadcrumbs(2);
        for index in 0..4 {
            scope.add_breadcrumb(Breadcrumb::new("test", format!("{index}")));
        }
        assert_eq!(scope.breadcrumbs.len(), 2);
        assert_eq!(scope.breadcrumbs[0].message, "2");
        assert_eq!(scope.breadcrumbs[1].message, "3");
    }

    #[tokio::test]
    async fn in_scope_aisla_dos_tareas() {
        let one = run(8, async {
            with_current(8, |scope| scope.set_tag("tarea", "uno"));
            tokio::task::yield_now().await;
            with_current(8, |scope| scope.tags.get("tarea").cloned())
        });
        let two = run(8, async {
            with_current(8, |scope| scope.set_tag("tarea", "dos"));
            tokio::task::yield_now().await;
            with_current(8, |scope| scope.tags.get("tarea").cloned())
        });
        let (one, two) = tokio::join!(one, two);
        assert_eq!(one.as_deref(), Some("uno"));
        assert_eq!(two.as_deref(), Some("dos"));
    }

    #[test]
    fn sin_scope_el_cierre_no_pierde_el_retorno() {
        let value = with_current(4, |scope| {
            scope.set_tag("k", "v");
            7
        });
        assert_eq!(value, 7);
        assert!(snapshot().is_none());
    }
}
