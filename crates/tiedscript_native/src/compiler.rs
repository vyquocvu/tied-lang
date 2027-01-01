use crate::ast::Program;
use crate::checker::check_program;
use crate::codegen::generate_with_mappings;
use crate::diagnostics::{has_errors, has_warnings, sort_diagnostics, Diagnostic, Severity};
use crate::lexer::lex;
use crate::ast::{Block, Decl, ElseBranch, Expr, ForInit, Program as AstProgram, Stmt};
use crate::parser::{parse, parse_recovering};
use crate::types::{type_to_string, Type};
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

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FieldInfoJson {
    pub name: String,
    pub ty: String,
    pub readonly: bool,
    pub optional: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExprTypeEntry {
    pub start: usize,
    pub end: usize,
    pub ty: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fields: Option<Vec<FieldInfoJson>>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalSymbolEntry {
    pub name: String,
    pub def_start: usize,
    pub def_end: usize,
    pub scope_start: usize,
    pub scope_end: usize,
    pub ty: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fields: Option<Vec<FieldInfoJson>>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EnumVariantEntry {
    pub name: String,
    pub arity: usize,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EnumInfoEntry {
    pub name: String,
    pub variants: Vec<EnumVariantEntry>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AnalysisOutput {
    pub diagnostics: Vec<Diagnostic>,
    pub expr_types: Vec<ExprTypeEntry>,
    pub locals: Vec<LocalSymbolEntry>,
    pub enums: Vec<EnumInfoEntry>,
}

fn fields_of_type(ty: &Type) -> Option<Vec<FieldInfoJson>> {
    match ty {
        Type::Object { fields, .. } => Some(
            fields
                .iter()
                .map(|f| FieldInfoJson {
                    name: f.name.clone(),
                    ty: type_to_string(&f.ty),
                    readonly: f.readonly,
                    optional: f.optional,
                })
                .collect(),
        ),
        _ => None,
    }
}

fn collect_expr_types(
    expr: &Expr,
    types: &std::collections::HashMap<usize, Type>,
    out: &mut Vec<ExprTypeEntry>,
    locals: &mut Vec<LocalSymbolEntry>,
) {
    if let Some(ty) = types.get(&expr.id()) {
        if !matches!(ty, Type::Error) {
            let span = expr.span();
            out.push(ExprTypeEntry {
                start: span.start,
                end: span.end,
                ty: type_to_string(ty),
                fields: fields_of_type(ty),
            });
        }
    }
    match expr {
        Expr::Array(a) => {
            for e in &a.elements {
                collect_expr_types(e, types, out, locals);
            }
        }
        Expr::Object(o) => {
            for f in &o.fields {
                collect_expr_types(&f.value, types, out, locals);
            }
        }
        Expr::Template(t) => {
            for e in &t.expressions {
                collect_expr_types(e, types, out, locals);
            }
        }
        Expr::Await(a) => collect_expr_types(&a.expr, types, out, locals),
        Expr::Try(t) => collect_expr_types(&t.expr, types, out, locals),
        Expr::Move(m) => collect_expr_types(&m.expr, types, out, locals),
        Expr::Unary(u) => collect_expr_types(&u.operand, types, out, locals),
        Expr::Update(u) => collect_expr_types(&u.operand, types, out, locals),
        Expr::Binary(b) => {
            collect_expr_types(&b.left, types, out, locals);
            collect_expr_types(&b.right, types, out, locals);
        }
        Expr::Conditional(c) => {
            collect_expr_types(&c.condition, types, out, locals);
            collect_expr_types(&c.consequent, types, out, locals);
            collect_expr_types(&c.alternate, types, out, locals);
        }
        Expr::Assign(a) => {
            collect_expr_types(&a.target, types, out, locals);
            collect_expr_types(&a.value, types, out, locals);
        }
        Expr::Call(c) => {
            collect_expr_types(&c.callee, types, out, locals);
            for arg in &c.args {
                collect_expr_types(arg, types, out, locals);
            }
        }
        Expr::Field(f) => collect_expr_types(&f.object, types, out, locals),
        Expr::Index(i) => {
            collect_expr_types(&i.object, types, out, locals);
            collect_expr_types(&i.index, types, out, locals);
        }
        Expr::Match(m) => {
            collect_expr_types(&m.scrutinee, types, out, locals);
            for arm in &m.arms {
                if let Some(g) = &arm.guard {
                    collect_expr_types(g, types, out, locals);
                }
                collect_expr_types(&arm.body, types, out, locals);
            }
        }
        Expr::Arrow(a) => {
            collect_block_analysis(&a.body, a.span.start, a.span.end, types, out, locals);
        }
        Expr::Number(_) | Expr::String(_) | Expr::Boolean(_) | Expr::Identifier(_) => {}
    }
}

fn collect_block_analysis(
    block: &Block,
    scope_start: usize,
    scope_end: usize,
    types: &std::collections::HashMap<usize, Type>,
    out: &mut Vec<ExprTypeEntry>,
    locals: &mut Vec<LocalSymbolEntry>,
) {
    for stmt in &block.statements {
        match stmt {
            Stmt::Var(v) => {
                collect_expr_types(&v.init, types, out, locals);
                if let Some(ty) = types.get(&v.init.id()) {
                    if !matches!(ty, Type::Error) && !v.name.is_empty() {
                        locals.push(LocalSymbolEntry {
                            name: v.name.clone(),
                            def_start: v.name_span.start,
                            def_end: v.name_span.end,
                            scope_start,
                            scope_end,
                            ty: type_to_string(ty),
                            fields: fields_of_type(ty),
                        });
                    }
                }
            }
            Stmt::Return(r) => {
                if let Some(v) = &r.value {
                    collect_expr_types(v, types, out, locals);
                }
            }
            Stmt::If(i) => {
                collect_expr_types(&i.condition, types, out, locals);
                collect_block_analysis(&i.then_branch, i.then_branch.span.start, i.then_branch.span.end, types, out, locals);
                if let Some(eb) = &i.else_branch {
                    match &**eb {
                        ElseBranch::Block(b) => {
                            collect_block_analysis(b, b.span.start, b.span.end, types, out, locals);
                        }
                        ElseBranch::If(nested) => {
                            let wrapper = Block {
                                kind: "block",
                                statements: vec![Stmt::If(nested.clone())],
                                span: nested.span,
                            };
                            collect_block_analysis(&wrapper, nested.span.start, nested.span.end, types, out, locals);
                        }
                    }
                }
            }
            Stmt::While(w) => {
                collect_expr_types(&w.condition, types, out, locals);
                collect_block_analysis(&w.body, w.body.span.start, w.body.span.end, types, out, locals);
            }
            Stmt::For(f) => {
                if let Some(init) = &f.init {
                    match &**init {
                        ForInit::Var(v) => {
                            collect_expr_types(&v.init, types, out, locals);
                            if let Some(ty) = types.get(&v.init.id()) {
                                if !matches!(ty, Type::Error) && !v.name.is_empty() {
                                    locals.push(LocalSymbolEntry {
                                        name: v.name.clone(),
                                        def_start: v.name_span.start,
                                        def_end: v.name_span.end,
                                        scope_start: f.span.start,
                                        scope_end: f.span.end,
                                        ty: type_to_string(ty),
                                        fields: fields_of_type(ty),
                                    });
                                }
                            }
                        }
                        ForInit::Expr(e) => collect_expr_types(e, types, out, locals),
                    }
                }
                if let Some(c) = &f.condition {
                    collect_expr_types(c, types, out, locals);
                }
                if let Some(u) = &f.update {
                    collect_expr_types(u, types, out, locals);
                }
                collect_block_analysis(&f.body, f.body.span.start, f.body.span.end, types, out, locals);
            }
            Stmt::ForOf(f) => {
                collect_expr_types(&f.iterable, types, out, locals);
                if let Some(Type::Array(elem)) = types.get(&f.iterable.id()) {
                    if !matches!(elem.as_ref(), Type::Error) && !f.name.is_empty() {
                        locals.push(LocalSymbolEntry {
                            name: f.name.clone(),
                            def_start: f.name_span.start,
                            def_end: f.name_span.end,
                            scope_start: f.span.start,
                            scope_end: f.span.end,
                            ty: type_to_string(elem),
                            fields: fields_of_type(elem),
                        });
                    }
                }
                collect_block_analysis(&f.body, f.body.span.start, f.body.span.end, types, out, locals);
            }
            Stmt::Block(b) => {
                collect_block_analysis(&b.block, b.block.span.start, b.block.span.end, types, out, locals);
            }
            Stmt::Expr(e) => collect_expr_types(&e.expr, types, out, locals),
            Stmt::Defer(d) => collect_block_analysis(&d.body, d.body.span.start, d.body.span.end, types, out, locals),
            Stmt::Break(_) | Stmt::Continue(_) => {}
        }
    }
}

pub fn analyze_source(source: &str) -> AnalysisOutput {
    let lexed = lex(source);
    let mut diagnostics = lexed.diagnostics;
    let (program, parse_diags) = parse_recovering(lexed.tokens);
    diagnostics.extend(parse_diags);

    let checked = check_program(&program);
    diagnostics.extend(checked.diagnostics);
    sort_diagnostics(&mut diagnostics);

    let mut expr_types = Vec::new();
    let mut locals = Vec::new();
    let mut enums = Vec::new();

    for decl in &program.decls {
        match decl {
            Decl::Enum(e) => {
                enums.push(EnumInfoEntry {
                    name: e.name.clone(),
                    variants: e
                        .variants
                        .iter()
                        .map(|v| EnumVariantEntry {
                            name: v.name.clone(),
                            arity: v.payload.len(),
                        })
                        .collect(),
                });
            }
            Decl::Function(f) => {
                collect_block_analysis(
                    &f.body,
                    f.span.start,
                    f.span.end,
                    &checked.types,
                    &mut expr_types,
                    &mut locals,
                );
            }
            _ => {}
        }
    }

    let _ = &AstProgram { ..program };
    AnalysisOutput {
        diagnostics,
        expr_types,
        locals,
        enums,
    }
}
