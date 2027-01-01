pub mod ast;
pub mod c_codegen;
pub mod checker;
pub mod codegen;
pub mod compiler;
pub mod diagnostics;
pub mod incremental;
pub mod lexer;
pub mod modules;
pub mod parser;
pub mod stdlib;
pub mod types;
mod wtf8;

#[cfg(feature = "napi-binding")]
#[cfg_attr(test, allow(dead_code))]
mod napi_exports {
    use super::*;
    use napi_derive::napi;

    #[napi(js_name = "lexJson")]
    pub fn lex_json(source: String) -> String {
        let output = compiler::lex_source(&source);
        let json = serde_json::to_string(&output).expect("failed to serialize lex result");
        wtf8::escape_marks_for_json(&json)
    }

    #[napi(js_name = "parseTokensJson")]
    pub fn parse_tokens_json(tokens_json: String) -> String {
        let normalized_tokens = wtf8::decode_json_surrogates(&tokens_json);
        let tokens: Vec<lexer::Token> = match serde_json::from_str(&normalized_tokens) {
            Ok(tokens) => tokens,
            Err(error) => {
                return serde_json::json!({
                    "ok": false,
                    "diagnostic": {
                        "code": "E0000",
                        "severity": "error",
                        "message": format!("failed to decode tokens: {error}"),
                        "span": { "start": 0, "end": 0 }
                    }
                })
                .to_string();
            }
        };
        let output = compiler::parse_tokens(tokens);
        let json = serde_json::to_string(&output).expect("failed to serialize parse result");
        wtf8::escape_marks_for_json(&json)
    }

    #[napi(js_name = "compileJson")]
    pub fn compile_json(source: String, deny_warnings: bool) -> String {
        let output = compiler::compile_source(&source, deny_warnings);
        let json = serde_json::to_string(&output).expect("failed to serialize compile result");
        wtf8::escape_marks_for_json(&json)
    }

    #[napi(js_name = "analyzeJson")]
    pub fn analyze_json(source: String) -> String {
        let output = compiler::analyze_source(&source);
        let json = serde_json::to_string(&output).expect("failed to serialize analysis result");
        wtf8::escape_marks_for_json(&json)
    }

    #[napi(js_name = "compileBundleJson")]
    pub fn compile_bundle_json(entry_file: String, modules_json: String, deny_warnings: bool) -> String {
        let sources: std::collections::HashMap<String, String> =
            match serde_json::from_str(&modules_json) {
                Ok(m) => m,
                Err(error) => {
                    return serde_json::json!({
                        "code": null,
                        "diagnostics": [{
                            "file": entry_file,
                            "code": "E0000",
                            "severity": "error",
                            "message": format!("failed to decode modules: {error}"),
                            "span": { "start": 0, "end": 0 }
                        }]
                    })
                    .to_string();
                }
            };
        let output = modules::compile_bundle(&entry_file, &sources, deny_warnings);
        let json = serde_json::to_string(&output).expect("failed to serialize bundle compile result");
        wtf8::escape_marks_for_json(&json)
    }

    #[napi(js_name = "compileModulesJson")]
    pub fn compile_modules_json(entry_file: String, modules_json: String, deny_warnings: bool) -> String {
        let sources: std::collections::HashMap<String, String> =
            match serde_json::from_str(&modules_json) {
                Ok(m) => m,
                Err(error) => {
                    return serde_json::json!({
                        "modules": null,
                        "diagnostics": [{
                            "file": entry_file,
                            "code": "E0000",
                            "severity": "error",
                            "message": format!("failed to decode modules: {error}"),
                            "span": { "start": 0, "end": 0 }
                        }]
                    })
                    .to_string();
                }
            };
        let output = modules::compile_modules(&entry_file, &sources, deny_warnings);
        let json = serde_json::to_string(&output).expect("failed to serialize modules compile result");
        wtf8::escape_marks_for_json(&json)
    }

    #[napi(js_name = "compileToCJson")]
    pub fn compile_to_c_json(source: String, deny_warnings: bool) -> String {
        let output = compiler::compile_source_to_c(&source, deny_warnings);
        let json = serde_json::to_string(&output).expect("failed to serialize C compile result");
        wtf8::escape_marks_for_json(&json)
    }

    #[napi(js_name = "compileBundleToCJson")]
    pub fn compile_bundle_to_c_json(entry_file: String, modules_json: String, deny_warnings: bool) -> String {
        let sources: std::collections::HashMap<String, String> =
            match serde_json::from_str(&modules_json) {
                Ok(m) => m,
                Err(error) => {
                    return serde_json::json!({
                        "code": null,
                        "diagnostics": [{
                            "file": entry_file,
                            "code": "E0000",
                            "severity": "error",
                            "message": format!("failed to decode modules: {error}"),
                            "span": { "start": 0, "end": 0 }
                        }]
                    })
                    .to_string();
                }
            };
        let output = modules::compile_bundle_to_c(&entry_file, &sources, deny_warnings);
        let json = serde_json::to_string(&output).expect("failed to serialize bundle C compile result");
        wtf8::escape_marks_for_json(&json)
    }
}

#[cfg(test)]
mod tests {
    use super::compiler::{compile_source, lex_source, parse_tokens};

    fn compile(source: &str) -> serde_json::Value {
        serde_json::to_value(compile_source(source, false)).unwrap()
    }

    #[test]
    fn lexes_javascript_syntax_and_literals() {
        let output = lex_source("const x = 0xff; console.log(\"hi\");");
        assert!(output.diagnostics.is_empty());
        assert_eq!(output.tokens[0].kind, crate::lexer::TokenKind::Const);
        assert_eq!(output.tokens[3].value, Some(crate::lexer::TokenValue::Number(255.0)));
        // console . log ( "hi" ) ;
        assert_eq!(output.tokens[5].kind, crate::lexer::TokenKind::Identifier);
        assert_eq!(output.tokens[5].text, "console");
        assert_eq!(output.tokens[7].kind, crate::lexer::TokenKind::Identifier);
        assert_eq!(output.tokens[7].text, "log");
        assert_eq!(
            output.tokens[9].value,
            Some(crate::lexer::TokenValue::String("hi".to_string()))
        );
    }

    #[test]
    fn reports_lexical_diagnostics_without_stopping() {
        let output = lex_source("let a = 01; let b = \"unterminated");
        let codes: Vec<String> = output.diagnostics.iter().map(|d| d.code.clone()).collect();
        assert_eq!(codes, vec!["E0005", "E0002"]);
    }

    #[test]
    fn parses_ast_and_roundtrips_through_json() {
        let lexed = lex_source("function main(): void { console.log(1); }");
        assert!(lexed.diagnostics.is_empty());
        let parsed = parse_tokens(lexed.tokens);
        assert!(parsed.ok);
        let program = parsed.program.expect("program");
        let json = serde_json::to_value(&program).unwrap();
        assert_eq!(json["kind"], "program");
        assert_eq!(json["decls"][0]["kind"], "function");
        assert_eq!(json["decls"][0]["name"], "main");
        assert_eq!(json["decls"][0]["body"]["statements"][0]["kind"], "exprStmt");
    }

    #[test]
    fn reports_parse_errors_as_diagnostics() {
        let lexed = lex_source("function main(): void { console.log(1 == 1); }");
        let parsed = parse_tokens(lexed.tokens);
        assert!(!parsed.ok);
        let diagnostic = parsed.diagnostic.expect("diagnostic");
        assert_eq!(diagnostic.code, "E0100");
        assert!(diagnostic.message.contains("loose equality"));
    }

    #[test]
    fn compiles_generic_programs_to_javascript() {
        let value = compile(
            "enum Option<T> { Some(T), None }\n\
             function first<T>(value: T): Option<T> { return Option.Some(value); }\n\
             function main(): void { const found: Option<number> = first(1); match (found) { Option.Some(x) => console.log(x), Option.None => console.log(0) }; }",
        );
        assert!(value["diagnostics"].as_array().unwrap().is_empty());
        let code = value["code"].as_str().unwrap();
        assert!(code.contains("\"use strict\";"));
        assert!(code.contains("function first(value)"));
        assert!(code.contains("{ tag: \"Option.Some\", values: ["));
        assert!(code.contains("main();"));
        assert!(value["program"].is_object());
    }

    #[test]
    fn reports_checker_errors_and_sorts_diagnostics() {
        let value = compile(
            "function main(): void {\n  const x = 1;\n  x = 2;\n  let y = true && 1;\n}",
        );
        let diagnostics = value["diagnostics"].as_array().unwrap();
        let codes: Vec<&str> = diagnostics
            .iter()
            .map(|diagnostic| diagnostic["code"].as_str().unwrap())
            .collect();
        assert_eq!(codes, vec!["E0203", "W0301", "W0302", "E0209"]);
        assert!(value["code"].is_null());
    }

    #[test]
    fn deny_warnings_suppresses_code_generation() {
        let source = "function main(): void { let x = 1; console.log(x); }";
        let allowed = compile_source(source, false);
        assert!(allowed.code.is_some());
        assert_eq!(allowed.diagnostics.len(), 1);
        assert_eq!(allowed.diagnostics[0].code, "W0302");

        let denied = compile_source(source, true);
        assert!(denied.code.is_none());
        assert_eq!(denied.diagnostics.len(), 1);
    }

    #[test]
    fn lowers_bounds_checked_updates_and_c_style_loops() {
        let value = compile(
            "enum E { A }\n\
             function main(): void {\n  let xs: number[] = [1, 2];\n  xs[0]++;\n  const e: E = E.A;\n  for (let i = 0; i < 2; i = match (e) { E.A => i + 1 }) { continue; }\n}",
        );
        let code = value["code"].as_str().unwrap();
        assert!(code.contains("function __tiedIndex(array, index)"));
        assert!(code.contains("function __tiedSet(array, index, value)"));
        assert!(code.contains("__tiedSet(__tied_0, __tied_1,"));
        assert!(code.contains("while (true) {"));
        assert!(code.contains("break __tied_"));
        assert!(!code.contains("continue;"));
    }
}
