use crate::ast::Program;
use crate::checker::check_program;
use crate::codegen::generate_with_mappings;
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
pub struct ParseOutput {
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub program: Option<Program>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub diagnostic: Option<Diagnostic>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CompileOutput {
    pub code: Option<String>,
    pub source_map: Option<String>,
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

fn vlq_encode(value: isize, out: &mut String) {
    const BASE64: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut vlq = if value < 0 {
        ((-value) << 1) + 1
    } else {
        value << 1
    } as usize;
    loop {
        let mut digit = vlq & 0x1f;
        vlq >>= 5;
        if vlq > 0 {
            digit |= 0x20;
        }
        out.push(BASE64[digit] as char);
        if vlq == 0 {
            break;
        }
    }
}

fn build_source_map(source: &str, line_offsets: &[(usize, usize)]) -> String {
    let utf16: Vec<u16> = source.encode_utf16().collect();
    let mut line_starts = vec![0usize];
    for (i, &unit) in utf16.iter().enumerate() {
        if unit == b'\n' as u16 {
            line_starts.push(i + 1);
        }
    }
    let offset_to_line_col = |offset: usize| -> (isize, isize) {
        let idx = match line_starts.binary_search(&offset) {
            Ok(i) => i,
            Err(i) => i.saturating_sub(1),
        };
        let col = offset.saturating_sub(line_starts[idx]);
        (idx as isize, col as isize)
    };

    let mut mappings = String::new();
    let mut prev_js_line = 0usize;
    let mut prev_src_line = 0isize;
    let mut prev_src_col = 0isize;
    for &(js_line, byte_offset) in line_offsets {
        while prev_js_line < js_line {
            mappings.push(';');
            prev_js_line += 1;
        }
        let (src_line, src_col) = offset_to_line_col(byte_offset);
        // genCol=0 (2 spaces? 2 is fine, 0 covers the whole line), sourceIdx=0
        vlq_encode(0, &mut mappings);
        vlq_encode(0, &mut mappings);
        vlq_encode(src_line - prev_src_line, &mut mappings);
        vlq_encode(src_col - prev_src_col, &mut mappings);
        prev_src_line = src_line;
        prev_src_col = src_col;
    }

    serde_json::json!({
        "version": 3,
        "sources": ["<input>"],
        "names": [],
        "mappings": mappings
    })
    .to_string()
}

pub fn compile_source(source: &str, deny_warnings: bool) -> CompileOutput {
    let lexed = lex(source);
    let mut diagnostics: Vec<Diagnostic> = lexed.diagnostics;
    if has_errors(&diagnostics) {
        sort_diagnostics(&mut diagnostics);
        return CompileOutput {
            code: None,
            source_map: None,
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
                source_map: None,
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
            source_map: None,
            diagnostics,
            program: Some(program),
        };
    }

    let (code, line_offsets) = generate_with_mappings(&program, &checked.types, &checked.variant_uses);
    let source_map = build_source_map(source, &line_offsets);
    CompileOutput {
        code: Some(code),
        source_map: Some(source_map),
        diagnostics,
        program: Some(program),
    }
}

pub fn compile_source_to_c(source: &str, deny_warnings: bool) -> CompileOutput {
    let lexed = lex(source);
    let mut diagnostics: Vec<Diagnostic> = lexed.diagnostics;
    if has_errors(&diagnostics) {
        sort_diagnostics(&mut diagnostics);
        return CompileOutput {
            code: None,
            source_map: None,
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
                source_map: None,
                diagnostics,
                program: None,
            };
        }
    };

    let checked = check_program(&program);
    diagnostics.extend(checked.diagnostics);
    for decl in &program.decls {
        if let crate::ast::Decl::Extern(ext) = decl {
            diagnostics.push(crate::diagnostics::make_error(
                "E0238",
                format!(
                    "`extern function {}` is only supported when targeting JavaScript",
                    ext.name
                ),
                ext.span,
            ));
        }
    }
    sort_diagnostics(&mut diagnostics);

    if has_errors(&diagnostics) || (deny_warnings && has_warnings(&diagnostics)) {
        return CompileOutput {
            code: None,
            source_map: None,
            diagnostics,
            program: Some(program),
        };
    }

    let c_code = crate::c_codegen::generate_c(&program, &checked.types, &checked.variant_uses);
    CompileOutput {
        code: Some(c_code),
        source_map: None,
        diagnostics,
        program: Some(program),
    }
}

#[allow(dead_code)]
pub fn severity_is_error(severity: Severity) -> bool {
    severity == Severity::Error
}
