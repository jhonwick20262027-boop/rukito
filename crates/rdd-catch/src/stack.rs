//! Stack y huella de agrupación (§10.14, RF-283).

use std::error::Error;

use sha2::{Digest, Sha256};

use crate::event::{Exception, StackFrame};

/// Convierte un error en excepción con el stack del punto de captura.
pub(crate) fn exception(error: &(dyn Error + 'static), kind: &str) -> Exception {
    let value = error.to_string();
    let frames = frames_from_backtrace(&std::backtrace::Backtrace::force_capture().to_string());
    Exception {
        kind: kind.to_owned(),
        value: if value.is_empty() {
            kind.to_owned()
        } else {
            value
        },
        frames,
    }
}

/// Nombre corto y estable del tipo de un error.
pub(crate) fn short_type_name(name: &str) -> String {
    let name = name.strip_prefix("dyn ").unwrap_or(name);
    let name = name.split('<').next().unwrap_or(name);
    name.rsplit("::").next().unwrap_or(name).to_owned()
}

/// Lee las tramas del texto que imprime `std::backtrace::Backtrace`.
pub(crate) fn frames_from_backtrace(text: &str) -> Vec<StackFrame> {
    let mut frames: Vec<StackFrame> = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim_start();
        if let Some(symbol) = frame_symbol(trimmed) {
            let symbol = symbol.trim();
            frames.push(StackFrame {
                symbol: if symbol.is_empty() {
                    "<desconocido>".to_owned()
                } else {
                    symbol.to_owned()
                },
                ..StackFrame::default()
            });
            continue;
        }
        if let Some(location) = trimmed.strip_prefix("at ")
            && let Some(frame) = frames.last_mut()
        {
            let (file, line, column) = parse_location(location.trim());
            frame.in_app = file.as_deref().is_some_and(is_app_path);
            frame.file = file;
            frame.line = line;
            frame.column = column;
        }
    }
    frames
}

/// `   0: simbolo` sin el índice.
fn frame_symbol(line: &str) -> Option<&str> {
    let digits = line.chars().take_while(char::is_ascii_digit).count();
    if digits == 0 {
        return None;
    }
    line[digits..].strip_prefix(": ")
}

/// `archivo:línea:columna`, tolerando la ausencia de columna.
fn parse_location(location: &str) -> (Option<String>, Option<u32>, Option<u32>) {
    let parts: Vec<&str> = location.rsplitn(3, ':').collect();
    if parts.len() == 3 {
        let (file, line, column) = (parts[2], parts[1], parts[0]);
        if let (Ok(line), Ok(column)) = (line.parse::<u32>(), column.parse::<u32>()) {
            return (Some(file.to_owned()), Some(line), Some(column));
        }
    }
    if parts.len() >= 2 {
        let (file, line) = (parts[1], parts[0]);
        if let Ok(line) = line.parse::<u32>() {
            return (Some(file.to_owned()), Some(line), None);
        }
    }
    (Some(location.to_owned()), None, None)
}

/// RF-283: fuera de la app quedan el registro de cargo, `rustc` y la biblioteca.
fn is_app_path(file: &str) -> bool {
    let normalized = file.replace('\\', "/");
    !(normalized.contains("/.cargo/registry/")
        || normalized.contains("/cargo/git/checkouts/")
        || normalized.contains("/rustc/")
        || normalized.contains("/library/")
        || normalized.starts_with("library/"))
}

/// Huella de 16 hexadecimales sobre `tipo|símbolo|culprit`.
pub(crate) fn fingerprint_exception(exception: &Exception) -> String {
    let first = exception
        .frames
        .iter()
        .find(|frame| frame.in_app)
        .or_else(|| exception.frames.first());
    let symbol = first.map(|frame| frame.symbol.as_str()).unwrap_or("");
    let culprit = exception
        .frames
        .iter()
        .filter(|frame| frame.in_app)
        .find_map(|frame| match (&frame.file, frame.line) {
            (Some(file), Some(line)) => Some(format!("{file}:{line}")),
            (Some(file), None) => Some(file.clone()),
            _ => None,
        })
        .unwrap_or_else(|| exception.value.clone());
    fingerprint_base(&exception.kind, symbol, &culprit)
}

/// Huella de un mensaje sin stack.
pub(crate) fn fingerprint_message(message: &str) -> String {
    fingerprint_base("message", "", message)
}

fn fingerprint_base(kind: &str, symbol: &str, culprit: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(kind.as_bytes());
    hasher.update(b"|");
    hasher.update(symbol.as_bytes());
    hasher.update(b"|");
    hasher.update(culprit.as_bytes());
    let digest = hex::encode(hasher.finalize());
    digest.chars().take(16).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "   0: rdd_catch::stack::exception\n\
             at ./src/stack.rs:12:5\n\
   1: core::result::Result::unwrap\n\
             at /rustc/abc/library/core/src/result.rs:100:1\n\
   2: todo_app::handler\n\
             at src/modules/todo.rs:40:9\n\
   3: <unknown>\n";

    #[test]
    fn lee_tramas_y_marca_las_de_la_app() {
        let frames = frames_from_backtrace(SAMPLE);
        assert_eq!(frames.len(), 4);
        assert_eq!(frames[0].symbol, "rdd_catch::stack::exception");
        assert_eq!(frames[0].file.as_deref(), Some("./src/stack.rs"));
        assert_eq!(frames[0].line, Some(12));
        assert_eq!(frames[0].column, Some(5));
        assert!(frames[0].in_app);
        assert!(!frames[1].in_app);
        assert!(frames[2].in_app);
        assert_eq!(frames[2].line, Some(40));
        assert_eq!(frames[3].symbol, "<unknown>");
        assert!(!frames[3].in_app);
    }

    #[test]
    fn la_huella_es_estable_y_distingue_errores() {
        let one = Exception {
            kind: "std::io::Error".to_owned(),
            value: "boom".to_owned(),
            frames: frames_from_backtrace(SAMPLE),
        };
        let same = one.clone();
        assert_eq!(fingerprint_exception(&one), fingerprint_exception(&same));

        let mut other = one.clone();
        other.value = "otro".to_owned();
        other.kind = "otro::Error".to_owned();
        assert_ne!(fingerprint_exception(&one), fingerprint_exception(&other));
    }

    #[test]
    fn sin_tramas_la_huella_usa_el_mensaje() {
        let exception = Exception {
            kind: "Error".to_owned(),
            value: "fallo".to_owned(),
            frames: Vec::new(),
        };
        let fingerprint = fingerprint_exception(&exception);
        assert_eq!(fingerprint.len(), 16);
        assert_eq!(fingerprint, fingerprint_exception(&exception.clone()));
    }
}
