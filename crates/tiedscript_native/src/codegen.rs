use crate::types::IntKind;
use crate::ast::*;
use crate::checker::VariantUse;
use crate::types::Type;
use std::collections::HashMap;

fn quote_string(value: &str) -> String {
    let serialized = serde_json::to_string(value).unwrap_or_else(|_| "\"\"".to_string());
    crate::wtf8::escape_marks_for_json(&serialized)
}

fn js_number_string(value: f64) -> String {
    if value == 0.0 {
        return "0".to_string();
    }
    if value.is_nan() {
        return "NaN".to_string();
    }
    if value.is_infinite() {
        return if value > 0.0 {
            "Infinity".to_string()
        } else {
            "-Infinity".to_string()
        };
    }
    let serialized = serde_json::to_string(&value).unwrap_or_else(|_| format!("{value}"));
    if let Some(stripped) = serialized.strip_suffix(".0") {
        return stripped.to_string();
    }
    // serde_json uses e+21 / e-7 notation; JS switches to exponential below 1e-6
    if let Some(index) = serialized.find('e') {
        let mantissa = &serialized[..index];
        let exponent = &serialized[index + 1..];
        let exp_value: i32 = exponent.parse().unwrap_or(0);
        if exp_value >= -6 && exp_value < 21 {
            let negative = mantissa.starts_with('-');
            let digits: String = mantissa
                .trim_start_matches('-')
                .chars()
                .filter(|c| *c != '.')
                .collect();
            let decimal_pos = mantissa
                .trim_start_matches('-')
                .find('.')
                .map(|idx| idx as i32)
                .unwrap_or(mantissa.trim_start_matches('-').len() as i32);
            let new_pos = decimal_pos + exp_value;
            let mut result = String::new();
            if negative {
                result.push('-');
            }
            if new_pos <= 0 {
                result.push_str("0.");
                for _ in 0..(-new_pos) {
                    result.push('0');
                }
                result.push_str(&digits);
            } else if new_pos as usize >= digits.len() {
                result.push_str(&digits);
                for _ in 0..(new_pos as usize - digits.len()) {
                    result.push('0');
                }
            } else {
                result.push_str(&digits[..new_pos as usize]);
                result.push('.');
                result.push_str(&digits[new_pos as usize..]);
            }
            return result;
        }
        return format!(
            "{}e{}{}",
            mantissa,
            if exp_value >= 0 { "+" } else { "-" },
            exp_value.abs()
        );
    }
    serialized
}

fn is_value_type(ty: &Type) -> bool {
    !matches!(ty, Type::Void | Type::Never)
}

fn describe_variant(use_: &VariantUse) -> String {
    format!("{}.{}", use_.enum_name, use_.variant_name)
}

enum LoopContext {
    Native,
    Label(String),
}

enum PreparedLValue {
    Ref(String),
    Index { array: String, index: String },
}

pub struct CodeGenerator<'a> {
    types: &'a HashMap<usize, Type>,
    variant_uses: &'a HashMap<usize, VariantUse>,
    lines: Vec<String>,
    line_spans: Vec<Option<usize>>,
    current_span: Option<usize>,
    loop_stack: Vec<LoopContext>,
    indent_level: usize,
    temp_counter: usize,
    needs_panic_helper: bool,
    needs_index_helper: bool,
    needs_set_helper: bool,
    needs_clone_helper: bool,
    needs_args_helper: bool,
    needs_read_file_helper: bool,
    needs_write_file_helper: bool,
    needs_file_exists_helper: bool,
    needs_get_env_helper: bool,
    needs_stdlib_v2_helpers: bool,
    needs_extern_helper: bool,
    needs_extern_schema: bool,
    type_aliases: HashMap<String, TypeAliasDecl>,
}

impl<'a> CodeGenerator<'a> {
    pub fn new(
        types: &'a HashMap<usize, Type>,
        variant_uses: &'a HashMap<usize, VariantUse>,
    ) -> Self {
        CodeGenerator {
            types,
            variant_uses,
            lines: Vec::new(),
            line_spans: Vec::new(),
            current_span: None,
            loop_stack: Vec::new(),
            indent_level: 0,
            temp_counter: 0,
            needs_panic_helper: false,
            needs_index_helper: false,
            needs_set_helper: false,
            needs_clone_helper: false,
            needs_args_helper: false,
            needs_read_file_helper: false,
            needs_write_file_helper: false,
            needs_file_exists_helper: false,
            needs_get_env_helper: false,
            needs_stdlib_v2_helpers: false,
            needs_extern_helper: false,
            needs_extern_schema: false,
            type_aliases: HashMap::new(),
        }
    }

    pub fn generate(self, program: &Program) -> String {
        self.generate_with_mappings(program).0
    }

    pub fn generate_with_mappings(mut self, program: &Program) -> (String, Vec<(usize, usize)>) {
        for decl in &program.decls {
            if let Decl::TypeAlias(alias) = decl {
                self.type_aliases.insert(alias.name.clone(), alias.clone());
            }
        }
        let mut emitted_function = false;
        for decl in &program.decls {
            match decl {
                Decl::Function(decl) => {
                    if emitted_function {
                        self.lines.push(String::new());
                        self.line_spans.push(None);
                    }
                    self.emit_function(decl);
                    emitted_function = true;
                }
                Decl::Extern(ext) => {
                    if emitted_function {
                        self.lines.push(String::new());
                        self.line_spans.push(None);
                    }
                    self.emit_extern(ext);
                    emitted_function = true;
                }
                _ => {}
            }
        }

        let body = self.lines.join("\n");
        let helpers = self.build_helpers();
        let mut inner_sections: Vec<String> = Vec::new();
        if !helpers.is_empty() {
            inner_sections.push(helpers.clone());
        }
        let body_start_in_inner = if helpers.is_empty() {
            0
        } else {
            helpers.split('\n').count() + 1
        };
        if !body.is_empty() {
            inner_sections.push(body);
        }
        inner_sections.push("main();".to_string());
        let inner = inner_sections.join("\n\n");
        let indented = inner
            .split('\n')
            .map(|line| {
                if !line.is_empty() {
                    format!("  {line}")
                } else {
                    line.to_string()
                }
            })
            .collect::<Vec<_>>()
            .join("\n");
        // Header is: "// Generated by TiedScript.\n\n\"use strict\";\n\n(() => {\n" (5 lines).
        let base_line = 5 + body_start_in_inner;
        let mut mappings = Vec::new();
        for (i, span_opt) in self.line_spans.iter().enumerate() {
            if let Some(byte_offset) = span_opt {
                mappings.push((base_line + i, *byte_offset));
            }
        }
        let code = format!("// Generated by TiedScript.\n\n\"use strict\";\n\n(() => {{\n{indented}\n}})();\n");
        (code, mappings)
    }

    pub fn generate_module(
        mut self,
        program: &Program,
        requires: &[String],
        exports: &[String],
        is_entry: bool,
    ) -> String {
        for decl in &program.decls {
            if let Decl::TypeAlias(alias) = decl {
                self.type_aliases.insert(alias.name.clone(), alias.clone());
            }
        }
        let mut emitted_function = false;
        for decl in &program.decls {
            match decl {
                Decl::Function(decl) => {
                    if emitted_function {
                        self.lines.push(String::new());
                        self.line_spans.push(None);
                    }
                    self.emit_function(decl);
                    emitted_function = true;
                }
                Decl::Extern(ext) => {
                    if emitted_function {
                        self.lines.push(String::new());
                        self.line_spans.push(None);
                    }
                    self.emit_extern(ext);
                    emitted_function = true;
                }
                _ => {}
            }
        }

        let body = self.lines.join("\n");
        let helpers = self.build_helpers();
        let mut sections: Vec<String> = vec![
            "// Generated by TiedScript.".to_string(),
            "\"use strict\";".to_string(),
        ];
        if !requires.is_empty() {
            sections.push(requires.join("\n"));
        }
        if !helpers.is_empty() {
            sections.push(helpers);
        }
        if !body.is_empty() {
            sections.push(body);
        }
        if !exports.is_empty() {
            sections.push(format!("module.exports = {{ {} }};", exports.join(", ")));
        }
        if is_entry {
            sections.push("main();".to_string());
        }
        format!("{}\n", sections.join("\n\n"))
    }

    fn build_helpers(&self) -> String {
        let mut helpers: Vec<String> = Vec::new();
        if self.needs_panic_helper {
            helpers.push(
                [
                    "function __tiedPanic(message) {",
                    "  throw new globalThis.Error(message);",
                    "}",
                ]
                .join("\n"),
            );
        }
        if self.needs_index_helper {
            helpers.push(
                [
                    "function __tiedIndex(array, index) {",
                    "  if (!globalThis.Number.isInteger(index) || index < 0 || index >= array.length) {",
                    "    throw new globalThis.RangeError(`TiedScript index out of bounds: ${index} (length ${array.length})`);",
                    "  }",
                    "  return array[index];",
                    "}",
                ]
                .join("\n"),
            );
        }
        if self.needs_set_helper {
            helpers.push(
                [
                    "function __tiedSet(array, index, value) {",
                    "  if (!globalThis.Number.isInteger(index) || index < 0 || index >= array.length) {",
                    "    throw new globalThis.RangeError(`TiedScript index out of bounds: ${index} (length ${array.length})`);",
                    "  }",
                    "  array[index] = value;",
                    "}",
                ]
                .join("\n"),
            );
        }
        if self.needs_clone_helper {
            helpers.push(
                [
                    "function __tiedClone(value) {",
                    "  if (globalThis.Array.isArray(value)) {",
                    "    return value.map(__tiedClone);",
                    "  }",
                    "  if (value !== null && typeof value === 'object') {",
                    "    if (typeof value.then === 'function') {",
                    "      return value;",
                    "    }",
                    "    const copy = {};",
                    "    for (const key of globalThis.Object.keys(value)) {",
                    "      copy[key] = __tiedClone(value[key]);",
                    "    }",
                    "    return copy;",
                    "  }",
                    "  return value;",
                    "}",
                ]
                .join("\n"),
            );
        }
        if self.needs_args_helper {
            helpers.push(
                [
                    "function __tiedArgs() {",
                    "  return (typeof process !== 'undefined' && globalThis.Array.isArray(process.argv))",
                    "    ? process.argv.slice(2)",
                    "    : [];",
                    "}",
                ]
                .join("\n"),
            );
        }
        if self.needs_read_file_helper {
            helpers.push(
                [
                    "function __tiedReadFile(path, onOk, onErr) {",
                    "  try {",
                    "    const fs = (typeof process !== 'undefined' && typeof process.getBuiltinModule === 'function')",
                    "      ? process.getBuiltinModule('node:fs')",
                    "      : (typeof require === 'function' ? require('node:fs') : null);",
                    "    if (!fs) {",
                    "      return onErr('file I/O is not available in this runtime');",
                    "    }",
                    "    return onOk(fs.readFileSync(path, 'utf8'));",
                    "  } catch (err) {",
                    "    return onErr(err && err.message ? String(err.message) : String(err));",
                    "  }",
                    "}",
                ]
                .join("\n"),
            );
        }
        if self.needs_write_file_helper {
            helpers.push(
                [
                    "function __tiedWriteFile(path, content, onOk, onErr) {",
                    "  try {",
                    "    const fs = (typeof process !== 'undefined' && typeof process.getBuiltinModule === 'function')",
                    "      ? process.getBuiltinModule('node:fs')",
                    "      : (typeof require === 'function' ? require('node:fs') : null);",
                    "    if (!fs) {",
                    "      return onErr('file I/O is not available in this runtime');",
                    "    }",
                    "    fs.writeFileSync(path, content, 'utf8');",
                    "    return onOk(true);",
                    "  } catch (err) {",
                    "    return onErr(err && err.message ? String(err.message) : String(err));",
                    "  }",
                    "}",
                ]
                .join("\n"),
            );
        }
        if self.needs_file_exists_helper {
            helpers.push(
                [
                    "function __tiedFileExists(path) {",
                    "  try {",
                    "    const fs = (typeof process !== 'undefined' && typeof process.getBuiltinModule === 'function')",
                    "      ? process.getBuiltinModule('node:fs')",
                    "      : (typeof require === 'function' ? require('node:fs') : null);",
                    "    if (!fs) return false;",
                    "    return Boolean(fs.existsSync(path));",
                    "  } catch (_) {",
                    "    return false;",
                    "  }",
                    "}",
                ]
                .join("\n"),
            );
        }
        if self.needs_get_env_helper {
            helpers.push(
                [
                    "function __tiedGetEnv(name, onSome, onNone) {",
                    "  if (typeof process === 'undefined' || !process.env) return onNone();",
                    "  const val = process.env[name];",
                    "  return typeof val === 'string' ? onSome(val) : onNone();",
                    "}",
                ]
                .join("\n"),
            );
        }
        if self.needs_stdlib_v2_helpers {
            helpers.push(
                [
                    "function __tiedSleepMs(ms) {",
                    "  return new globalThis.Promise((resolve) => setTimeout(resolve, ms > 0 ? ms : 0));",
                    "}",
                    "function __tiedStrTrim(s) { return s.trim(); }",
                    "function __tiedStrStartsWith(s, p) { return s.startsWith(p); }",
                    "function __tiedStrEndsWith(s, p) { return s.endsWith(p); }",
                    "function __tiedStrToUpper(s) { return s.toUpperCase(); }",
                    "function __tiedStrToLower(s) { return s.toLowerCase(); }",
                    "function __tiedStrLen(s) { return globalThis.Array.from(s).length; }",
                    "function __tiedStrSplit(s, sep) { return sep === '' ? globalThis.Array.from(s) : s.split(sep); }",
                    "function __tiedStrIndexOf(s, needle) {",
                    "  if (needle === '') return 0;",
                    "  const byteIdx = s.indexOf(needle);",
                    "  return byteIdx < 0 ? -1 : globalThis.Array.from(s.slice(0, byteIdx)).length;",
                    "}",
                    "function __tiedStrReplace(s, target, repl) {",
                    "  if (target === '') return repl + s;",
                    "  const idx = s.indexOf(target);",
                    "  return idx < 0 ? s : s.slice(0, idx) + repl + s.slice(idx + target.length);",
                    "}",
                    "function __tiedStrSlice(s, start, end) {",
                    "  const chars = globalThis.Array.from(s);",
                    "  const st = start < 0 ? 0 : (start > chars.length ? chars.length : start);",
                    "  const en = end < st ? st : (end > chars.length ? chars.length : end);",
                    "  return chars.slice(st, en).join('');",
                    "}",
                    "function __tiedJsonQuoteStr(s) { return globalThis.JSON.stringify(s); }",
                    "function __tiedJsonParseNum(s, onOk, onErr) {",
                    "  const t = s.trim();",
                    "  if (t.length === 0) return onErr('invalid number');",
                    "  const n = globalThis.Number(t);",
                    "  if (!globalThis.Number.isFinite(n)) return onErr('invalid number');",
                    "  return onOk(n);",
                    "}",
                    "function __tiedArrAppend(arr, item) { return [...arr, item]; }",
                    "function __tiedArrSlice(arr, start, end) {",
                    "  const s = start < 0 ? 0 : start;",
                    "  const e = end < s ? s : end;",
                    "  return arr.slice(s, e);",
                    "}",
                    "function __tiedArrMap(arr, fn) { return arr.map((item) => fn(item)); }",
                    "function __tiedArrFilter(arr, pred) { return arr.filter((item) => pred(item)); }",
                    "function __tiedPromiseAll(tasks) { return globalThis.Promise.all(tasks); }",
                    "function __tiedPromiseRace(tasks) { return globalThis.Promise.race(tasks); }",
                    "function __tiedRemoveFile(path, onOk, onErr) {",
                    "  try {",
                    "    const fs = (typeof process !== 'undefined' && typeof process.getBuiltinModule === 'function')",
                    "      ? process.getBuiltinModule('node:fs')",
                    "      : (typeof require === 'function' ? require('node:fs') : null);",
                    "    if (!fs) return onErr('file I/O is not available in this runtime');",
                    "    fs.unlinkSync(path);",
                    "    return onOk(true);",
                    "  } catch (err) {",
                    "    return onErr(err && err.message ? String(err.message) : String(err));",
                    "  }",
                    "}",
                ]
                .join("\n"),
            );
        }
        if self.needs_extern_schema {
            helpers.push(
                [
                    "function __tiedCheckSchema(value, schema, path) {",
                    "  if (schema === 'number' || schema === 'string' || schema === 'boolean') {",
                    "    if (typeof value !== schema) {",
                    "      throw new globalThis.Error(`${path}: expected ${schema}, got ${typeof value}`);",
                    "    }",
                    "    return;",
                    "  }",
                    "  if (schema.kind === 'array') {",
                    "    if (!globalThis.Array.isArray(value)) {",
                    "      throw new globalThis.Error(`${path}: expected array`);",
                    "    }",
                    "    for (let i = 0; i < value.length; i++) {",
                    "      __tiedCheckSchema(value[i], schema.elem, `${path}[${i}]`);",
                    "    }",
                    "    return;",
                    "  }",
                    "  if (schema.kind === 'object') {",
                    "    if (typeof value !== 'object' || value === null || globalThis.Array.isArray(value)) {",
                    "      throw new globalThis.Error(`${path}: expected object`);",
                    "    }",
                    "    for (const field of schema.fields) {",
                    "      const key = field[0];",
                    "      const fieldSchema = field[1];",
                    "      const optional = field[2];",
                    "      const hasKey = globalThis.Object.prototype.hasOwnProperty.call(value, key) && value[key] !== undefined;",
                    "      if (!hasKey) {",
                    "        if (!optional) {",
                    "          throw new globalThis.Error(`${path}.${key}: missing required field`);",
                    "        }",
                    "        continue;",
                    "      }",
                    "      __tiedCheckSchema(value[key], fieldSchema, `${path}.${key}`);",
                    "    }",
                    "  }",
                    "}",
                ]
                .join("\n"),
            );
        }
        if self.needs_extern_helper {
            helpers.push(
                [
                    "function __tiedExtern(name, fn, schema) {",
                    "  let result;",
                    "  try {",
                    "    result = fn();",
                    "  } catch (err) {",
                    "    const msg = err && err.message ? String(err.message) : String(err);",
                    "    throw new globalThis.Error(`TiedScript extern \\`${name}\\` threw: ${msg}`);",
                    "  }",
                    "  if (schema !== undefined) {",
                    "    __tiedCheckSchema(result, schema, `TiedScript extern \\`${name}\\` return value`);",
                    "  }",
                    "  return result;",
                    "}",
                ]
                .join("\n"),
            );
        }
        helpers.join("\n\n")
    }

    fn fresh(&mut self) -> String {
        let name = format!("__tied_{}", self.temp_counter);
        self.temp_counter += 1;
        name
    }

    fn emit(&mut self, line: &str) {
        self.lines
            .push(format!("{}{}", "  ".repeat(self.indent_level), line));
        self.line_spans.push(self.current_span);
    }

    fn type_of(&self, expr: &Expr) -> Type {
        match self.types.get(&expr.id()) {
            Some(ty) => ty.clone(),
            None => panic!(
                "Internal compiler error: missing type for `{}` expression",
                expr.kind_name()
            ),
        }
    }

    fn schema_js_for_type(&self, ty: &TypeExpr, depth: usize) -> Option<String> {
        if depth > 8 {
            return None;
        }
        match ty {
            TypeExpr::Named(named) => match named.name.as_str() {
                "number" => Some("'number'".to_string()),
                "string" => Some("'string'".to_string()),
                "boolean" => Some("'boolean'".to_string()),
                "void" => None,
                other => {
                    let alias = self.type_aliases.get(other)?;
                    if !alias.type_params.is_empty() || !named.type_args.is_empty() {
                        return None;
                    }
                    let mut fields = Vec::new();
                    for field in &alias.fields {
                        let field_schema = self.schema_js_for_type(&field.ty, depth + 1)?;
                        fields.push(format!(
                            "[{}, {}, {}]",
                            quote_string(&field.name),
                            field_schema,
                            if field.optional { "true" } else { "false" }
                        ));
                    }
                    Some(format!("{{ kind: 'object', fields: [{}] }}", fields.join(", ")))
                }
            },
            TypeExpr::Array(arr) => {
                let elem = self.schema_js_for_type(&arr.element, depth + 1)?;
                Some(format!("{{ kind: 'array', elem: {elem} }}"))
            }
            TypeExpr::Function(_) => None,
        }
    }

    fn emit_extern(&mut self, decl: &ExternFunctionDecl) {
        self.needs_extern_helper = true;
        let saved = self.current_span;
        self.current_span = Some(decl.span.start);
        let param_names: Vec<String> = (0..decl.params.len())
            .map(|i| format!("__tied_p{i}"))
            .collect();
        let params_js = param_names.join(", ");
        let schema_js = self.schema_js_for_type(&decl.return_type, 0);
        if schema_js.is_some() {
            self.needs_extern_schema = true;
        }
        self.emit(&format!("function {}({params_js}) {{", decl.name));
        self.indent_level += 1;
        if let Some(schema) = schema_js {
            self.emit(&format!(
                "return __tiedExtern({}, () => {}({params_js}), {schema});",
                quote_string(&decl.name),
                decl.js_name
            ));
        } else {
            self.emit(&format!(
                "return __tiedExtern({}, () => {}({params_js}));",
                quote_string(&decl.name),
                decl.js_name
            ));
        }
        self.indent_level -= 1;
        self.emit("}");
        self.current_span = saved;
    }

    fn emit_function(&mut self, decl: &FunctionDecl) {
        let saved = self.current_span;
        self.current_span = Some(decl.span.start);
        let mut param_names = Vec::new();
        for (i, param) in decl.params.iter().enumerate() {
            if param.pattern.is_some() {
                param_names.push(format!("__tied_p{i}"));
            } else {
                param_names.push(param.name.clone());
            }
        }
        let prefix = if decl.is_async { "async " } else { "" };
        self.emit(&format!("{prefix}function {}({}) {{", decl.name, param_names.join(", ")));
        self.indent_level += 1;
        for (i, param) in decl.params.iter().enumerate() {
            if let Some(pattern) = &param.pattern {
                self.emit_binding_pattern(pattern, &format!("__tied_p{i}"), "const", None);
            }
        }
        self.lower_block_statements(&decl.body);
        self.indent_level -= 1;
        self.emit("}");
        self.current_span = saved;
    }

    fn emit_binding_pattern(
        &mut self,
        pattern: &BindingPattern,
        source_js: &str,
        keyword: &str,
        ty: Option<&Type>,
    ) {
        match pattern {
            BindingPattern::Identifier(id) => {
                let needs_clone = match ty {
                    Some(t) => matches!(t, Type::Object { .. } | Type::Array(_)),
                    None => true,
                };
                if needs_clone {
                    self.needs_clone_helper = true;
                    self.emit(&format!("{keyword} {} = __tiedClone({source_js});", id.name));
                } else {
                    self.emit(&format!("{keyword} {} = {source_js};", id.name));
                }
            }
            BindingPattern::Object(obj) => {
                for field in &obj.fields {
                    let sub = self.fresh();
                    let field_ty = ty.and_then(|t| match t {
                        Type::Object { fields, .. } => {
                            fields.iter().find(|f| f.name == field.name).map(|f| &f.ty)
                        }
                        _ => None,
                    });
                    self.emit(&format!("const {sub} = {source_js}.{};", field.name));
                    self.emit_binding_pattern(&field.pattern, &sub, keyword, field_ty);
                }
            }
            BindingPattern::Array(arr) => {
                let elem_ty = ty.and_then(|t| match t {
                    Type::Array(e) => Some(e.as_ref()),
                    _ => None,
                });
                for (i, elem) in arr.elements.iter().enumerate() {
                    let sub = self.fresh();
                    self.needs_index_helper = true;
                    self.emit(&format!("const {sub} = __tiedIndex({source_js}, {i});"));
                    self.emit_binding_pattern(elem, &sub, keyword, elem_ty);
                }
            }
        }
    }

    fn lower_block_statements(&mut self, block: &Block) {
        self.lower_stmt_slice(&block.statements);
    }

    fn lower_stmt_slice(&mut self, stmts: &[Stmt]) {
        for (idx, stmt) in stmts.iter().enumerate() {
            if let Stmt::Defer(defer_stmt) = stmt {
                self.emit("try {");
                self.indent_level += 1;
                self.lower_stmt_slice(&stmts[idx + 1..]);
                self.indent_level -= 1;
                self.emit("} finally {");
                self.indent_level += 1;
                self.lower_block_statements(&defer_stmt.body);
                self.indent_level -= 1;
                self.emit("}");
                return;
            }
            self.lower_stmt(stmt);
        }
    }

    fn lower_stmt(&mut self, stmt: &Stmt) {
        let saved = self.current_span;
        self.current_span = Some(stmt.span().start);
        match stmt {
            Stmt::Var(stmt) => self.lower_var_decl(stmt),
            Stmt::Return(stmt) => self.lower_return(stmt),
            Stmt::If(stmt) => self.lower_if(stmt),
            Stmt::While(stmt) => self.lower_while(stmt),
            Stmt::For(stmt) => self.lower_for(stmt),
            Stmt::ForOf(stmt) => self.lower_for_of(stmt),
            Stmt::Break(_) => self.emit("break;"),
            Stmt::Defer(_) => {}
            Stmt::Continue(_) => self.lower_continue(),
            Stmt::Block(stmt) => {
                self.emit("{");
                self.indent_level += 1;
                self.lower_block_statements(&stmt.block);
                self.indent_level -= 1;
                self.emit("}");
            }
            Stmt::Expr(stmt) => {
                let ty = self.type_of(&stmt.expr);
                self.lower_expr(&stmt.expr, None, &ty);
            }
        }
        self.current_span = saved;
    }

    fn needs_value_clone(expr: &Expr, ty: &Type) -> bool {
        matches!(ty, Type::Object { .. } | Type::Array(_))
            && !matches!(expr, Expr::Object(_) | Expr::Array(_))
    }

    fn lower_var_decl(&mut self, stmt: &VarDeclStmt) {
        let init_type = self.type_of(&stmt.init);
        let keyword = stmt.decl_kind.text();
        if let Some(pattern) = &stmt.pattern {
            let temp = self.materialize(&stmt.init);
            self.emit_binding_pattern(pattern, &temp, keyword, Some(&init_type));
            return;
        }
        let clone_val = Self::needs_value_clone(&stmt.init, &init_type);
        if self.can_inline(&stmt.init) && !matches!(init_type, Type::Never) {
            let js = self.inline_js(&stmt.init);
            if clone_val {
                self.needs_clone_helper = true;
                self.emit(&format!("{keyword} {} = __tiedClone({js});", stmt.name));
            } else {
                self.emit(&format!("{keyword} {} = {js};", stmt.name));
            }
            return;
        }
        let temp = self.fresh();
        self.emit(&format!("let {temp};"));
        self.lower_expr(&stmt.init, Some(temp.clone()), &init_type);
        if clone_val {
            self.needs_clone_helper = true;
            self.emit(&format!("{keyword} {} = __tiedClone({temp});", stmt.name));
        } else {
            self.emit(&format!("{keyword} {} = {temp};", stmt.name));
        }
    }

    fn lower_return(&mut self, stmt: &ReturnStmt) {
        let Some(value) = &stmt.value else {
            self.emit("return;");
            return;
        };
        let value_type = self.type_of(value);
        if matches!(value_type, Type::Never) {
            self.lower_expr(value, None, &value_type);
            return;
        }
        if self.can_inline(value) {
            let js = self.value_js(value);
            self.emit(&format!("return {js};"));
            return;
        }
        let temp = self.materialize_value(value);
        self.emit(&format!("return {temp};"));
    }

    fn lower_if(&mut self, stmt: &IfStmt) {
        let condition_js = if self.can_inline(&stmt.condition) {
            self.inline_js(&stmt.condition)
        } else {
            self.materialize(&stmt.condition)
        };
        self.emit(&format!("if ({condition_js}) {{"));
        self.indent_level += 1;
        self.lower_block_statements(&stmt.then_branch);
        self.indent_level -= 1;

        let Some(else_branch) = &stmt.else_branch else {
            self.emit("}");
            return;
        };

        self.emit("} else {");
        self.indent_level += 1;
        match else_branch.as_ref() {
            ElseBranch::Block(block) => self.lower_block_statements(block),
            ElseBranch::If(if_stmt) => self.lower_if(if_stmt),
        }
        self.indent_level -= 1;
        self.emit("}");
    }

    fn lower_while(&mut self, stmt: &WhileStmt) {
        self.emit("while (true) {");
        self.indent_level += 1;
        let condition_js = if self.can_inline(&stmt.condition) {
            self.inline_js(&stmt.condition)
        } else {
            self.materialize(&stmt.condition)
        };
        self.emit(&format!("if (!({condition_js})) break;"));
        self.emit("{");
        self.indent_level += 1;
        self.loop_stack.push(LoopContext::Native);
        self.lower_block_statements(&stmt.body);
        self.loop_stack.pop();
        self.indent_level -= 1;
        self.emit("}");
        self.indent_level -= 1;
        self.emit("}");
    }

    fn lower_continue(&mut self) {
        if let Some(LoopContext::Label(label)) = self.loop_stack.last() {
            self.emit(&format!("break {label};"));
        } else {
            self.emit("continue;");
        }
    }

    fn lower_for(&mut self, stmt: &ForStmt) {
        self.emit("{");
        self.indent_level += 1;

        if let Some(init) = &stmt.init {
            match init.as_ref() {
                ForInit::Var(var) => self.lower_var_decl(var),
                ForInit::Expr(expr) => {
                    let ty = self.type_of(expr);
                    self.lower_expr(expr, None, &ty);
                }
            }
        }

        let mut inline_condition: Option<String> = None;
        let mut condition_is_complex = false;
        if let Some(condition) = &stmt.condition {
            if self.can_inline(condition) {
                inline_condition = Some(self.inline_js(condition));
            } else {
                condition_is_complex = true;
            }
        }

        let mut inline_update: Option<String> = None;
        let mut update_is_complex = false;
        if let Some(update) = &stmt.update {
            if self.can_inline(update) {
                inline_update = Some(self.inline_js(update));
            } else {
                update_is_complex = true;
            }
        }

        if !update_is_complex {
            self.emit(&format!(
                "for (; {}; {}) {{",
                inline_condition.as_deref().unwrap_or(""),
                inline_update.as_deref().unwrap_or("")
            ));
            self.indent_level += 1;
            if condition_is_complex {
                if let Some(condition) = &stmt.condition {
                    let condition_temp = self.materialize(condition);
                    self.emit(&format!("if (!{condition_temp}) break;"));
                }
            }
            self.loop_stack.push(LoopContext::Native);
            self.lower_block_statements(&stmt.body);
            self.loop_stack.pop();
            self.indent_level -= 1;
            self.emit("}");
        } else {
            self.emit("while (true) {");
            self.indent_level += 1;
            if let Some(condition) = &stmt.condition {
                if condition_is_complex {
                    let condition_temp = self.materialize(condition);
                    self.emit(&format!("if (!{condition_temp}) break;"));
                } else {
                    self.emit(&format!(
                        "if (!({})) break;",
                        inline_condition.as_deref().unwrap_or("true")
                    ));
                }
            }
            let continue_label = self.fresh();
            self.emit(&format!("{continue_label}: {{"));
            self.indent_level += 1;
            self.loop_stack
                .push(LoopContext::Label(continue_label));
            self.lower_block_statements(&stmt.body);
            self.loop_stack.pop();
            self.indent_level -= 1;
            self.emit("}");
            if let Some(update) = &stmt.update {
                let ty = self.type_of(update);
                self.lower_expr(update, None, &ty);
            }
            self.indent_level -= 1;
            self.emit("}");
        }

        self.indent_level -= 1;
        self.emit("}");
    }

    fn lower_for_of(&mut self, stmt: &ForOfStmt) {
        let iterable = self.materialize(&stmt.iterable);
        let elem_ty = match self.type_of(&stmt.iterable) {
            Type::Array(e) => Some(*e),
            _ => None,
        };
        if let Some(pattern) = &stmt.pattern {
            let item = self.fresh();
            self.emit(&format!("for (const {item} of {iterable}) {{"));
            self.indent_level += 1;
            self.emit_binding_pattern(pattern, &item, stmt.decl_kind.text(), elem_ty.as_ref());
        } else {
            self.emit(&format!(
                "for ({} {} of {iterable}) {{",
                stmt.decl_kind.text(),
                stmt.name
            ));
            self.indent_level += 1;
        }
        self.loop_stack.push(LoopContext::Native);
        self.lower_block_statements(&stmt.body);
        self.loop_stack.pop();
        self.indent_level -= 1;
        self.emit("}");
    }

    fn is_place_aggregate(&self, expr: &Expr) -> bool {
        let ty = self.type_of(expr);
        if !matches!(ty, Type::Object { .. } | Type::Array(_)) {
            return false;
        }
        match expr {
            Expr::Identifier(_) | Expr::Index(_) => true,
            Expr::Field(field) => !self.variant_uses.contains_key(&field.id),
            _ => false,
        }
    }

    /// Like `inline_js`, but copies aggregates read from existing places.
    fn value_js(&mut self, expr: &Expr) -> String {
        let js = self.inline_js(expr);
        if self.is_place_aggregate(expr) {
            self.needs_clone_helper = true;
            format!("__tiedClone({js})")
        } else {
            js
        }
    }

    /// Like `materialize`, but copies aggregates read from existing places.
    fn materialize_value(&mut self, expr: &Expr) -> String {
        let temp = self.materialize(expr);
        if self.is_place_aggregate(expr) {
            self.needs_clone_helper = true;
            let copy = self.fresh();
            self.emit(&format!("const {copy} = __tiedClone({temp});"));
            return copy;
        }
        temp
    }

    fn materialize(&mut self, expr: &Expr) -> String {
        let ty = self.type_of(expr);
        let temp = self.fresh();
        if self.can_inline(expr) {
            let js = self.inline_js(expr);
            self.emit(&format!("const {temp} = {js};"));
            return temp;
        }
        self.emit(&format!("let {temp};"));
        self.lower_expr(expr, Some(temp.clone()), &ty);
        temp
    }

    fn emit_inline_expression(&mut self, js: &str) {
        let statement = if js.starts_with('{') {
            format!("({js})")
        } else {
            js.to_string()
        };
        self.emit(&format!("{statement};"));
    }

    fn builtin_call(&self, expr: &CallExpr) -> Option<&'static str> {
        if let Expr::Identifier(callee) = expr.callee.as_ref() {
            if callee.name == "panic" {
                return Some("panic");
            }
            if callee.name == "has" {
                return Some("has");
            }
            if matches!(callee.name.as_str(), "i32" | "i64" | "u32" | "u64" | "f64") {
                return Some(match callee.name.as_str() {
                    "i32" => "i32",
                    "i64" => "i64",
                    "u32" => "u32",
                    "u64" => "u64",
                    _ => "f64",
                });
            }
            return None;
        }
        if let Expr::Field(field) = expr.callee.as_ref() {
            if let Expr::Identifier(object) = field.object.as_ref() {
                if object.name == "console" && field.field == "log" {
                    return Some("console.log");
                }
            }
        }
        None
    }

    fn escape_template_chunk(chunk: &str) -> String {
        let mut out = String::with_capacity(chunk.len());
        let mut chars = chunk.chars().peekable();
        while let Some(ch) = chars.next() {
            match ch {
                '\\' => out.push_str("\\\\"),
                '`' => out.push_str("\\`"),
                '$' if chars.peek() == Some(&'{') => out.push_str("\\$"),
                '\n' => out.push_str("\\n"),
                '\r' => out.push_str("\\r"),
                '\t' => out.push_str("\\t"),
                '\0' => out.push_str("\\0"),
                _ => out.push(ch),
            }
        }
        out
    }

    fn callee_js(&mut self, expr: &CallExpr) -> String {
        match expr.callee.as_ref() {
            Expr::Identifier(identifier) => identifier.name.clone(),
            other => self.materialize(other),
        }
    }

    fn enum_object(&self, use_: &VariantUse, values: &[String]) -> String {
        format!(
            "{{ tag: {}, values: [{}] }}",
            quote_string(&describe_variant(use_)),
            values.join(", ")
        )
    }

    fn plain_lvalue(&self, expr: &Expr) -> Option<String> {
        match expr {
            Expr::Identifier(identifier) => Some(identifier.name.clone()),
            Expr::Field(field) => {
                if self.variant_uses.contains_key(&field.id) {
                    return None;
                }
                let base = self.plain_lvalue(&field.object)?;
                Some(format!("{base}.{}", field.field))
            }
            _ => None,
        }
    }

    fn can_inline(&self, expr: &Expr) -> bool {
        match expr {
            Expr::Number(_) | Expr::String(_) | Expr::Boolean(_) | Expr::Identifier(_) => true,
            Expr::Template(template) => template
                .expressions
                .iter()
                .all(|sub| self.can_inline(sub)),
            Expr::Array(array) => array.elements.iter().all(|element| self.can_inline(element)),
            Expr::Object(object) => object
                .fields
                .iter()
                .all(|field| self.can_inline(&field.value)),
            Expr::Unary(unary) => self.can_inline(&unary.operand),
            Expr::Update(update) => self.plain_lvalue(&update.operand).is_some(),
            Expr::Binary(binary) => {
                binary.op != BinaryOperator::Coalesce
                    && !matches!(self.types.get(&binary.id), Some(Type::Int(_)))
                    && self.can_inline(&binary.left)
                    && self.can_inline(&binary.right)
            }
            Expr::Conditional(conditional) => {
                self.can_inline(&conditional.condition)
                    && self.can_inline(&conditional.consequent)
                    && self.can_inline(&conditional.alternate)
            }
            Expr::Assign(assign) => {
                self.plain_lvalue(&assign.target).is_some() && self.can_inline(&assign.value)
            }
            Expr::Call(call) => {
                if self.variant_uses.contains_key(&call.id) {
                    return call.args.iter().all(|arg| self.can_inline(arg));
                }
                if self.builtin_call(call) == Some("panic") {
                    return false;
                }
                if matches!(
                    self.builtin_call(call),
                    Some("i32" | "i64" | "u32" | "u64" | "f64")
                ) {
                    return false;
                }
                if self.builtin_call(call) == Some("has") {
                    if let Some(Expr::Field(f)) = call.args.first() {
                        return self.can_inline(&f.object);
                    }
                    return false;
                }
                if !matches!(call.callee.as_ref(), Expr::Identifier(_) | Expr::Field(_))
                    && !self.can_inline(&call.callee)
                {
                    return false;
                }
                call.args.iter().all(|arg| self.can_inline(arg))
            }
            Expr::Field(field) => {
                if self.variant_uses.contains_key(&field.id) {
                    return true;
                }
                self.can_inline(&field.object)
            }
            Expr::Index(index) => {
                self.can_inline(&index.object) && self.can_inline(&index.index)
            }
            Expr::Match(_) | Expr::Arrow(_) | Expr::Try(_) => false,
            Expr::Await(await_expr) => self.can_inline(&await_expr.expr),
            Expr::Move(m) => self.can_inline(&m.expr),
        }
    }

    fn inline_js(&mut self, expr: &Expr) -> String {
        match expr {
            Expr::Number(number) => js_number_string(number.value),
            Expr::String(string) => quote_string(&string.value),
            Expr::Await(await_expr) => {
                let inner = self.inline_js(&await_expr.expr);
                format!("(await {inner})")
            }
            Expr::Move(m) => self.inline_js(&m.expr),
            Expr::Template(template) => {
                let mut out = String::from("`");
                for (i, quasi) in template.quasis.iter().enumerate() {
                    out.push_str(&Self::escape_template_chunk(quasi));
                    if let Some(sub) = template.expressions.get(i) {
                        let sub_js = self.inline_js(sub);
                        out.push_str(&format!("${{{sub_js}}}"));
                    }
                }
                out.push('`');
                out
            }
            Expr::Boolean(boolean) => {
                if boolean.value {
                    "true".to_string()
                } else {
                    "false".to_string()
                }
            }
            Expr::Identifier(identifier) => identifier.name.clone(),
            Expr::Array(array) => {
                let elements = array
                    .elements
                    .iter()
                    .map(|element| self.value_js(element))
                    .collect::<Vec<_>>();
                format!("[{}]", elements.join(", "))
            }
            Expr::Object(object) => {
                if object.fields.is_empty() {
                    return "{}".to_string();
                }
                let fields = object
                    .fields
                    .iter()
                    .map(|field| {
                        let value = self.value_js(&field.value);
                        format!("{}: {value}", field.name)
                    })
                    .collect::<Vec<_>>();
                format!("{{ {} }}", fields.join(", "))
            }
            Expr::Unary(unary) => {
                let operand = self.inline_js(&unary.operand);
                format!("({}({operand}))", unary.op.text())
            }
            Expr::Update(update) => {
                let reference = self
                    .plain_lvalue(&update.operand)
                    .expect("Internal compiler error: non-inline update target");
                if update.prefix {
                    format!("({}{reference})", update.op.text())
                } else {
                    format!("({reference}{})", update.op.text())
                }
            }
            Expr::Binary(binary) => {
                let left = self.inline_js(&binary.left);
                let right = self.inline_js(&binary.right);
                format!("({left} {} {right})", binary.op.text())
            }
            Expr::Conditional(conditional) => {
                let condition = self.inline_js(&conditional.condition);
                let consequent = self.inline_js(&conditional.consequent);
                let alternate = self.inline_js(&conditional.alternate);
                format!("({condition} ? {consequent} : {alternate})")
            }
            Expr::Assign(assign) => {
                let lvalue = self
                    .plain_lvalue(&assign.target)
                    .expect("Internal compiler error: non-inline assignment target");
                let value = self.value_js(&assign.value);
                format!("({lvalue} {} {value})", assign.op.text())
            }
            Expr::Call(call) => {
                if let Some(variant) = self.variant_uses.get(&call.id).cloned() {
                    let args = call
                        .args
                        .iter()
                        .map(|arg| self.value_js(arg))
                        .collect::<Vec<_>>();
                    return self.enum_object(&variant, &args);
                }
                if self.builtin_call(call) == Some("has") {
                    let Some(Expr::Field(field)) = call.args.first() else {
                        panic!("Internal compiler error: `has` without a field access");
                    };
                    let obj = self.inline_js(&field.object);
                    return format!(
                        "(Object.prototype.hasOwnProperty.call({obj}, {}) && ({obj}).{} !== undefined)",
                        quote_string(&field.field),
                        field.field
                    );
                }
                if self.builtin_call(call) == Some("console.log") {
                    let Some(arg) = call.args.first() else {
                        panic!("Internal compiler error: `console.log` without an argument");
                    };
                    let value = self.inline_js(arg);
                    return format!("console.log({value})");
                }
                let callee = match call.callee.as_ref() {
                    Expr::Identifier(identifier) => {
                        if identifier.name == "__tiedArgs" {
                            self.needs_args_helper = true;
                        } else if identifier.name == "__tiedReadFile" {
                            self.needs_read_file_helper = true;
                        } else if identifier.name == "__tiedWriteFile" {
                            self.needs_write_file_helper = true;
                        } else if identifier.name == "__tiedFileExists" {
                            self.needs_file_exists_helper = true;
                        } else if identifier.name == "__tiedGetEnv" {
                            self.needs_get_env_helper = true;
                        } else if matches!(
                            identifier.name.as_str(),
                            "__tiedSleepMs"
                                | "__tiedStrTrim"
                                | "__tiedStrStartsWith"
                                | "__tiedStrEndsWith"
                                | "__tiedStrToUpper"
                                | "__tiedStrToLower"
                                | "__tiedStrLen"
                                | "__tiedStrSplit"
                                | "__tiedStrIndexOf"
                                | "__tiedStrReplace"
                                | "__tiedStrSlice"
                                | "__tiedJsonQuoteStr"
                                | "__tiedJsonParseNum"
                                | "__tiedArrAppend"
                                | "__tiedArrSlice"
                                | "__tiedArrMap"
                                | "__tiedArrFilter"
                                | "__tiedRemoveFile"
                                | "__tiedPromiseAll"
                                | "__tiedPromiseRace"
                        ) {
                            self.needs_stdlib_v2_helpers = true;
                        }
                        identifier.name.clone()
                    }
                    other => format!("({})", self.inline_js(other)),
                };
                let args = call
                    .args
                    .iter()
                    .map(|arg| self.value_js(arg))
                    .collect::<Vec<_>>();
                format!("{callee}({})", args.join(", "))
            }
            Expr::Field(field) => {
                if let Some(variant) = self.variant_uses.get(&field.id).cloned() {
                    return self.enum_object(&variant, &[]);
                }
                let object = self.inline_js(&field.object);
                format!("({object}).{}", field.field)
            }
            Expr::Index(index) => {
                self.needs_index_helper = true;
                let object = self.inline_js(&index.object);
                let index_js = self.inline_js(&index.index);
                format!("__tiedIndex({object}, {index_js})")
            }
            Expr::Match(_) => {
                panic!("Internal compiler error: `match` cannot be inlined")
            }
            Expr::Arrow(_) => {
                panic!("Internal compiler error: arrow function cannot be inlined")
            }
            Expr::Try(_) => {
                panic!("Internal compiler error: `?` cannot be inlined")
            }
        }
    }

    fn lower_expr(&mut self, expr: &Expr, target: Option<String>, ty: &Type) {
        if self.can_inline(expr) {
            let js = self.inline_js(expr);
            if let Some(target) = target {
                if is_value_type(ty) {
                    self.emit(&format!("{target} = {js};"));
                } else {
                    self.emit_inline_expression(&js);
                }
            } else {
                self.emit_inline_expression(&js);
            }
            return;
        }

        match expr {
            Expr::Conditional(conditional) => self.lower_conditional(conditional, target),
            Expr::Match(match_expr) => self.lower_match(match_expr, target),
            Expr::Arrow(arrow) => self.lower_arrow(arrow, target),
            Expr::Template(template) => self.lower_template(template, target),
            Expr::Await(await_expr) => {
                let inner = self.materialize(&await_expr.expr);
                if let Some(target) = target {
                    self.emit(&format!("{target} = await {inner};"));
                } else {
                    self.emit(&format!("await {inner};"));
                }
            }
            Expr::Move(m) => self.lower_expr(&m.expr, target, ty),
            Expr::Try(try_expr) => {
                let inner_ty = self.type_of(&try_expr.expr);
                let inner = self.materialize(&try_expr.expr);
                let fail_tag = match &inner_ty {
                    Type::Enum { name, type_args } if type_args.len() == 2 => format!("{name}.Err"),
                    Type::Enum { name, .. } => format!("{name}.None"),
                    _ => "Result.Err".to_string(),
                };
                self.emit(&format!("if ({inner}.tag === {}) {{", quote_string(&fail_tag)));
                self.indent_level += 1;
                self.emit(&format!("return {inner};"));
                self.indent_level -= 1;
                self.emit("}");
                if let Some(target) = target {
                    self.emit(&format!("{target} = {inner}.values[0];"));
                }
            }
            Expr::Call(call) => self.lower_call(call, target, ty),
            Expr::Array(array) => self.lower_array(array, target, ty),
            Expr::Object(object) => self.lower_object(object, target, ty),
            Expr::Field(field) => self.lower_field_access(field, target, ty),
            Expr::Index(index) => self.lower_index(index, target, ty),
            Expr::Unary(unary) => self.lower_unary(unary, target, ty),
            Expr::Update(update) => self.lower_update(update),
            Expr::Binary(binary) => self.lower_binary(binary, target, ty),
            Expr::Assign(assign) => self.lower_assign(assign),
            Expr::Number(_) | Expr::String(_) | Expr::Boolean(_) | Expr::Identifier(_) => panic!(
                "Internal compiler error: inline expression `{}` reached complex lowering",
                expr.kind_name()
            ),
        }
    }

    fn lower_template(&mut self, expr: &TemplateLiteral, target: Option<String>) {
        let mut out = String::from("`");
        for (i, quasi) in expr.quasis.iter().enumerate() {
            out.push_str(&Self::escape_template_chunk(quasi));
            if let Some(sub) = expr.expressions.get(i) {
                let temp = self.materialize(sub);
                out.push_str(&format!("${{{temp}}}"));
            }
        }
        out.push('`');
        if let Some(target) = target {
            self.emit(&format!("{target} = {out};"));
        } else {
            self.emit(&format!("{out};"));
        }
    }

    fn lower_arrow(&mut self, expr: &ArrowExpr, target: Option<String>) {
        let Some(target) = target else {
            // An unused function value has no observable effect.
            return;
        };
        let mut param_names = Vec::new();
        for (i, param) in expr.params.iter().enumerate() {
            if param.pattern.is_some() {
                param_names.push(format!("__tied_p{i}"));
            } else {
                param_names.push(param.name.clone());
            }
        }
        self.emit(&format!("{target} = function ({}) {{", param_names.join(", ")));
        self.indent_level += 1;
        for (i, param) in expr.params.iter().enumerate() {
            if let Some(pattern) = &param.pattern {
                self.emit_binding_pattern(pattern, &format!("__tied_p{i}"), "const", None);
            }
        }
        let saved_loops = std::mem::take(&mut self.loop_stack);
        let void_expression_body = expr.expression_body
            && matches!(
                self.types.get(&expr.id),
                Some(Type::Function { ret, .. }) if matches!(ret.as_ref(), Type::Void)
            );
        match expr.body.statements.first() {
            Some(Stmt::Return(ReturnStmt {
                value: Some(value), ..
            })) if void_expression_body => {
                let ty = self.type_of(value);
                self.lower_expr(value, None, &ty);
            }
            _ => self.lower_block_statements(&expr.body),
        }
        self.loop_stack = saved_loops;
        self.indent_level -= 1;
        self.emit("};");
    }

    fn lower_conditional(&mut self, expr: &ConditionalExpr, target: Option<String>) {
        let condition_js = if self.can_inline(&expr.condition) {
            self.inline_js(&expr.condition)
        } else {
            self.materialize(&expr.condition)
        };
        self.emit(&format!("if ({condition_js}) {{"));
        self.indent_level += 1;
        let consequent_type = self.type_of(&expr.consequent);
        self.lower_expr(&expr.consequent, target.clone(), &consequent_type);
        self.indent_level -= 1;
        self.emit("} else {");
        self.indent_level += 1;
        let alternate_type = self.type_of(&expr.alternate);
        self.lower_expr(&expr.alternate, target, &alternate_type);
        self.indent_level -= 1;
        self.emit("}");
    }

    fn collect_pattern_match(
        pattern: &Pattern,
        value_js: &str,
        conds: &mut Vec<String>,
        bindings: &mut Vec<(String, String)>,
    ) {
        match pattern {
            Pattern::Wildcard(_) => {}
            Pattern::Binding(b) => {
                bindings.push((b.name.clone(), value_js.to_string()));
            }
            Pattern::Boolean(b) => {
                conds.push(format!("{value_js} === {}", if b.value { "true" } else { "false" }));
            }
            Pattern::Number(n) => {
                conds.push(format!("{value_js} === {}", js_number_string(n.value)));
            }
            Pattern::String(s) => {
                conds.push(format!("{value_js} === {}", quote_string(&s.value)));
            }
            Pattern::Object(obj) => {
                conds.push(format!(
                    "({value_js} !== null && typeof {value_js} === \"object\")"
                ));
                for f in &obj.fields {
                    let field_q = quote_string(&f.name);
                    conds.push(format!(
                        "(Object.prototype.hasOwnProperty.call({value_js}, {field_q}) && {value_js}.{} !== undefined)",
                        f.name
                    ));
                    let sub_js = format!("{value_js}.{}", f.name);
                    Self::collect_pattern_match(&f.pattern, &sub_js, conds, bindings);
                }
            }
            Pattern::Array(arr) => {
                conds.push(format!(
                    "(Array.isArray({value_js}) && {value_js}.length === {})",
                    arr.elements.len()
                ));
                for (i, el) in arr.elements.iter().enumerate() {
                    let sub_js = format!("{value_js}[{i}]");
                    Self::collect_pattern_match(el, &sub_js, conds, bindings);
                }
            }
            Pattern::Variant(vp) => {
                let tag = quote_string(&format!("{}.{}", vp.enum_name, vp.variant_name));
                conds.push(format!("{value_js}.tag === {tag}"));
                if let Some(patterns) = &vp.patterns {
                    for (i, pat) in patterns.iter().enumerate() {
                        let sub_js = format!("{value_js}.values[{i}]");
                        Self::collect_pattern_match(pat, &sub_js, conds, bindings);
                    }
                } else {
                    for (i, b) in vp.bindings.iter().enumerate() {
                        if b.name != "_" {
                            bindings.push((b.name.clone(), format!("{value_js}.values[{i}]")));
                        }
                    }
                }
            }
        }
    }

    fn lower_match(&mut self, expr: &MatchExpr, target: Option<String>) {
        let scrutinee = self.materialize(&expr.scrutinee);
        let done = self.fresh();
        self.emit(&format!("let {done} = false;"));

        for arm in &expr.arms {
            let mut conds = Vec::new();
            let mut bindings = Vec::new();
            Self::collect_pattern_match(&arm.pattern, &scrutinee, &mut conds, &mut bindings);
            let cond_js = if conds.is_empty() {
                "true".to_string()
            } else {
                conds.join(" && ")
            };
            self.emit(&format!("if (!{done} && ({cond_js})) {{"));
            self.indent_level += 1;
            for (name, val_js) in &bindings {
                self.emit(&format!("const {name} = {val_js};"));
            }
            if let Some(guard) = &arm.guard {
                let guard_js = if self.can_inline(guard) {
                    self.inline_js(guard)
                } else {
                    self.materialize(guard)
                };
                self.emit(&format!("if ({guard_js}) {{"));
                self.indent_level += 1;
                self.emit(&format!("{done} = true;"));
                let arm_type = self.type_of(&arm.body);
                self.lower_expr(&arm.body, target.clone(), &arm_type);
                self.indent_level -= 1;
                self.emit("}");
            } else {
                self.emit(&format!("{done} = true;"));
                let arm_type = self.type_of(&arm.body);
                self.lower_expr(&arm.body, target.clone(), &arm_type);
            }
            self.indent_level -= 1;
            self.emit("}");
        }

        self.emit(&format!("if (!{done}) {{"));
        self.indent_level += 1;
        self.needs_panic_helper = true;
        self.emit("__tiedPanic(\"TiedScript: unreachable match arm\");");
        self.indent_level -= 1;
        self.emit("}");
    }

    fn lower_call(&mut self, expr: &CallExpr, target: Option<String>, ty: &Type) {
        if let Some(conv) = self.builtin_call(expr) {
            if matches!(conv, "i32" | "i64" | "u32" | "u64" | "f64") {
                let arg = self.materialize(&expr.args[0]);
                let res = self.fresh();
                if conv == "f64" {
                    self.emit(&format!("const {res} = {arg};"));
                } else {
                    let kind = match conv {
                        "i32" => IntKind::I32,
                        "i64" => IntKind::I64,
                        "u32" => IntKind::U32,
                        _ => IntKind::U64,
                    };
                    let (min_v, max_v) = kind.bounds();
                    self.needs_panic_helper = true;
                    self.emit(&format!("const {res} = globalThis.Math.trunc({arg}) === 0 ? 0 : globalThis.Math.trunc({arg});"));
                    self.emit(&format!(
                        "if (!globalThis.Number.isFinite({res}) || {res} < {min_v} || {res} > {max_v}) {{ __tiedPanic(\"integer conversion out of range for `{conv}`\"); }}"
                    ));
                }
                if let Some(target_name) = target {
                    self.emit(&format!("{target_name} = {res};"));
                }
                return;
            }
        }
        if let Some(variant) = self.variant_uses.get(&expr.id).cloned() {
            let arg_temps = expr
                .args
                .iter()
                .map(|arg| self.materialize_value(arg))
                .collect::<Vec<_>>();
            if let Some(target) = target {
                if is_value_type(ty) {
                    let object = self.enum_object(&variant, &arg_temps);
                    self.emit(&format!("{target} = {object};"));
                }
            }
            return;
        }

        let builtin = self.builtin_call(expr);
        if builtin == Some("panic") {
            let Some(arg) = expr.args.first() else {
                panic!("Internal compiler error: `panic` without an argument");
            };
            let arg_temp = self.materialize(arg);
            self.needs_panic_helper = true;
            self.emit(&format!("__tiedPanic({arg_temp});"));
            return;
        }
        if builtin == Some("has") {
            let Some(Expr::Field(field)) = expr.args.first() else {
                panic!("Internal compiler error: `has` without a field access");
            };
            let obj_temp = self.materialize(&field.object);
            let field_q = quote_string(&field.field);
            if let Some(target) = target {
                self.emit(&format!(
                    "{target} = (Object.prototype.hasOwnProperty.call({obj_temp}, {field_q}) && {obj_temp}.{} !== undefined);",
                    field.field
                ));
            }
            return;
        }

        let callee_js = if builtin.is_none() {
            if let Expr::Identifier(id) = expr.callee.as_ref() {
                if id.name == "__tiedArgs" {
                    self.needs_args_helper = true;
                } else if id.name == "__tiedReadFile" {
                    self.needs_read_file_helper = true;
                } else if id.name == "__tiedWriteFile" {
                    self.needs_write_file_helper = true;
                } else if id.name == "__tiedFileExists" {
                    self.needs_file_exists_helper = true;
                } else if id.name == "__tiedGetEnv" {
                    self.needs_get_env_helper = true;
                } else if matches!(
                    id.name.as_str(),
                    "__tiedSleepMs"
                        | "__tiedStrTrim"
                        | "__tiedStrStartsWith"
                        | "__tiedStrEndsWith"
                        | "__tiedStrToUpper"
                        | "__tiedStrToLower"
                        | "__tiedStrLen"
                        | "__tiedStrSplit"
                        | "__tiedStrIndexOf"
                        | "__tiedStrReplace"
                        | "__tiedStrSlice"
                        | "__tiedJsonQuoteStr"
                        | "__tiedJsonParseNum"
                        | "__tiedArrAppend"
                        | "__tiedArrSlice"
                        | "__tiedArrMap"
                        | "__tiedArrFilter"
                        | "__tiedRemoveFile"
                        | "__tiedPromiseAll"
                        | "__tiedPromiseRace"
                ) {
                    self.needs_stdlib_v2_helpers = true;
                }
            }
            Some(self.callee_js(expr))
        } else {
            None
        };
        let arg_temps = expr
            .args
            .iter()
            .map(|arg| {
                if builtin.is_none() {
                    self.materialize_value(arg)
                } else {
                    self.materialize(arg)
                }
            })
            .collect::<Vec<_>>();

        if builtin == Some("console.log") {
            self.emit(&format!("console.log({});", arg_temps.join(", ")));
            return;
        }

        let call_js = format!(
            "{}({})",
            callee_js.expect("callee for non-builtin call"),
            arg_temps.join(", ")
        );
        if let Some(target) = target {
            if is_value_type(ty) {
                self.emit(&format!("{target} = {call_js};"));
            } else {
                self.emit(&format!("{call_js};"));
            }
        } else {
            self.emit(&format!("{call_js};"));
        }
    }

    fn lower_array(&mut self, expr: &ArrayLiteral, target: Option<String>, ty: &Type) {
        let element_temps = expr
            .elements
            .iter()
            .map(|element| self.materialize_value(element))
            .collect::<Vec<_>>();
        if let Some(target) = target {
            if is_value_type(ty) {
                self.emit(&format!("{target} = [{}];", element_temps.join(", ")));
            }
        }
    }

    fn lower_object(&mut self, expr: &ObjectLiteral, target: Option<String>, ty: &Type) {
        let field_temps = expr
            .fields
            .iter()
            .map(|field| self.materialize_value(&field.value))
            .collect::<Vec<_>>();
        if let Some(target) = target {
            if is_value_type(ty) {
                if expr.fields.is_empty() {
                    self.emit(&format!("{target} = {{}};"));
                    return;
                }
                let fields = expr
                    .fields
                    .iter()
                    .enumerate()
                    .map(|(index, field)| format!("{}: {}", field.name, field_temps[index]))
                    .collect::<Vec<_>>()
                    .join(", ");
                self.emit(&format!("{target} = {{ {fields} }};"));
            }
        }
    }

    fn lower_field_access(&mut self, expr: &FieldAccessExpr, target: Option<String>, ty: &Type) {
        if let Some(variant) = self.variant_uses.get(&expr.id).cloned() {
            if let Some(target) = target {
                if is_value_type(ty) {
                    let object = self.enum_object(&variant, &[]);
                    self.emit(&format!("{target} = {object};"));
                }
            }
            return;
        }
        let object_temp = self.materialize(&expr.object);
        if let Some(target) = target {
            if is_value_type(ty) {
                self.emit(&format!("{target} = {object_temp}.{};", expr.field));
            }
        }
    }

    fn lower_index(&mut self, expr: &IndexExpr, target: Option<String>, ty: &Type) {
        let object_temp = self.materialize(&expr.object);
        let index_temp = self.materialize(&expr.index);
        self.needs_index_helper = true;
        let access = format!("__tiedIndex({object_temp}, {index_temp})");
        if let Some(target) = target {
            if is_value_type(ty) {
                self.emit(&format!("{target} = {access};"));
            } else {
                self.emit(&format!("{access};"));
            }
        } else {
            self.emit(&format!("{access};"));
        }
    }

    fn lower_unary(&mut self, expr: &UnaryExpr, target: Option<String>, ty: &Type) {
        let operand_temp = self.materialize(&expr.operand);
        if let Some(target) = target {
            if is_value_type(ty) {
                self.emit(&format!(
                    "{target} = ({}({operand_temp}));",
                    expr.op.text()
                ));
            }
        }
    }

    fn lower_binary(&mut self, expr: &BinaryExpr, target: Option<String>, ty: &Type) {
        if expr.op == BinaryOperator::Coalesce {
            let left_ty = self.type_of(&expr.left);
            let left_temp = self.materialize(&expr.left);
            let ok_tag = match &left_ty {
                Type::Enum { name, type_args } if type_args.len() == 2 => format!("{name}.Ok"),
                Type::Enum { name, .. } => format!("{name}.Some"),
                _ => "Option.Some".to_string(),
            };
            self.emit(&format!("if ({left_temp}.tag === {}) {{", quote_string(&ok_tag)));
            self.indent_level += 1;
            if let Some(target_name) = &target {
                self.emit(&format!("{target_name} = {left_temp}.values[0];"));
            }
            self.indent_level -= 1;
            self.emit("} else {");
            self.indent_level += 1;
            self.lower_expr(&expr.right, target, ty);
            self.indent_level -= 1;
            self.emit("}");
            return;
        }
        if matches!(expr.op, BinaryOperator::And | BinaryOperator::Or) {
            self.lower_logical(expr, target, ty);
            return;
        }

        let left_temp = self.materialize(&expr.left);
        let right_temp = self.materialize(&expr.right);
        if let Type::Int(kind) = ty {
            let (min_v, max_v) = kind.bounds();
            let kname = kind.name();
            let res = self.fresh();
            if matches!(expr.op, BinaryOperator::Slash | BinaryOperator::Percent) {
                self.needs_panic_helper = true;
                self.emit(&format!("if ({right_temp} === 0) {{ __tiedPanic(\"integer division by zero\"); }}"));
                let raw = if expr.op == BinaryOperator::Slash {
                    format!("globalThis.Math.trunc({left_temp} / {right_temp})")
                } else {
                    format!("({left_temp} % {right_temp})")
                };
                self.emit(&format!("const {res} = {raw} === 0 ? 0 : {raw};"));
            } else {
                self.needs_panic_helper = true;
                self.emit(&format!("const {res} = ({left_temp} {} {right_temp});", expr.op.text()));
                self.emit(&format!(
                    "if ({res} < {min_v} || {res} > {max_v}) {{ __tiedPanic(\"integer overflow for `{kname}`\"); }}"
                ));
            }
            if let Some(target_name) = target {
                self.emit(&format!("{target_name} = {res};"));
            }
            return;
        }
        if let Some(target) = target {
            if is_value_type(ty) {
                self.emit(&format!(
                    "{target} = ({left_temp} {} {right_temp});",
                    expr.op.text()
                ));
            }
        }
    }

    fn lower_logical(&mut self, expr: &BinaryExpr, target: Option<String>, ty: &Type) {
        let left_temp = self.materialize(&expr.left);
        let wants_value = target.is_some() && matches!(ty, Type::Boolean);

        if expr.op == BinaryOperator::And {
            self.emit(&format!("if ({left_temp}) {{"));
            self.indent_level += 1;
            if wants_value {
                let right_temp = self.materialize(&expr.right);
                self.emit(&format!(
                    "{} = {right_temp};",
                    target.as_deref().unwrap_or("")
                ));
            } else {
                let right_type = self.type_of(&expr.right);
                self.lower_expr(&expr.right, None, &right_type);
            }
            self.indent_level -= 1;
            if wants_value {
                self.emit("} else {");
                self.indent_level += 1;
                self.emit(&format!("{} = false;", target.as_deref().unwrap_or("")));
                self.indent_level -= 1;
            }
            self.emit("}");
            return;
        }

        self.emit(&format!("if ({left_temp}) {{"));
        self.indent_level += 1;
        if wants_value {
            self.emit(&format!("{} = true;", target.as_deref().unwrap_or("")));
        }
        self.indent_level -= 1;
        self.emit("} else {");
        self.indent_level += 1;
        if wants_value {
            let right_temp = self.materialize(&expr.right);
            self.emit(&format!(
                "{} = {right_temp};",
                target.as_deref().unwrap_or("")
            ));
        } else {
            let right_type = self.type_of(&expr.right);
            self.lower_expr(&expr.right, None, &right_type);
        }
        self.indent_level -= 1;
        self.emit("}");
    }

    fn prepare_lvalue(&mut self, expr: &Expr) -> PreparedLValue {
        match expr {
            Expr::Identifier(identifier) => PreparedLValue::Ref(identifier.name.clone()),
            Expr::Field(field) => {
                let base = self.prepare_lvalue(&field.object);
                match base {
                    PreparedLValue::Ref(reference) => {
                        PreparedLValue::Ref(format!("{reference}.{}", field.field))
                    }
                    PreparedLValue::Index { array, index } => {
                        self.needs_index_helper = true;
                        let element = self.fresh();
                        self.emit(&format!(
                            "const {element} = __tiedIndex({array}, {index});"
                        ));
                        PreparedLValue::Ref(format!("{element}.{}", field.field))
                    }
                }
            }
            Expr::Index(index) => {
                let array = self.materialize(&index.object);
                let index_temp = self.materialize(&index.index);
                PreparedLValue::Index {
                    array,
                    index: index_temp,
                }
            }
            _ => panic!("Internal compiler error: invalid assignment target reached code generation"),
        }
    }

    fn lower_update(&mut self, expr: &UpdateExpr) {
        let lvalue = self.prepare_lvalue(&expr.operand);
        let old_value = self.fresh();
        match &lvalue {
            PreparedLValue::Ref(reference) => {
                self.emit(&format!("const {old_value} = {reference};"));
            }
            PreparedLValue::Index { array, index } => {
                self.needs_index_helper = true;
                self.emit(&format!(
                    "const {old_value} = __tiedIndex({array}, {index});"
                ));
            }
        }
        let delta = if expr.op == UpdateOperator::PlusPlus {
            "+"
        } else {
            "-"
        };
        let new_value = format!("({old_value} {delta} 1)");
        match &lvalue {
            PreparedLValue::Ref(reference) => {
                self.emit(&format!("{reference} = {new_value};"));
            }
            PreparedLValue::Index { array, index } => {
                self.needs_set_helper = true;
                self.emit(&format!(
                    "__tiedSet({array}, {index}, {new_value});"
                ));
            }
        }
    }

    fn lower_assign(&mut self, expr: &AssignExpr) {
        let lvalue = self.prepare_lvalue(&expr.target);

        if expr.op == AssignOperator::Equal {
            let value_type = self.type_of(&expr.value);
            if matches!(value_type, Type::Never) {
                self.lower_expr(&expr.value, None, &value_type);
                return;
            }
            let value_temp = self.materialize_value(&expr.value);
            match &lvalue {
                PreparedLValue::Ref(reference) => {
                    self.emit(&format!("{reference} = {value_temp};"));
                }
                PreparedLValue::Index { array, index } => {
                    self.needs_set_helper = true;
                    self.emit(&format!(
                        "__tiedSet({array}, {index}, {value_temp});"
                    ));
                }
            }
            return;
        }

        let old_value = self.fresh();
        match &lvalue {
            PreparedLValue::Ref(reference) => {
                self.emit(&format!("const {old_value} = {reference};"));
            }
            PreparedLValue::Index { array, index } => {
                self.needs_index_helper = true;
                self.emit(&format!(
                    "const {old_value} = __tiedIndex({array}, {index});"
                ));
            }
        }

        let rhs_type = self.type_of(&expr.value);
        if matches!(rhs_type, Type::Never) {
            self.lower_expr(&expr.value, None, &rhs_type);
            return;
        }
        let rhs_temp = self.materialize(&expr.value);
        let base_op = match expr.op {
            AssignOperator::PlusEqual => "+",
            AssignOperator::MinusEqual => "-",
            AssignOperator::StarEqual => "*",
            AssignOperator::SlashEqual => "/",
            AssignOperator::PercentEqual => "%",
            AssignOperator::Equal => unreachable!(),
        };
        let new_value = format!("({old_value} {base_op} {rhs_temp})");

        match &lvalue {
            PreparedLValue::Ref(reference) => {
                self.emit(&format!("{reference} = {new_value};"));
            }
            PreparedLValue::Index { array, index } => {
                self.needs_set_helper = true;
                self.emit(&format!(
                    "__tiedSet({array}, {index}, {new_value});"
                ));
            }
        }
    }
}

pub fn generate(
    program: &Program,
    types: &HashMap<usize, Type>,
    variant_uses: &HashMap<usize, VariantUse>,
) -> String {
    CodeGenerator::new(types, variant_uses).generate(program)
}

pub fn generate_with_mappings(
    program: &Program,
    types: &HashMap<usize, Type>,
    variant_uses: &HashMap<usize, VariantUse>,
) -> (String, Vec<(usize, usize)>) {
    CodeGenerator::new(types, variant_uses).generate_with_mappings(program)
}

pub fn generate_module(
    program: &Program,
    types: &HashMap<usize, Type>,
    variant_uses: &HashMap<usize, VariantUse>,
    requires: &[String],
    exports: &[String],
    is_entry: bool,
) -> String {
    CodeGenerator::new(types, variant_uses).generate_module(program, requires, exports, is_entry)
}
