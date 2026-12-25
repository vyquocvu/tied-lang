use crate::ast::Program;
use crate::checker::check_program;
use crate::codegen::generate;
use crate::diagnostics::{has_errors, has_warnings, sort_diagnostics, Diagnostic, Severity};
use crate::lexer::lex;
use crate::parser::parse;
use serde::Serialize;

#[derive(Debug, Serialize)]
pub struct LexOutput {
    pub tokens: Vec<crate::lexer::Token>,
    pub diagnostics: Vec<Diagnostic>,
}

#[derive(Debug, Serialize)]
pub struct ParseSuccess {
    pub ok: bool,
    pub program: Program,
}

#[derive(Debug, Serialize)]
pub struct ParseFailure {
    pub ok: bool,
    pub diagnostic: Diagnostic,
}

#[derive(Debug, Serialize)]
pub struct ParseOutput {
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub program: Option<Program>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub diagnostic: Option<Diagnostic>,
}

#[derive(Debug, Serialize)]
pub struct CompileOutput {
    pub code: Option<String>,
    pub diagnostics: Vec<Diagnostic>,
    pub program: Option<Program>,
}

pub fn lex_source(source: &str) -> LexOutput {
    let result = lex(source);
    LexOutput {
        tokens: result.tokens,
        diagnostics: result.diagnostics,
    }
}

pub fn parse_tokens(tokens: Vec<crate::lexer::Token>) -> ParseOutput {
    match parse(tokens) {
        Ok(program) => ParseOutput {
            ok: true,
            program: Some(program),
            diagnostic: None,
        },
        Err(diagnostic) => ParseOutput {
            ok: false,
            program: None,
            diagnostic: Some(diagnostic),
        },
    }
}

pub fn compile_source(source: &str, deny_warnings: bool) -> CompileOutput {
    let lexed = lex(source);
    let mut diagnostics: Vec<Diagnostic> = lexed.diagnostics;
    if has_errors(&diagnostics) {
        sort_diagnostics(&mut diagnostics);
        return CompileOutput {
            code: None,
            diagnostics,
            program: None,
        };
    }

    let program = match parse(lexed.tokens) {
        Ok(program) => program,
        Err(diagnostic) => {
            diagnostics.push(diagnostic);
            sort_diagnostics(&mut diagnostics);
            return CompileOutput {
                code: None,
                diagnostics,
                program: None,
            };
        }
    };

    let checked = check_program(&program);
    diagnostics.extend(checked.diagnostics);
    sort_diagnostics(&mut diagnostics);

    if has_errors(&diagnostics) || (deny_warnings && has_warnings(&diagnostics)) {
        return CompileOutput {
            code: None,
            diagnostics,
            program: Some(program),
        };
    }

    let code = generate(&program, &checked.types, &checked.variant_uses);
    CompileOutput {
        code: Some(code),
        diagnostics,
        program: Some(program),
    }
}

#[allow(dead_code)]
pub fn severity_is_error(severity: Severity) -> bool {
    severity == Severity::Error
}
