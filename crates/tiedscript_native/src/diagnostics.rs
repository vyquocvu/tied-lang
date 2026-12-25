use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Span {
    pub start: usize,
    pub end: usize,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Error,
    Warning,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Diagnostic {
    pub code: String,
    pub severity: Severity,
    pub message: String,
    pub span: Span,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notes: Option<Vec<String>>,
}

impl Diagnostic {
    pub fn error(code: &str, message: impl Into<String>, span: Span, notes: Option<Vec<String>>) -> Self {
        Diagnostic {
            code: code.to_string(),
            severity: Severity::Error,
            message: message.into(),
            span,
            notes,
        }
    }

    pub fn warning(code: &str, message: impl Into<String>, span: Span, notes: Option<Vec<String>>) -> Self {
        Diagnostic {
            code: code.to_string(),
            severity: Severity::Warning,
            message: message.into(),
            span,
            notes,
        }
    }
}

pub fn make_error(code: &str, message: impl Into<String>, span: Span) -> Diagnostic {
    Diagnostic::error(code, message, span, None)
}

pub fn make_error_notes(
    code: &str,
    message: impl Into<String>,
    span: Span,
    notes: Vec<String>,
) -> Diagnostic {
    Diagnostic::error(code, message, span, Some(notes))
}

pub fn make_warning(code: &str, message: impl Into<String>, span: Span) -> Diagnostic {
    Diagnostic::warning(code, message, span, None)
}

pub fn make_warning_notes(
    code: &str,
    message: impl Into<String>,
    span: Span,
    notes: Vec<String>,
) -> Diagnostic {
    Diagnostic::warning(code, message, span, Some(notes))
}

pub fn has_errors(diagnostics: &[Diagnostic]) -> bool {
    diagnostics.iter().any(|d| d.severity == Severity::Error)
}

pub fn has_warnings(diagnostics: &[Diagnostic]) -> bool {
    diagnostics.iter().any(|d| d.severity == Severity::Warning)
}

pub fn sort_diagnostics(diagnostics: &mut [Diagnostic]) {
    diagnostics.sort_by(|left, right| {
        left.span
            .start
            .cmp(&right.span.start)
            .then_with(|| severity_rank(left.severity).cmp(&severity_rank(right.severity)))
            .then_with(|| left.span.end.cmp(&right.span.end))
            .then_with(|| left.code.cmp(&right.code))
    });
}

fn severity_rank(severity: Severity) -> u8 {
    match severity {
        Severity::Error => 0,
        Severity::Warning => 1,
    }
}
