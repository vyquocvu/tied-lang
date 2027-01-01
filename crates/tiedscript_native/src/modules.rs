use crate::ast::*;
use crate::checker::check_program;
use crate::codegen::{generate, generate_module};
use crate::diagnostics::{has_errors, make_error, make_error_notes, sort_diagnostics, Diagnostic, Span};
use crate::lexer::lex;
use crate::parser::parse_with_next_id;
use crate::stdlib::get_stdlib_module;
use serde::Serialize;
use std::collections::{HashMap, HashSet};

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModuleDiagnostic {
    pub file: String,
    #[serde(flatten)]
    pub diagnostic: Diagnostic,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BundleCompileOutput {
    pub code: Option<String>,
    pub diagnostics: Vec<ModuleDiagnostic>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EmittedModule {
    pub file: String,
    pub code: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModulesCompileOutput {
    pub modules: Option<Vec<EmittedModule>>,
    pub diagnostics: Vec<ModuleDiagnostic>,
}

pub fn resolve_module_specifier(from_file: &str, specifier: &str) -> Result<String, String> {
    if specifier.starts_with("std/") {
        if get_stdlib_module(specifier).is_some() {
            return Ok(specifier.to_string());
        }
        return Err(format!("unknown standard library module `{specifier}`"));
    }
    if !specifier.starts_with("./") && !specifier.starts_with("../") {
        return Err(format!(
            "module specifier `{specifier}` must be a relative path (`./...` or `../...`) or `std/...`"
        ));
    }
    let mut parts: Vec<&str> = Vec::new();
    let dir = match from_file.rfind('/') {
        Some(idx) => &from_file[..idx],
        None => "",
    };
    if !dir.is_empty() {
        for p in dir.split('/') {
            if !p.is_empty() && p != "." {
                parts.push(p);
            }
        }
    }
    for p in specifier.split('/') {
        if p.is_empty() || p == "." {
            continue;
        }
        if p == ".." {
            if parts.is_empty() {
                parts.push("..");
            } else if parts.last() == Some(&"..") {
                parts.push("..");
            } else {
                parts.pop();
            }
        } else {
            parts.push(p);
        }
    }
    let mut resolved = parts.join("/");
    if !resolved.ends_with(".tied") {
        resolved.push_str(".tied");
    }
    Ok(resolved)
}

pub fn compile_bundle(
    entry_file: &str,
    sources: &HashMap<String, String>,
    deny_warnings: bool,
) -> BundleCompileOutput {
    let mut diagnostics: Vec<ModuleDiagnostic> = Vec::new();
    let mut parsed_modules: HashMap<String, Program> = HashMap::new();
    let mut order: Vec<String> = Vec::new();
    let mut visiting: Vec<String> = Vec::new();
    let mut visited: HashSet<String> = HashSet::new();

    let mut next_expr_id: usize = 1;

    fn visit(
        file: &str,
        sources: &HashMap<String, String>,
        parsed_modules: &mut HashMap<String, Program>,
        order: &mut Vec<String>,
        visiting: &mut Vec<String>,
        visited: &mut HashSet<String>,
        diagnostics: &mut Vec<ModuleDiagnostic>,
        next_expr_id: &mut usize,
    ) {
        if visited.contains(file) {
            return;
        }
        visiting.push(file.to_string());

        let source_text = if let Some(std_src) = get_stdlib_module(file) {
            std_src.to_string()
        } else if let Some(src) = sources.get(file) {
            src.clone()
        } else {
            diagnostics.push(ModuleDiagnostic {
                file: file.to_string(),
                diagnostic: make_error(
                    "E0234",
                    format!("cannot find module `{file}`"),
                    Span { start: 0, end: 0 },
                ),
            });
            visiting.pop();
            visited.insert(file.to_string());
            return;
        };

        let lexed = lex(&source_text);
        if has_errors(&lexed.diagnostics) {
            for d in lexed.diagnostics {
                diagnostics.push(ModuleDiagnostic {
                    file: file.to_string(),
                    diagnostic: d,
                });
            }
            visiting.pop();
            visited.insert(file.to_string());
            return;
        }
        for d in lexed.diagnostics {
            diagnostics.push(ModuleDiagnostic {
                file: file.to_string(),
                diagnostic: d,
            });
        }

        let program = match parse_with_next_id(lexed.tokens, file.starts_with("std/"), next_expr_id) {
            Ok(p) => p,
            Err(d) => {
                diagnostics.push(ModuleDiagnostic {
                    file: file.to_string(),
                    diagnostic: d,
                });
                visiting.pop();
                visited.insert(file.to_string());
                return;
            }
        };

        for imp in &program.imports {
            match resolve_module_specifier(file, &imp.source) {
                Ok(target) => {
                    if let Some(pos) = visiting.iter().position(|x| x == &target) {
                        let mut chain: Vec<String> = visiting[pos..].to_vec();
                        chain.push(target.clone());
                        diagnostics.push(ModuleDiagnostic {
                            file: file.to_string(),
                            diagnostic: make_error_notes(
                                "E0233",
                                format!("circular import detected: {}", chain.join(" -> ")),
                                imp.source_span,
                                vec!["break the cycle by moving shared types or helpers into a separate module".to_string()],
                            ),
                        });
                    } else if !visited.contains(&target) {
                        if !target.starts_with("std/") && !sources.contains_key(&target) {
                            diagnostics.push(ModuleDiagnostic {
                                file: file.to_string(),
                                diagnostic: make_error(
                                    "E0234",
                                    format!("cannot find module `{}`", imp.source),
                                    imp.source_span,
                                ),
                            });
                        } else {
                            visit(
                                &target,
                                sources,
                                parsed_modules,
                                order,
                                visiting,
                                visited,
                                diagnostics,
                                next_expr_id,
                            );
                        }
                    }
                }
                Err(msg) => {
                    diagnostics.push(ModuleDiagnostic {
                        file: file.to_string(),
                        diagnostic: make_error("E0234", msg, imp.source_span),
                    });
                }
            }
        }

        visiting.pop();
        visited.insert(file.to_string());
        parsed_modules.insert(file.to_string(), program);
        order.push(file.to_string());
    }

    visit(
        entry_file,
        sources,
        &mut parsed_modules,
        &mut order,
        &mut visiting,
        &mut visited,
        &mut diagnostics,
        &mut next_expr_id,
    );

    if diagnostics.iter().any(|d| d.diagnostic.severity == crate::diagnostics::Severity::Error) {
        return BundleCompileOutput {
            code: None,
            diagnostics,
        };
    }

    // Build export table: file -> (exported_name -> mangled_name)
    let mut module_exports: HashMap<String, HashMap<String, String>> = HashMap::new();
    let mut module_internal_maps: HashMap<String, HashMap<String, String>> = HashMap::new();

    for (idx, file) in order.iter().enumerate() {
        let is_entry = file == entry_file;
        let program = &parsed_modules[file];
        let mut exports = HashMap::new();
        let mut internal_map = HashMap::new();
        for decl in &program.decls {
            let orig = decl.name().to_string();
            let mangled = if is_entry {
                orig.clone()
            } else {
                format!("__tied_m{idx}_{orig}")
            };
            internal_map.insert(orig.clone(), mangled.clone());
            let exported = match decl {
                Decl::Function(d) => d.exported,
                Decl::Extern(d) => d.exported,
                Decl::TypeAlias(d) => d.exported,
                Decl::Enum(d) => d.exported,
                Decl::Refinement(d) => d.exported,
            };
            if exported {
                exports.insert(orig, mangled);
            }
        }
        module_exports.insert(file.clone(), exports);
        module_internal_maps.insert(file.clone(), internal_map);
    }

    let mut combined_decls: Vec<Decl> = Vec::new();
    for file in &order {
        let mut program = parsed_modules.remove(file).unwrap();
        let mut rename_map = module_internal_maps[file].clone();
        let mut imported_names: HashSet<String> = HashSet::new();

        for imp in &program.imports {
            let target = resolve_module_specifier(file, &imp.source).unwrap();
            let target_exports = &module_exports[&target];
            for item in &imp.names {
                let local_name = item.alias.as_ref().unwrap_or(&item.name).clone();
                if !imported_names.insert(local_name.clone()) {
                    diagnostics.push(ModuleDiagnostic {
                        file: file.to_string(),
                        diagnostic: make_error(
                            "E0236",
                            format!("duplicate imported name `{local_name}`"),
                            item.span,
                        ),
                    });
                    continue;
                }
                if let Some(mangled) = target_exports.get(&item.name) {
                    rename_map.insert(local_name, mangled.clone());
                } else {
                    diagnostics.push(ModuleDiagnostic {
                        file: file.to_string(),
                        diagnostic: make_error(
                            "E0235",
                            format!("module `{}` does not export `{}`", imp.source, item.name),
                            item.name_span,
                        ),
                    });
                }
            }
        }

        for decl in &mut program.decls {
            rename_decl(decl, &rename_map);
        }
        combined_decls.extend(program.decls);
    }

    if diagnostics.iter().any(|d| d.diagnostic.severity == crate::diagnostics::Severity::Error) {
        return BundleCompileOutput {
            code: None,
            diagnostics,
        };
    }

    let combined_program = Program {
        kind: "program",
        imports: Vec::new(),
        decls: combined_decls,
        span: Span { start: 0, end: 0 },
    };

    let checked = check_program(&combined_program);
    let mut raw_diags = checked.diagnostics;
    sort_diagnostics(&mut raw_diags);

    for d in raw_diags {
        diagnostics.push(ModuleDiagnostic {
            file: entry_file.to_string(),
            diagnostic: d,
        });
    }

    let any_err = diagnostics
        .iter()
        .any(|d| d.diagnostic.severity == crate::diagnostics::Severity::Error);
    let any_warn = diagnostics
        .iter()
        .any(|d| d.diagnostic.severity == crate::diagnostics::Severity::Warning);

    if any_err || (deny_warnings && any_warn) {
        return BundleCompileOutput {
            code: None,
            diagnostics,
        };
    }

    let code = generate(&combined_program, &checked.types, &checked.variant_uses);
    BundleCompileOutput {
        code: Some(code),
        diagnostics,
    }
}

pub fn compile_bundle_to_c(
    entry_file: &str,
    sources: &HashMap<String, String>,
    deny_warnings: bool,
) -> BundleCompileOutput {
    compile_bundle_with_target(entry_file, sources, deny_warnings, true)
}

fn compile_bundle_with_target(
    entry_file: &str,
    sources: &HashMap<String, String>,
    deny_warnings: bool,
    emit_c: bool,
) -> BundleCompileOutput {
    let mut diagnostics: Vec<ModuleDiagnostic> = Vec::new();
    let mut parsed_modules: HashMap<String, Program> = HashMap::new();
    let mut order: Vec<String> = Vec::new();
    let mut visiting: Vec<String> = Vec::new();
    let mut visited: HashSet<String> = HashSet::new();
    let mut next_expr_id: usize = 1;

    fn visit_c(
        file: &str,
        sources: &HashMap<String, String>,
        parsed_modules: &mut HashMap<String, Program>,
        order: &mut Vec<String>,
        visiting: &mut Vec<String>,
        visited: &mut HashSet<String>,
        diagnostics: &mut Vec<ModuleDiagnostic>,
        next_expr_id: &mut usize,
    ) {
        if visited.contains(file) {
            return;
        }
        visiting.push(file.to_string());
        let source_text = if let Some(std_src) = get_stdlib_module(file) {
            std_src.to_string()
        } else if let Some(src) = sources.get(file) {
            src.clone()
        } else {
            diagnostics.push(ModuleDiagnostic {
                file: file.to_string(),
                diagnostic: make_error(
                    "E0234",
                    format!("cannot find module `{file}`"),
                    Span { start: 0, end: 0 },
                ),
            });
            visiting.pop();
            visited.insert(file.to_string());
            return;
        };
        let lexed = lex(&source_text);
        if has_errors(&lexed.diagnostics) {
            for d in lexed.diagnostics {
                diagnostics.push(ModuleDiagnostic { file: file.to_string(), diagnostic: d });
            }
            visiting.pop();
            visited.insert(file.to_string());
            return;
        }
        for d in lexed.diagnostics {
            diagnostics.push(ModuleDiagnostic { file: file.to_string(), diagnostic: d });
        }
        let program = match parse_with_next_id(lexed.tokens, file.starts_with("std/"), next_expr_id) {
            Ok(p) => p,
            Err(d) => {
                diagnostics.push(ModuleDiagnostic { file: file.to_string(), diagnostic: d });
                visiting.pop();
                visited.insert(file.to_string());
                return;
            }
        };
        for imp in &program.imports {
            match resolve_module_specifier(file, &imp.source) {
                Ok(target) => {
                    if let Some(pos) = visiting.iter().position(|x| x == &target) {
                        let mut chain: Vec<String> = visiting[pos..].to_vec();
                        chain.push(target.clone());
                        diagnostics.push(ModuleDiagnostic {
                            file: file.to_string(),
                            diagnostic: make_error_notes(
                                "E0233",
                                format!("circular import detected: {}", chain.join(" -> ")),
                                imp.source_span,
                                vec!["break the cycle by moving shared types or helpers into a separate module".to_string()],
                            ),
                        });
                    } else if !visited.contains(&target) {
                        if !target.starts_with("std/") && !sources.contains_key(&target) {
                            diagnostics.push(ModuleDiagnostic {
                                file: file.to_string(),
                                diagnostic: make_error(
                                    "E0234",
                                    format!("cannot find module `{}`", imp.source),
                                    imp.source_span,
                                ),
                            });
                        } else {
                            visit_c(&target, sources, parsed_modules, order, visiting, visited, diagnostics, next_expr_id);
                        }
                    }
                }
                Err(msg) => {
                    diagnostics.push(ModuleDiagnostic {
                        file: file.to_string(),
                        diagnostic: make_error("E0234", msg, imp.source_span),
                    });
                }
            }
        }
        visiting.pop();
        visited.insert(file.to_string());
        parsed_modules.insert(file.to_string(), program);
        order.push(file.to_string());
    }

    visit_c(
        entry_file,
        sources,
        &mut parsed_modules,
        &mut order,
        &mut visiting,
        &mut visited,
        &mut diagnostics,
        &mut next_expr_id,
    );

    if diagnostics.iter().any(|d| d.diagnostic.severity == crate::diagnostics::Severity::Error) {
        return BundleCompileOutput { code: None, diagnostics };
    }

    let mut module_exports: HashMap<String, HashMap<String, String>> = HashMap::new();
    let mut module_internal_maps: HashMap<String, HashMap<String, String>> = HashMap::new();
    for (idx, file) in order.iter().enumerate() {
        let is_entry = file == entry_file;
        let program = &parsed_modules[file];
        let mut exports = HashMap::new();
        let mut internal_map = HashMap::new();
        for decl in &program.decls {
            let orig = decl.name().to_string();
            let mangled = if is_entry { orig.clone() } else { format!("__tied_m{idx}_{orig}") };
            internal_map.insert(orig.clone(), mangled.clone());
            let exported = match decl {
                Decl::Function(d) => d.exported,
                Decl::Extern(d) => d.exported,
                Decl::TypeAlias(d) => d.exported,
                Decl::Enum(d) => d.exported,
                Decl::Refinement(d) => d.exported,
            };
            if exported {
                exports.insert(orig, mangled);
            }
        }
        module_exports.insert(file.clone(), exports);
        module_internal_maps.insert(file.clone(), internal_map);
    }

    let mut combined_decls: Vec<Decl> = Vec::new();
    for file in &order {
        let mut program = parsed_modules.remove(file).unwrap();
        let mut rename_map = module_internal_maps[file].clone();
        let mut imported_names: HashSet<String> = HashSet::new();
        for imp in &program.imports {
            let target = resolve_module_specifier(file, &imp.source).unwrap();
            let target_exports = &module_exports[&target];
            for item in &imp.names {
                let local_name = item.alias.as_ref().unwrap_or(&item.name).clone();
                if !imported_names.insert(local_name.clone()) {
                    diagnostics.push(ModuleDiagnostic {
                        file: file.to_string(),
                        diagnostic: make_error("E0236", format!("duplicate imported name `{local_name}`"), item.span),
                    });
                    continue;
                }
                if let Some(mangled) = target_exports.get(&item.name) {
                    rename_map.insert(local_name, mangled.clone());
                } else {
                    diagnostics.push(ModuleDiagnostic {
                        file: file.to_string(),
                        diagnostic: make_error("E0235", format!("module `{}` does not export `{}`", imp.source, item.name), item.name_span),
                    });
                }
            }
        }
        for decl in &mut program.decls {
            if emit_c {
                if let Decl::Extern(ext) = decl {
                    diagnostics.push(ModuleDiagnostic {
                        file: file.to_string(),
                        diagnostic: make_error(
                            "E0238",
                            format!("`extern function {}` is only supported when targeting JavaScript", ext.name),
                            ext.span,
                        ),
                    });
                }
            }
            rename_decl(decl, &rename_map);
        }
        combined_decls.extend(program.decls);
    }

    if diagnostics.iter().any(|d| d.diagnostic.severity == crate::diagnostics::Severity::Error) {
        return BundleCompileOutput { code: None, diagnostics };
    }

    let combined_program = Program {
        kind: "program",
        imports: Vec::new(),
        decls: combined_decls,
        span: Span { start: 0, end: 0 },
    };
    let checked = check_program(&combined_program);
    let mut raw_diags = checked.diagnostics;
    sort_diagnostics(&mut raw_diags);
    for d in raw_diags {
        diagnostics.push(ModuleDiagnostic { file: entry_file.to_string(), diagnostic: d });
    }
    let any_err = diagnostics.iter().any(|d| d.diagnostic.severity == crate::diagnostics::Severity::Error);
    let any_warn = diagnostics.iter().any(|d| d.diagnostic.severity == crate::diagnostics::Severity::Warning);
    if any_err || (deny_warnings && any_warn) {
        return BundleCompileOutput { code: None, diagnostics };
    }

    let code = if emit_c {
        crate::c_codegen::generate_c(&combined_program, &checked.types, &checked.variant_uses)
    } else {
        generate(&combined_program, &checked.types, &checked.variant_uses)
    };
    BundleCompileOutput { code: Some(code), diagnostics }
}

fn module_js_name(file: &str) -> String {
    if let Some(rest) = file.strip_prefix("std/") {
        return format!("__std_{}.js", rest.replace('/', "_"));
    }
    if let Some(stem) = file.strip_suffix(".tied") {
        return format!("{stem}.js");
    }
    format!("{file}.js")
}

pub fn compile_modules(
    entry_file: &str,
    sources: &HashMap<String, String>,
    deny_warnings: bool,
) -> ModulesCompileOutput {
    let mut parsed_modules: HashMap<String, Program> = HashMap::new();
    let mut order: Vec<String> = Vec::new();
    let mut visiting: Vec<String> = Vec::new();
    let mut visited: HashSet<String> = HashSet::new();

    // Reuse the same discovery logic by calling compile_bundle? No, we need per-module decl slices.
    let bundle_check = compile_bundle(entry_file, sources, deny_warnings);
    if bundle_check.code.is_none() {
        return ModulesCompileOutput {
            modules: None,
            diagnostics: bundle_check.diagnostics,
        };
    }

    let mut next_expr_id: usize = 1;

    // Re-parse in topological order (guaranteed error-free because bundle_check succeeded).
    fn collect_order(
        file: &str,
        sources: &HashMap<String, String>,
        parsed_modules: &mut HashMap<String, Program>,
        order: &mut Vec<String>,
        visiting: &mut Vec<String>,
        visited: &mut HashSet<String>,
        next_expr_id: &mut usize,
    ) {
        if visited.contains(file) {
            return;
        }
        visiting.push(file.to_string());
        let source_text = if let Some(std_src) = get_stdlib_module(file) {
            std_src.to_string()
        } else {
            sources[file].clone()
        };
        let lexed = lex(&source_text);
        let program = parse_with_next_id(lexed.tokens, file.starts_with("std/"), next_expr_id).unwrap();
        for imp in &program.imports {
            let target = resolve_module_specifier(file, &imp.source).unwrap();
            if !visited.contains(&target) {
                collect_order(&target, sources, parsed_modules, order, visiting, visited, next_expr_id);
            }
        }
        visiting.pop();
        visited.insert(file.to_string());
        parsed_modules.insert(file.to_string(), program);
        order.push(file.to_string());
    }

    collect_order(
        entry_file,
        sources,
        &mut parsed_modules,
        &mut order,
        &mut visiting,
        &mut visited,
        &mut next_expr_id,
    );

    let mut module_exports: HashMap<String, HashMap<String, String>> = HashMap::new();
    let mut module_internal_maps: HashMap<String, HashMap<String, String>> = HashMap::new();
    for (idx, file) in order.iter().enumerate() {
        let is_entry = file == entry_file;
        let program = &parsed_modules[file];
        let mut exports = HashMap::new();
        let mut internal_map = HashMap::new();
        for decl in &program.decls {
            let orig = decl.name().to_string();
            let mangled = if is_entry {
                orig.clone()
            } else {
                format!("__tied_m{idx}_{orig}")
            };
            internal_map.insert(orig.clone(), mangled.clone());
            let exported = match decl {
                Decl::Function(d) => d.exported,
                Decl::Extern(d) => d.exported,
                Decl::TypeAlias(d) => d.exported,
                Decl::Enum(d) => d.exported,
                Decl::Refinement(d) => d.exported,
            };
            if exported {
                exports.insert(orig, mangled);
            }
        }
        module_exports.insert(file.clone(), exports);
        module_internal_maps.insert(file.clone(), internal_map);
    }

    struct ModuleMeta {
        file: String,
        decl_count: usize,
        requires: Vec<String>,
        exports: Vec<String>,
        is_entry: bool,
    }

    let mut combined_decls: Vec<Decl> = Vec::new();
    let mut metas: Vec<ModuleMeta> = Vec::new();
    for file in &order {
        let mut program = parsed_modules.remove(file).unwrap();
        let mut rename_map = module_internal_maps[file].clone();
        let mut requires: Vec<String> = Vec::new();
        let mut by_target: HashMap<String, Vec<String>> = HashMap::new();
        let mut target_order: Vec<String> = Vec::new();

        for imp in &program.imports {
            let target = resolve_module_specifier(file, &imp.source).unwrap();
            let target_exports = &module_exports[&target];
            for item in &imp.names {
                let local_name = item.alias.as_ref().unwrap_or(&item.name).clone();
                if let Some(mangled) = target_exports.get(&item.name) {
                    rename_map.insert(local_name, mangled.clone());
                    let entry = by_target.entry(target.clone()).or_insert_with(|| {
                        target_order.push(target.clone());
                        Vec::new()
                    });
                    if !entry.contains(mangled) {
                        entry.push(mangled.clone());
                    }
                }
            }
        }
        for target in target_order {
            let names = &by_target[&target];
            let req_path = format!("./{}", module_js_name(&target));
            requires.push(format!("const {{ {} }} = require({:?});", names.join(", "), req_path));
        }
        let mut mod_exports: Vec<String> = Vec::new();
        for decl in &mut program.decls {
            let is_fn = matches!(decl, Decl::Function(_) | Decl::Extern(_));
            let exported = match decl {
                Decl::Function(d) => d.exported,
                Decl::Extern(d) => d.exported,
                Decl::TypeAlias(d) => d.exported,
                Decl::Enum(d) => d.exported,
                Decl::Refinement(d) => d.exported,
            };
            rename_decl(decl, &rename_map);
            if exported && is_fn {
                mod_exports.push(decl.name().to_string());
            }
        }
        metas.push(ModuleMeta {
            file: module_js_name(file),
            decl_count: program.decls.len(),
            requires,
            exports: mod_exports,
            is_entry: file == entry_file,
        });
        combined_decls.extend(program.decls);
    }

    let combined_program = Program {
        kind: "program",
        imports: Vec::new(),
        decls: combined_decls,
        span: Span { start: 0, end: 0 },
    };
    let checked = check_program(&combined_program);
    let mut emitted = Vec::new();
    let mut offset = 0usize;
    for meta in metas {
        let slice = combined_program.decls[offset..offset + meta.decl_count].to_vec();
        offset += meta.decl_count;
        let mod_prog = Program {
            kind: "program",
            imports: Vec::new(),
            decls: slice,
            span: Span { start: 0, end: 0 },
        };
        let code = generate_module(
            &mod_prog,
            &checked.types,
            &checked.variant_uses,
            &meta.requires,
            &meta.exports,
            meta.is_entry,
        );
        emitted.push(EmittedModule {
            file: meta.file,
            code,
        });
    }

    ModulesCompileOutput {
        modules: Some(emitted),
        diagnostics: bundle_check.diagnostics,
    }
}

fn rename_decl(decl: &mut Decl, map: &HashMap<String, String>) {
    match decl {
        Decl::Refinement(d) => {
            if let Some(m) = map.get(&d.name) {
                d.name = m.clone();
            }
            rename_type_expr(&mut d.base_type, map);
        }
        Decl::Function(f) => {
            if let Some(m) = map.get(&f.name) {
                f.name = m.clone();
            }
            for p in &mut f.params {
                rename_type_expr(&mut p.ty, map);
            }
            if let Some(rt) = &mut f.return_type {
                rename_type_expr(rt, map);
            }
            rename_block(&mut f.body, map);
        }
        Decl::Extern(e) => {
            if let Some(m) = map.get(&e.name) {
                e.name = m.clone();
            }
            for p in &mut e.params {
                rename_type_expr(&mut p.ty, map);
            }
            rename_type_expr(&mut e.return_type, map);
        }
        Decl::TypeAlias(t) => {
            if let Some(m) = map.get(&t.name) {
                t.name = m.clone();
            }
            for field in &mut t.fields {
                rename_type_expr(&mut field.ty, map);
            }
        }
        Decl::Enum(e) => {
            if let Some(m) = map.get(&e.name) {
                e.name = m.clone();
            }
            for v in &mut e.variants {
                for p in &mut v.payload {
                    rename_type_expr(p, map);
                }
            }
        }
    }
}

fn rename_type_expr(ty: &mut TypeExpr, map: &HashMap<String, String>) {
    match ty {
        TypeExpr::Named(n) => {
            if let Some(m) = map.get(&n.name) {
                n.name = m.clone();
            }
            for arg in &mut n.type_args {
                rename_type_expr(arg, map);
            }
        }
        TypeExpr::Array(a) => rename_type_expr(&mut a.element, map),
        TypeExpr::Function(f) => {
            for p in &mut f.params {
                rename_type_expr(p, map);
            }
            rename_type_expr(&mut f.return_type, map);
        }
    }
}

fn rename_block(block: &mut Block, map: &HashMap<String, String>) {
    for stmt in &mut block.statements {
        rename_stmt(stmt, map);
    }
}

fn rename_stmt(stmt: &mut Stmt, map: &HashMap<String, String>) {
    match stmt {
        Stmt::Var(v) => {
            if let Some(ta) = &mut v.type_annotation {
                rename_type_expr(ta, map);
            }
            rename_expr(&mut v.init, map);
        }
        Stmt::Return(r) => {
            if let Some(v) = &mut r.value {
                rename_expr(v, map);
            }
        }
        Stmt::If(i) => {
            rename_expr(&mut i.condition, map);
            rename_block(&mut i.then_branch, map);
            if let Some(eb) = &mut i.else_branch {
                match eb.as_mut() {
                    ElseBranch::Block(b) => rename_block(b, map),
                    ElseBranch::If(nested) => {
                        let mut s = Stmt::If(nested.clone());
                        rename_stmt(&mut s, map);
                        if let Stmt::If(updated) = s {
                            *nested = updated;
                        }
                    }
                }
            }
        }
        Stmt::While(w) => {
            rename_expr(&mut w.condition, map);
            rename_block(&mut w.body, map);
        }
        Stmt::For(f) => {
            if let Some(init) = &mut f.init {
                match init.as_mut() {
                    ForInit::Var(v) => {
                        if let Some(ta) = &mut v.type_annotation {
                            rename_type_expr(ta, map);
                        }
                        rename_expr(&mut v.init, map);
                    }
                    ForInit::Expr(e) => rename_expr(e, map),
                }
            }
            if let Some(cond) = &mut f.condition {
                rename_expr(cond, map);
            }
            if let Some(upd) = &mut f.update {
                rename_expr(upd, map);
            }
            rename_block(&mut f.body, map);
        }
        Stmt::ForOf(f) => {
            rename_expr(&mut f.iterable, map);
            rename_block(&mut f.body, map);
        }
        Stmt::Break(_) | Stmt::Continue(_) => {}
        Stmt::Block(b) => rename_block(&mut b.block, map),
        Stmt::Expr(e) => rename_expr(&mut e.expr, map),
        Stmt::Defer(d) => rename_block(&mut d.body, map),
    }
}

fn rename_expr(expr: &mut Expr, map: &HashMap<String, String>) {
    match expr {
        Expr::Number(_) | Expr::String(_) | Expr::Boolean(_) => {}
        Expr::Identifier(id) => {
            if let Some(m) = map.get(&id.name) {
                id.name = m.clone();
            }
        }
        Expr::Array(a) => {
            for e in &mut a.elements {
                rename_expr(e, map);
            }
        }
        Expr::Object(o) => {
            for f in &mut o.fields {
                rename_expr(&mut f.value, map);
            }
        }
        Expr::Unary(u) => rename_expr(&mut u.operand, map),
        Expr::Update(u) => rename_expr(&mut u.operand, map),
        Expr::Binary(b) => {
            rename_expr(&mut b.left, map);
            rename_expr(&mut b.right, map);
        }
        Expr::Conditional(c) => {
            rename_expr(&mut c.condition, map);
            rename_expr(&mut c.consequent, map);
            rename_expr(&mut c.alternate, map);
        }
        Expr::Assign(a) => {
            rename_expr(&mut a.target, map);
            rename_expr(&mut a.value, map);
        }
        Expr::Call(c) => {
            rename_expr(&mut c.callee, map);
            for ta in &mut c.type_args {
                rename_type_expr(ta, map);
            }
            for arg in &mut c.args {
                rename_expr(arg, map);
            }
        }
        Expr::Field(f) => rename_expr(&mut f.object, map),
        Expr::Index(i) => {
            rename_expr(&mut i.object, map);
            rename_expr(&mut i.index, map);
        }
        Expr::Match(m) => {
            rename_expr(&mut m.scrutinee, map);
            for arm in &mut m.arms {
                rename_pattern(&mut arm.pattern, map);
                if let Some(guard) = &mut arm.guard {
                    rename_expr(guard, map);
                }
                rename_expr(&mut arm.body, map);
            }
        }
        Expr::Arrow(a) => {
            for p in &mut a.params {
                rename_type_expr(&mut p.ty, map);
            }
            rename_type_expr(&mut a.return_type, map);
            rename_block(&mut a.body, map);
        }
        Expr::Template(t) => {
            for e in &mut t.expressions {
                rename_expr(e, map);
            }
        }
        Expr::Await(a) => {
            rename_expr(&mut a.expr, map);
        }
        Expr::Try(t) => {
            rename_expr(&mut t.expr, map);
        }
        Expr::Move(m) => {
            rename_expr(&mut m.expr, map);
        }
    }
}

fn rename_pattern(pattern: &mut Pattern, map: &HashMap<String, String>) {
    match pattern {
        Pattern::Variant(v) => {
            if let Some(mangled) = map.get(&v.enum_name) {
                v.enum_name = mangled.clone();
            }
            if let Some(patterns) = &mut v.patterns {
                for p in patterns {
                    rename_pattern(p, map);
                }
            }
        }
        Pattern::Object(o) => {
            for f in &mut o.fields {
                rename_pattern(&mut f.pattern, map);
            }
        }
        Pattern::Array(a) => {
            for el in &mut a.elements {
                rename_pattern(el, map);
            }
        }
        Pattern::Wildcard(_)
        | Pattern::Binding(_)
        | Pattern::Boolean(_)
        | Pattern::Number(_)
        | Pattern::String(_) => {}
    }
}
