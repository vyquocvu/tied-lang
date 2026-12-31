use crate::ast::*;
use crate::diagnostics::{make_error, make_error_notes, make_warning, make_warning_notes, Diagnostic, Span};
use crate::types::*;
use std::collections::{HashMap, HashSet};

#[derive(Clone, Debug)]
pub struct VariantUse {
    pub enum_name: String,
    pub variant_name: String,
}

pub struct CheckResult {
    pub diagnostics: Vec<Diagnostic>,
    pub types: HashMap<usize, Type>,
    pub variant_uses: HashMap<usize, VariantUse>,
}

#[derive(Clone)]
struct TypeParamInfo {
    name: String,
    name_span: Span,
    id: usize,
}

type TypeEnv = HashMap<String, Type>;

#[derive(Clone)]
struct VariantInfo {
    name: String,
    payload: Vec<Type>,
    #[allow(dead_code)]
    decl: VariantDecl,
}

#[derive(Clone)]
struct EnumInfo {
    decl: EnumDecl,
    type_params: Vec<TypeParamInfo>,
    env: TypeEnv,
    variants: HashMap<String, VariantInfo>,
    order: Vec<VariantInfo>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum AliasState {
    Unresolved,
    Resolving,
    Resolved,
}

#[derive(Clone)]
struct TypeAliasInfo {
    decl: TypeAliasDecl,
    type_params: Vec<TypeParamInfo>,
    env: TypeEnv,
    state: AliasState,
    ty: Option<Type>,
}

#[derive(Clone)]
struct ParamInfo {
    decl: Param,
    ty: Type,
}

#[derive(Clone)]
struct FunctionInfo {
    decl: FunctionDecl,
    is_extern: bool,
    type_params: Vec<TypeParamInfo>,
    env: TypeEnv,
    params: Vec<ParamInfo>,
    return_type: Type,
    return_type_span: Span,
}

struct InferenceConflict {
    param_name: String,
    bound: Type,
    actual: Type,
    span: Span,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum LocalKind {
    Let,
    Const,
    Param,
    Loop,
    Match,
}

#[derive(Clone)]
struct LocalInfo {
    name: String,
    ty: Type,
    mutable: bool,
    kind: LocalKind,
    declared_span: Span,
    used: bool,
    mutated: bool,
}

#[derive(Default)]
struct Scope {
    entries: Vec<(String, LocalInfo)>,
}

impl Scope {
    fn get(&self, name: &str) -> Option<&LocalInfo> {
        self.entries
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value)
    }

    fn get_mut(&mut self, name: &str) -> Option<&mut LocalInfo> {
        self.entries
            .iter_mut()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value)
    }

    fn contains(&self, name: &str) -> bool {
        self.entries.iter().any(|(key, _)| key == name)
    }

    fn insert(&mut self, name: String, local: LocalInfo) {
        self.entries.push((name, local));
    }
}

struct AssignTarget {
    ty: Type,
    root: Option<LocalInfo>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TypeContext {
    Value,
    Return,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum FieldMode {
    Read,
    Write,
}

const BUILTIN_NAMES: &[&str] = &["panic", "has"];
const BUILTIN_TYPE_NAMES: &[&str] = &["number", "string", "boolean", "void"];

fn is_builtin_name(name: &str) -> bool {
    BUILTIN_NAMES.contains(&name)
}

fn note(text: impl Into<String>) -> Option<Vec<String>> {
    Some(vec![text.into()])
}

fn immutable_note(kind: LocalKind) -> &'static str {
    match kind {
        LocalKind::Const => "declare it with `let` instead of `const` to allow assignment",
        LocalKind::Param => "function parameters are immutable",
        LocalKind::Loop => "loop variables declared with `const` are immutable",
        LocalKind::Match => "`match` pattern bindings are immutable",
        LocalKind::Let => "this binding is immutable",
    }
}

fn plural(count: usize, singular: &str, plural_form: Option<&str>) -> String {
    if count == 1 {
        singular.to_string()
    } else {
        plural_form
            .map(|value| value.to_string())
            .unwrap_or_else(|| format!("{}s", singular))
    }
}

fn type_argument_arity_message(owner: &str, expected: usize, found: usize) -> String {
    if expected == 0 {
        format!("{owner} expects no type arguments, found {found}")
    } else {
        format!(
            "{owner} expects {} {}, found {found}",
            expected,
            plural(expected, "type argument", None)
        )
    }
}

fn available_names(names: &[String]) -> String {
    names
        .iter()
        .map(|name| format!("`{name}`"))
        .collect::<Vec<_>>()
        .join(", ")
}

pub struct Checker {
    diagnostics: Vec<Diagnostic>,
    types: HashMap<usize, Type>,
    variant_uses: HashMap<usize, VariantUse>,
    enums: Vec<EnumInfo>,
    aliases: Vec<TypeAliasInfo>,
    functions: Vec<FunctionInfo>,
    scopes: Vec<Scope>,
    current_return: Type,
    current_type_env: TypeEnv,
    next_type_param_id: usize,
    loop_depth: usize,
    /// Scope-stack depth at the entry of each enclosing arrow function.
    closure_floors: Vec<usize>,
    /// `(binding_name, field_name)` pairs narrowed as present by `has(x.f)`.
    present_fields: HashSet<(String, String)>,
    in_async_fn: bool,
}

impl Checker {
    pub fn new() -> Self {
        Checker {
            diagnostics: Vec::new(),
            types: HashMap::new(),
            variant_uses: HashMap::new(),
            enums: Vec::new(),
            aliases: Vec::new(),
            functions: Vec::new(),
            scopes: Vec::new(),
            current_return: void_type(),
            current_type_env: HashMap::new(),
            next_type_param_id: 1,
            loop_depth: 0,
            closure_floors: Vec::new(),
            present_fields: HashSet::new(),
            in_async_fn: false,
        }
    }

    pub fn run(mut self, program: &Program) -> CheckResult {
        self.collect_types(program);
        self.resolve_enums();
        self.resolve_aliases();
        self.collect_functions(program);
        self.check_main(program);
        let functions = self.functions.clone();
        for info in &functions {
            if !info.is_extern {
                self.check_function(info);
            }
        }
        CheckResult {
            diagnostics: self.diagnostics,
            types: self.types,
            variant_uses: self.variant_uses,
        }
    }

    fn error(&mut self, code: &str, message: impl Into<String>, span: Span, notes: Option<Vec<String>>) {
        match notes {
            Some(notes) if !notes.is_empty() => {
                self.diagnostics.push(make_error_notes(code, message, span, notes));
            }
            _ => self.diagnostics.push(make_error(code, message, span)),
        }
    }

    fn warning(&mut self, code: &str, message: impl Into<String>, span: Span, notes: Option<Vec<String>>) {
        match notes {
            Some(notes) if !notes.is_empty() => {
                self.diagnostics.push(make_warning_notes(code, message, span, notes));
            }
            _ => self.diagnostics.push(make_warning(code, message, span)),
        }
    }

    fn create_type_params(
        &mut self,
        raw_params: &[TypeParam],
        owner_description: &str,
    ) -> (Vec<TypeParamInfo>, TypeEnv) {
        let mut type_params = Vec::new();
        let mut env = HashMap::new();
        for raw in raw_params {
            if BUILTIN_TYPE_NAMES.contains(&raw.name.as_str()) {
                self.error(
                    "E0230",
                    format!("type parameter `{}` cannot use a built-in type name", raw.name),
                    raw.name_span,
                    note("choose a different type parameter name"),
                );
                continue;
            }
            if env.contains_key(&raw.name) {
                self.error(
                    "E0216",
                    format!(
                        "duplicate type parameter `{}` in {}",
                        raw.name, owner_description
                    ),
                    raw.name_span,
                    note("each type parameter must have a unique name"),
                );
                continue;
            }
            let id = self.next_type_param_id;
            self.next_type_param_id += 1;
            type_params.push(TypeParamInfo {
                name: raw.name.clone(),
                name_span: raw.name_span,
                id,
            });
            env.insert(raw.name.clone(), type_param_type(id, raw.name.clone()));
        }
        (type_params, env)
    }

    fn collect_types(&mut self, program: &Program) {
        for decl in &program.decls {
            if matches!(decl, Decl::Function(_) | Decl::Extern(_)) {
                continue;
            }
            let name = decl.name().to_string();
            let name_span = decl.name_span();
            if is_builtin_name(&name) {
                self.error(
                    "E0225",
                    format!("`{name}` is a builtin and cannot be redeclared as a type"),
                    name_span,
                    note("rename this type"),
                );
                continue;
            }
            if self.aliases.iter().any(|info| info.decl.name == name)
                || self.enums.iter().any(|info| info.decl.name == name)
            {
                self.error(
                    "E0216",
                    format!("duplicate type declaration `{name}`"),
                    name_span,
                    note(format!("a type named `{name}` is already declared")),
                );
                continue;
            }
            match decl {
                Decl::TypeAlias(alias) => {
                    if alias.fields.is_empty() {
                        self.error(
                            "E0224",
                            format!("type `{name}` must declare at least one field"),
                            name_span,
                            None,
                        );
                    }
                    let owner = format!("type `{name}`");
                    let (type_params, env) = self.create_type_params(&alias.type_params, &owner);
                    self.aliases.push(TypeAliasInfo {
                        decl: alias.clone(),
                        type_params,
                        env,
                        state: AliasState::Unresolved,
                        ty: None,
                    });
                }
                Decl::Enum(enum_decl) => {
                    if enum_decl.variants.is_empty() {
                        self.error(
                            "E0224",
                            format!("enum `{name}` must declare at least one variant"),
                            name_span,
                            None,
                        );
                    }
                    let owner = format!("enum `{name}`");
                    let (type_params, env) = self.create_type_params(&enum_decl.type_params, &owner);
                    self.enums.push(EnumInfo {
                        decl: enum_decl.clone(),
                        type_params,
                        env,
                        variants: HashMap::new(),
                        order: Vec::new(),
                    });
                }
                Decl::Function(_) | Decl::Extern(_) => unreachable!(),
            }
        }
    }

    fn resolve_enums(&mut self) {
        for index in 0..self.enums.len() {
            let info = self.enums[index].clone();
            let mut variants: HashMap<String, VariantInfo> = HashMap::new();
            let mut order: Vec<VariantInfo> = Vec::new();
            for variant in &info.decl.variants {
                if variants.contains_key(&variant.name) {
                    self.error(
                        "E0216",
                        format!(
                            "duplicate variant `{}` in enum `{}`",
                            variant.name, info.decl.name
                        ),
                        variant.name_span,
                        note("each variant in an enum must have a unique name"),
                    );
                    continue;
                }
                let payload = variant
                    .payload
                    .iter()
                    .map(|ty| self.resolve_type_expr(ty, TypeContext::Value, &info.env))
                    .collect();
                let variant_info = VariantInfo {
                    name: variant.name.clone(),
                    payload,
                    decl: variant.clone(),
                };
                variants.insert(variant.name.clone(), variant_info.clone());
                order.push(variant_info);
            }
            self.enums[index].variants = variants;
            self.enums[index].order = order;
        }
    }

    fn resolve_aliases(&mut self) {
        for index in 0..self.aliases.len() {
            let span = self.aliases[index].decl.name_span;
            let _ = self.ensure_alias_resolved(index, span);
        }
    }

    fn ensure_alias_resolved(&mut self, index: usize, reference_span: Span) -> Type {
        match self.aliases[index].state {
            AliasState::Resolved => {
                return self.aliases[index].ty.clone().unwrap_or_else(error_type);
            }
            AliasState::Resolving => {
                let name = self.aliases[index].decl.name.clone();
                self.error(
                    "E0227",
                    format!("recursive type alias `{name}` is not supported"),
                    reference_span,
                    note("object types must have a finite, non-recursive shape"),
                );
                return error_type();
            }
            AliasState::Unresolved => {}
        }
        self.aliases[index].state = AliasState::Resolving;
        let info = self.aliases[index].clone();
        let mut seen = HashSet::new();
        let mut fields = Vec::new();
        for field in &info.decl.fields {
            if seen.contains(&field.name) {
                self.error(
                    "E0216",
                    format!(
                        "duplicate field `{}` in type `{}`",
                        field.name, info.decl.name
                    ),
                    field.name_span,
                    note("each field in a type must have a unique name"),
                );
                continue;
            }
            seen.insert(field.name.clone());
            let ty = self.resolve_type_expr(&field.ty, TypeContext::Value, &info.env);
            fields.push(ObjectFieldType {
                name: field.name.clone(),
                ty,
                readonly: field.readonly,
                optional: field.optional,
            });
        }
        let type_args = info
            .type_params
            .iter()
            .map(|param| type_param_type(param.id, param.name.clone()))
            .collect();
        let result = object_type(Some(info.decl.name.clone()), fields, type_args);
        self.aliases[index].ty = Some(result.clone());
        self.aliases[index].state = AliasState::Resolved;
        result
    }

    fn resolve_type_args(&mut self, type_args: &[TypeExpr], env: &TypeEnv) -> Vec<Type> {
        type_args
            .iter()
            .map(|arg| self.resolve_type_expr(arg, TypeContext::Value, env))
            .collect()
    }

    fn resolve_type_expr(&mut self, type_expr: &TypeExpr, context: TypeContext, env: &TypeEnv) -> Type {
        match type_expr {
            TypeExpr::Function(function) => {
                let params: Vec<Type> = function
                    .params
                    .iter()
                    .map(|param| self.resolve_type_expr(param, TypeContext::Value, env))
                    .collect();
                let ret = self.resolve_type_expr(&function.return_type, TypeContext::Return, env);
                if params.iter().any(|p| matches!(p, Type::Error)) || matches!(ret, Type::Error) {
                    error_type()
                } else {
                    Type::Function {
                        params,
                        ret: Box::new(ret),
                    }
                }
            }
            TypeExpr::Array(array) => {
                let element = self.resolve_type_expr(&array.element, TypeContext::Value, env);
                if matches!(element, Type::Error) {
                    error_type()
                } else {
                    array_of(element)
                }
            }
            TypeExpr::Named(named) => {
                let name = named.name.clone();
                if let Some(env_type) = env.get(&name) {
                    if !named.type_args.is_empty() {
                        self.error(
                            "E0228",
                            type_argument_arity_message(
                                &format!("type parameter `{name}`"),
                                0,
                                named.type_args.len(),
                            ),
                            named.span,
                            None,
                        );
                        return error_type();
                    }
                    return env_type.clone();
                }

                match name.as_str() {
                    "Promise" => {
                        if named.type_args.len() != 1 {
                            self.error(
                                "E0228",
                                type_argument_arity_message(
                                    "type `Promise`",
                                    1,
                                    named.type_args.len(),
                                ),
                                named.span,
                                None,
                            );
                            return error_type();
                        }
                        let inner = self.resolve_type_expr(&named.type_args[0], TypeContext::Return, env);
                        return promise_of(inner);
                    }
                    "number" | "string" | "boolean" | "void" => {
                        if !named.type_args.is_empty() {
                            self.error(
                                "E0228",
                                type_argument_arity_message(
                                    &format!("type `{name}`"),
                                    0,
                                    named.type_args.len(),
                                ),
                                named.span,
                                None,
                            );
                            return error_type();
                        }
                        match name.as_str() {
                            "number" => number_type(),
                            "string" => string_type(),
                            "boolean" => boolean_type(),
                            _ => {
                                if context == TypeContext::Return {
                                    void_type()
                                } else {
                                    self.error(
                                        "E0223",
                                        "`void` is only allowed as a function return type",
                                        named.span,
                                        note("use `number`, `string`, `boolean`, an array type, or a declared type or enum here"),
                                    );
                                    error_type()
                                }
                            }
                        }
                    }
                    _ => {
                        if let Some(enum_index) = self.enums.iter().position(|info| info.decl.name == name) {
                            let info = self.enums[enum_index].clone();
                            let args = self.resolve_type_args(&named.type_args, env);
                            if args.len() != info.type_params.len() {
                                self.error(
                                    "E0228",
                                    type_argument_arity_message(
                                        &format!("type `{name}`"),
                                        info.type_params.len(),
                                        args.len(),
                                    ),
                                    named.span,
                                    None,
                                );
                                return error_type();
                            }
                            if args.iter().any(|arg| matches!(arg, Type::Error)) {
                                return error_type();
                            }
                            return enum_type(info.decl.name, args);
                        }
                        if let Some(alias_index) = self.aliases.iter().position(|info| info.decl.name == name) {
                            let alias_info = self.aliases[alias_index].clone();
                            let args = self.resolve_type_args(&named.type_args, env);
                            if args.len() != alias_info.type_params.len() {
                                self.error(
                                    "E0228",
                                    type_argument_arity_message(
                                        &format!("type `{name}`"),
                                        alias_info.type_params.len(),
                                        args.len(),
                                    ),
                                    named.span,
                                    None,
                                );
                                return error_type();
                            }
                            if args.iter().any(|arg| matches!(arg, Type::Error)) {
                                return error_type();
                            }
                            let template = self.ensure_alias_resolved(alias_index, named.span);
                            if matches!(template, Type::Error) {
                                return error_type();
                            }
                            if alias_info.type_params.is_empty() {
                                return template;
                            }
                            let mut mapping = HashMap::new();
                            for (index, param) in alias_info.type_params.iter().enumerate() {
                                if let Some(arg) = args.get(index) {
                                    mapping.insert(param.id, arg.clone());
                                }
                            }
                            return substitute_type(&template, &mapping);
                        }
                        self.error("E0202", format!("unknown type `{name}`"), named.span, None);
                        error_type()
                    }
                }
            }
        }
    }

    fn is_extern_boundary_type(ty: &Type, allow_void: bool) -> bool {
        match ty {
            Type::Number | Type::String | Type::Boolean | Type::Error => true,
            Type::Void => allow_void,
            Type::Array(elem) => Self::is_extern_boundary_type(elem, false),
            Type::Object { fields, .. } => fields
                .iter()
                .all(|f| Self::is_extern_boundary_type(&f.ty, false)),
            _ => false,
        }
    }

    fn collect_functions(&mut self, program: &Program) {
        for decl in &program.decls {
            match decl {
                Decl::Function(function) => {
                    let name = function.name.clone();
                    if is_builtin_name(&name) {
                        self.error(
                            "E0225",
                            format!("`{name}` is a builtin and cannot be redeclared"),
                            function.name_span,
                            note("rename this function"),
                        );
                        continue;
                    }
                    if self.functions.iter().any(|info| info.decl.name == name) {
                        self.error(
                            "E0216",
                            format!("duplicate function `{name}`"),
                            function.name_span,
                            note(format!("a function named `{name}` is already defined")),
                        );
                        continue;
                    }
                    let owner = format!("function `{name}`");
                    let (type_params, env) = self.create_type_params(&function.type_params, &owner);
                    let params = function
                        .params
                        .iter()
                        .map(|param| ParamInfo {
                            decl: param.clone(),
                            ty: self.resolve_type_expr(&param.ty, TypeContext::Value, &env),
                        })
                        .collect();
                    let (return_type, return_type_span) =
                        if let Some(return_type) = &function.return_type {
                            let resolved =
                                self.resolve_type_expr(return_type, TypeContext::Return, &env);
                            if function.is_async
                                && !matches!(resolved, Type::Promise(_) | Type::Error)
                            {
                                self.error(
                                    "E0241",
                                    format!(
                                        "async function `{}` must return `Promise<T>`, found `{}`",
                                        function.name,
                                        type_to_string(&resolved)
                                    ),
                                    return_type.span(),
                                    note(format!(
                                        "wrap the return type as `Promise<{}>`",
                                        type_to_string(&resolved)
                                    )),
                                );
                                (error_type(), return_type.span())
                            } else {
                                (resolved, return_type.span())
                            }
                        } else if function.is_async {
                            (promise_of(void_type()), function.name_span)
                        } else {
                            (void_type(), function.name_span)
                        };
                    self.functions.push(FunctionInfo {
                        decl: function.clone(),
                        is_extern: false,
                        type_params,
                        env,
                        params,
                        return_type,
                        return_type_span,
                    });
                }
                Decl::Extern(ext) => {
                    let name = ext.name.clone();
                    if is_builtin_name(&name) {
                        self.error(
                            "E0225",
                            format!("`{name}` is a builtin and cannot be redeclared"),
                            ext.name_span,
                            note("rename this extern function"),
                        );
                        continue;
                    }
                    if self.functions.iter().any(|info| info.decl.name == name) {
                        self.error(
                            "E0216",
                            format!("duplicate function `{name}`"),
                            ext.name_span,
                            note(format!("a function named `{name}` is already defined")),
                        );
                        continue;
                    }
                    let env = HashMap::new();
                    let params: Vec<ParamInfo> = ext
                        .params
                        .iter()
                        .map(|param| {
                            let ty = self.resolve_type_expr(&param.ty, TypeContext::Value, &env);
                            if !Self::is_extern_boundary_type(&ty, false) {
                                self.error(
                                    "E0201",
                                    format!(
                                        "extern parameter type `{}` is not supported at the JS boundary",
                                        type_to_string(&ty)
                                    ),
                                    param.ty.span(),
                                    note("extern boundaries allow primitives, arrays, and plain object types"),
                                );
                            }
                            ParamInfo {
                                decl: param.clone(),
                                ty,
                            }
                        })
                        .collect();
                    let return_type =
                        self.resolve_type_expr(&ext.return_type, TypeContext::Return, &env);
                    if !Self::is_extern_boundary_type(&return_type, true) {
                        self.error(
                            "E0201",
                            format!(
                                "extern return type `{}` is not supported at the JS boundary",
                                type_to_string(&return_type)
                            ),
                            ext.return_type.span(),
                            note("extern boundaries allow primitives, `void`, arrays, and plain object types"),
                        );
                    }
                    let synth_decl = FunctionDecl {
                        kind: "function",
                        exported: ext.exported,
                        is_async: false,
                        name: ext.name.clone(),
                        name_span: ext.name_span,
                        type_params: Vec::new(),
                        params: ext.params.clone(),
                        return_type: Some(ext.return_type.clone()),
                        body: Block {
                            kind: "block",
                            statements: Vec::new(),
                            span: ext.span,
                        },
                        span: ext.span,
                    };
                    self.functions.push(FunctionInfo {
                        decl: synth_decl,
                        is_extern: true,
                        type_params: Vec::new(),
                        env,
                        params,
                        return_type,
                        return_type_span: ext.return_type.span(),
                    });
                }
                _ => {}
            }
        }
    }

    fn check_main(&mut self, program: &Program) {
        let Some(index) = self.functions.iter().position(|info| info.decl.name == "main") else {
            let span = program
                .decls
                .first()
                .map(|decl| decl.span())
                .unwrap_or(program.span);
            self.error(
                "E0217",
                "program must define `function main()`",
                span,
                note("add `function main(): void { ... }` as the entry point"),
            );
            return;
        };
        let main = self.functions[index].clone();
        if !main.type_params.is_empty() {
            self.error(
                "E0217",
                "`main` cannot declare type parameters",
                main.type_params[0].name_span,
                note("remove the `<...>` type parameter list from `main`"),
            );
        }
        if !main.params.is_empty() {
            self.error(
                "E0217",
                "`main` cannot take parameters",
                main.params[0].decl.span,
                note("define `main` as `function main(): void { ... }`"),
            );
        }
        let valid_main_ret = if main.decl.is_async {
            matches!(&main.return_type, Type::Promise(inner) if matches!(inner.as_ref(), Type::Void | Type::Error))
                || matches!(main.return_type, Type::Error)
        } else {
            matches!(main.return_type, Type::Void | Type::Error)
        };
        if !valid_main_ret {
            self.error(
                "E0217",
                if main.decl.is_async {
                    "`async main` must return `Promise<void>`"
                } else {
                    "`main` must return `void`"
                },
                main.return_type_span,
                note("remove the `: ...` return type from `main`"),
            );
        }
    }

    fn push_scope(&mut self) {
        self.scopes.push(Scope::default());
    }

    fn pop_scope(&mut self) {
        let Some(scope) = self.scopes.pop() else {
            return;
        };
        for (_, local) in &scope.entries {
            self.report_scope_local(local);
        }
    }

    fn report_scope_local(&mut self, local: &LocalInfo) {
        if local.kind == LocalKind::Let && !local.mutated {
            self.warning(
                "W0302",
                format!(
                    "variable `{}` is declared with `let` but never reassigned",
                    local.name
                ),
                local.declared_span,
                note("use `const` instead"),
            );
        }
        if !local.used && !local.name.starts_with('_') {
            let noun = match local.kind {
                LocalKind::Param => "parameter",
                LocalKind::Loop => "loop variable",
                LocalKind::Match => "pattern binding",
                _ => "variable",
            };
            self.warning(
                "W0301",
                format!("unused {noun} `{}`", local.name),
                local.declared_span,
                note(format!(
                    "prefix it with `_` (for example `_{}`) to silence this warning",
                    local.name
                )),
            );
        }
    }

    /// Closures may only capture immutable bindings from enclosing scopes.
    fn check_capture(&mut self, name: &str, span: Span) {
        let Some(&floor) = self.closure_floors.last() else {
            return;
        };
        let Some(index) = self.scopes.iter().rposition(|scope| scope.contains(name)) else {
            return;
        };
        if index >= floor {
            return;
        }
        let mutable = self.scopes[index].get(name).is_some_and(|local| local.mutable);
        if mutable {
            self.error(
                "E0232",
                format!("closure cannot capture mutable binding `{name}`"),
                span,
                note("declare it with `const`, or pass the value as an argument"),
            );
        }
    }

    fn infer_arrow(&mut self, expr: &ArrowExpr) -> Type {
        let env = self.current_type_env.clone();
        let params: Vec<Type> = expr
            .params
            .iter()
            .map(|param| self.resolve_type_expr(&param.ty, TypeContext::Value, &env))
            .collect();
        let ret = self.resolve_type_expr(&expr.return_type, TypeContext::Return, &env);

        let saved_return = std::mem::replace(&mut self.current_return, ret.clone());
        let saved_loop_depth = std::mem::replace(&mut self.loop_depth, 0);
        self.closure_floors.push(self.scopes.len());
        self.push_scope();
        for (param, ty) in expr.params.iter().zip(params.iter()) {
            self.declare_param(param, ty.clone());
        }
        let body_type = match expr.body.statements.first() {
            // `=> expr` with a `void` return type runs `expr` for its effect.
            Some(Stmt::Return(ReturnStmt {
                value: Some(value), ..
            })) if expr.expression_body && matches!(ret, Type::Void) => {
                let value_type = self.check_expr(value, None);
                if matches!(value_type, Type::Never) {
                    never_type()
                } else {
                    void_type()
                }
            }
            _ => self.check_block(&expr.body, false),
        };
        self.pop_scope();
        self.closure_floors.pop();
        self.current_return = saved_return;
        self.loop_depth = saved_loop_depth;

        let signature_error =
            params.iter().any(|p| matches!(p, Type::Error)) || matches!(ret, Type::Error);
        if !signature_error
            && !matches!(ret, Type::Void)
            && !matches!(body_type, Type::Never | Type::Error)
        {
            let end = expr.body.span.end;
            self.error(
                "E0211",
                format!(
                    "arrow function must return a value of type `{}` on all paths",
                    type_to_string(&ret)
                ),
                Span {
                    start: expr.body.span.start.max(end.saturating_sub(1)),
                    end,
                },
                note("add a `return` statement on every path"),
            );
        }
        if signature_error {
            return error_type();
        }
        Type::Function {
            params,
            ret: Box::new(ret),
        }
    }

    fn lookup_local(&self, name: &str) -> Option<LocalInfo> {
        for scope in self.scopes.iter().rev() {
            if let Some(local) = scope.get(name) {
                return Some(local.clone());
            }
        }
        None
    }

    fn mark_local_used(&mut self, name: &str) {
        for scope in self.scopes.iter_mut().rev() {
            if let Some(local) = scope.get_mut(name) {
                local.used = true;
                return;
            }
        }
    }

    fn mark_local_mutated(&mut self, name: &str) {
        for scope in self.scopes.iter_mut().rev() {
            if let Some(local) = scope.get_mut(name) {
                local.mutated = true;
                return;
            }
        }
    }

    fn declare_local(
        &mut self,
        name: String,
        name_span: Span,
        ty: Type,
        mutable: bool,
        kind: LocalKind,
    ) {
        if is_builtin_name(&name) {
            self.error(
                "E0225",
                format!("`{name}` is a builtin and cannot be redeclared or shadowed"),
                name_span,
                note("rename this binding"),
            );
            return;
        }
        let duplicate = self
            .scopes
            .last()
            .is_some_and(|scope| scope.contains(&name));
        if duplicate {
            self.error(
                "E0216",
                format!("`{name}` is already declared in this scope"),
                name_span,
                note("a binding with this name already exists in the current scope"),
            );
            return;
        }
        let shadowed = self.scopes.len() > 1
            && self.scopes[..self.scopes.len() - 1]
                .iter()
                .any(|scope| scope.contains(&name));
        if shadowed {
            self.error(
                "E0239",
                format!("`{name}` shadows a binding from an outer scope"),
                name_span,
                note("rename this binding to avoid shadowing"),
            );
            return;
        }
        let local = LocalInfo {
            name: name.clone(),
            ty,
            mutable,
            kind,
            declared_span: name_span,
            used: false,
            mutated: false,
        };
        if let Some(scope) = self.scopes.last_mut() {
            scope.insert(name, local);
        }
    }

    fn declare_param(&mut self, param: &Param, ty: Type) {
        if let Some(pattern) = &param.pattern {
            self.bind_binding_pattern(pattern, ty, false, LocalKind::Param);
        } else {
            self.declare_local(
                param.name.clone(),
                param.name_span,
                ty,
                false,
                LocalKind::Param,
            );
        }
    }

    fn bind_binding_pattern(
        &mut self,
        pattern: &BindingPattern,
        ty: Type,
        mutable: bool,
        kind: LocalKind,
    ) {
        match pattern {
            BindingPattern::Identifier(id) => {
                self.declare_local(id.name.clone(), id.span, ty, mutable, kind);
            }
            BindingPattern::Object(obj) => {
                let Type::Object { fields, .. } = &ty else {
                    if !matches!(ty, Type::Error | Type::Never) {
                        self.error(
                            "E0201",
                            format!(
                                "cannot destructure non-object type `{}` as an object",
                                type_to_string(&ty)
                            ),
                            obj.span,
                            None,
                        );
                    }
                    return;
                };
                for field in &obj.fields {
                    if let Some(field_info) = fields.iter().find(|f| f.name == field.name) {
                        if field_info.optional {
                            self.error(
                                "E0237",
                                format!(
                                    "cannot destructure optional field `{}` directly",
                                    field.name
                                ),
                                field.name_span,
                                note("check presence with `has(...)` or match on `{ ... }`"),
                            );
                            self.bind_binding_pattern(
                                &field.pattern,
                                error_type(),
                                mutable,
                                kind,
                            );
                        } else {
                            self.bind_binding_pattern(
                                &field.pattern,
                                field_info.ty.clone(),
                                mutable,
                                kind,
                            );
                        }
                    } else {
                        self.error(
                            "E0207",
                            format!(
                                "type `{}` has no field `{}`",
                                type_to_string(&ty),
                                field.name
                            ),
                            field.name_span,
                            None,
                        );
                        self.bind_binding_pattern(&field.pattern, error_type(), mutable, kind);
                    }
                }
            }
            BindingPattern::Array(arr) => {
                let Type::Array(element) = &ty else {
                    if !matches!(ty, Type::Error | Type::Never) {
                        self.error(
                            "E0201",
                            format!(
                                "cannot destructure non-array type `{}` as an array",
                                type_to_string(&ty)
                            ),
                            arr.span,
                            None,
                        );
                    }
                    return;
                };
                for elem in &arr.elements {
                    self.bind_binding_pattern(elem, element.as_ref().clone(), mutable, kind);
                }
            }
        }
    }

    fn check_function(&mut self, info: &FunctionInfo) {
        self.scopes = Vec::new();
        self.loop_depth = 0;
        self.closure_floors.clear();
        self.present_fields.clear();
        self.in_async_fn = info.decl.is_async;
        let expected_body_return = if info.decl.is_async {
            match &info.return_type {
                Type::Promise(inner) => (**inner).clone(),
                other => other.clone(),
            }
        } else {
            info.return_type.clone()
        };
        self.current_return = expected_body_return.clone();
        self.current_type_env = info.env.clone();
        self.push_scope();
        for param in &info.params {
            self.declare_param(&param.decl, param.ty.clone());
        }
        let body_type = self.check_block(&info.decl.body, false);
        self.pop_scope();
        self.in_async_fn = false;

        if matches!(expected_body_return, Type::Error)
            || matches!(body_type, Type::Never)
            || matches!(body_type, Type::Error)
        {
            return;
        }
        if matches!(expected_body_return, Type::Void) {
            return;
        }
        let end = info.decl.body.span.end;
        self.error(
            "E0211",
            format!(
                "function `{}` must return a value of type `{}` on all paths",
                info.decl.name,
                type_to_string(&expected_body_return)
            ),
            Span {
                start: info.decl.body.span.start.max(end.saturating_sub(1)),
                end,
            },
            note("add a `return` statement on every path"),
        );
    }

    fn check_block(&mut self, block: &Block, push_scope: bool) -> Type {
        if push_scope {
            self.push_scope();
        }
        let mut diverged = false;
        let mut unreachable_reported = false;
        for stmt in &block.statements {
            if diverged && !unreachable_reported {
                self.warning(
                    "W0303",
                    "unreachable code",
                    stmt.span(),
                    note("any statements after this point are never executed"),
                );
                unreachable_reported = true;
            }
            let stmt_type = self.check_stmt(stmt);
            if matches!(stmt_type, Type::Never) {
                diverged = true;
            }
        }
        if push_scope {
            self.pop_scope();
        }
        if diverged {
            never_type()
        } else {
            void_type()
        }
    }

    fn check_stmt(&mut self, stmt: &Stmt) -> Type {
        match stmt {
            Stmt::Var(var) => self.check_var_decl(var),
            Stmt::Return(ret) => self.check_return(ret),
            Stmt::If(if_stmt) => self.check_if_stmt(if_stmt),
            Stmt::While(while_stmt) => self.check_while_stmt(while_stmt),
            Stmt::For(for_stmt) => self.check_for_stmt(for_stmt),
            Stmt::ForOf(for_of) => self.check_for_of_stmt(for_of),
            Stmt::Break(break_stmt) => {
                if self.loop_depth == 0 {
                    self.error(
                        "E0215",
                        "`break` can only be used inside a loop",
                        break_stmt.span,
                        note("this statement is not inside a `for` or `while` loop"),
                    );
                    return error_type();
                }
                never_type()
            }
            Stmt::Continue(continue_stmt) => {
                if self.loop_depth == 0 {
                    self.error(
                        "E0215",
                        "`continue` can only be used inside a loop",
                        continue_stmt.span,
                        note("this statement is not inside a `for` or `while` loop"),
                    );
                    return error_type();
                }
                never_type()
            }
            Stmt::Block(block_stmt) => self.check_block(&block_stmt.block, true),
            Stmt::Expr(expr_stmt) => {
                let ty = self.check_expr(&expr_stmt.expr, None);
                if matches!(ty, Type::Never) {
                    never_type()
                } else {
                    void_type()
                }
            }
        }
    }

    fn check_var_decl(&mut self, stmt: &VarDeclStmt) -> Type {
        let mut declared_type = None;
        if let Some(annotation) = &stmt.type_annotation {
            let env = self.current_type_env.clone();
            declared_type = Some(self.resolve_type_expr(annotation, TypeContext::Value, &env));
        }
        let expected = declared_type
            .as_ref()
            .filter(|ty| !matches!(ty, Type::Error))
            .cloned();
        let init_type = self.check_expr(&stmt.init, expected);

        let binding_label = if stmt.name.is_empty() {
            "pattern"
        } else {
            stmt.name.as_str()
        };
        let variable_type;
        if matches!(init_type, Type::Void)
            && !matches!(declared_type.as_ref(), Some(Type::Error))
        {
            self.error(
                "E0223",
                format!("cannot bind a `void` value to `{binding_label}`"),
                stmt.init.span(),
                note("variable initializers must produce a value"),
            );
            variable_type = error_type();
        } else if let Some(declared) = declared_type {
            variable_type = declared;
        } else {
            variable_type = init_type.clone();
        }

        let mutable = stmt.decl_kind == DeclKind::Let;
        let local_kind = if mutable {
            LocalKind::Let
        } else {
            LocalKind::Const
        };
        if let Some(pattern) = &stmt.pattern {
            self.bind_binding_pattern(pattern, variable_type, mutable, local_kind);
        } else {
            self.declare_local(
                stmt.name.clone(),
                stmt.name_span,
                variable_type,
                mutable,
                local_kind,
            );
        }
        if matches!(init_type, Type::Never) {
            never_type()
        } else {
            void_type()
        }
    }

    fn check_return(&mut self, stmt: &ReturnStmt) -> Type {
        let Some(value) = &stmt.value else {
            if !matches!(self.current_return, Type::Void | Type::Error) {
                self.error(
                    "E0201",
                    format!(
                        "missing return value: expected `{}`",
                        type_to_string(&self.current_return)
                    ),
                    stmt.span,
                    note("add a value after `return`, or change the function to return `void`"),
                );
            }
            return never_type();
        };

        if matches!(self.current_return, Type::Void) {
            let _ = self.check_expr(value, None);
            self.error(
                "E0201",
                "cannot return a value from a function that returns `void`",
                value.span(),
                note("write `return;` or give the function a non-void return type"),
            );
            return never_type();
        }

        if matches!(self.current_return, Type::Error) {
            let _ = self.check_expr(value, None);
            return never_type();
        }

        let expected = self.current_return.clone();
        let _ = self.check_expr(value, Some(expected));
        never_type()
    }

    fn collect_has_narrowings(expr: &Expr, positive: bool, out: &mut Vec<(String, String)>) {
        match expr {
            Expr::Call(call) if positive => {
                if let Expr::Identifier(callee) = call.callee.as_ref() {
                    if callee.name == "has" && call.args.len() == 1 {
                        if let Expr::Field(field) = &call.args[0] {
                            if let Expr::Identifier(obj) = field.object.as_ref() {
                                out.push((obj.name.clone(), field.field.clone()));
                            }
                        }
                    }
                }
            }
            Expr::Unary(unary) if unary.op == UnaryOperator::Bang => {
                Self::collect_has_narrowings(&unary.operand, !positive, out);
            }
            Expr::Binary(binary) if positive && binary.op == BinaryOperator::And => {
                Self::collect_has_narrowings(&binary.left, true, out);
                Self::collect_has_narrowings(&binary.right, true, out);
            }
            Expr::Binary(binary) if !positive && binary.op == BinaryOperator::Or => {
                Self::collect_has_narrowings(&binary.left, false, out);
                Self::collect_has_narrowings(&binary.right, false, out);
            }
            _ => {}
        }
    }

    fn check_if_stmt(&mut self, stmt: &IfStmt) -> Type {
        let condition_type = self.check_expr(&stmt.condition, Some(boolean_type()));
        let mut then_narrow = Vec::new();
        Self::collect_has_narrowings(&stmt.condition, true, &mut then_narrow);
        let saved_present = self.present_fields.clone();
        for pair in then_narrow {
            self.present_fields.insert(pair);
        }
        let then_type = self.check_block(&stmt.then_branch, true);
        self.present_fields = saved_present.clone();

        let mut else_type = void_type();
        if let Some(else_branch) = &stmt.else_branch {
            let mut else_narrow = Vec::new();
            Self::collect_has_narrowings(&stmt.condition, false, &mut else_narrow);
            for pair in else_narrow {
                self.present_fields.insert(pair);
            }
            else_type = match else_branch.as_ref() {
                ElseBranch::Block(block) => self.check_block(block, true),
                ElseBranch::If(if_stmt) => self.check_if_stmt(if_stmt),
            };
            self.present_fields = saved_present;
        }
        if matches!(condition_type, Type::Never) {
            return never_type();
        }
        if stmt.else_branch.is_none() {
            return void_type();
        }
        if matches!(then_type, Type::Never) && matches!(else_type, Type::Never) {
            never_type()
        } else {
            void_type()
        }
    }

    fn check_while_stmt(&mut self, stmt: &WhileStmt) -> Type {
        self.loop_depth += 1;
        let condition_type = self.check_expr(&stmt.condition, Some(boolean_type()));
        let _ = self.check_block(&stmt.body, true);
        self.loop_depth -= 1;
        if matches!(condition_type, Type::Never) {
            never_type()
        } else {
            void_type()
        }
    }

    fn check_for_stmt(&mut self, stmt: &ForStmt) -> Type {
        self.push_scope();
        let mut init_type = void_type();
        if let Some(init) = &stmt.init {
            init_type = match init.as_ref() {
                ForInit::Var(var) => self.check_var_decl(var),
                ForInit::Expr(expr) => self.check_expr(expr, None),
            };
        }
        self.loop_depth += 1;
        let mut condition_type: Option<Type> = None;
        if let Some(condition) = &stmt.condition {
            condition_type = Some(self.check_expr(condition, Some(boolean_type())));
        }
        if let Some(update) = &stmt.update {
            let _ = self.check_expr(update, None);
        }
        let _ = self.check_block(&stmt.body, true);
        self.loop_depth -= 1;
        self.pop_scope();

        if matches!(init_type, Type::Never)
            || condition_type.as_ref().is_some_and(|ty| matches!(ty, Type::Never))
        {
            never_type()
        } else {
            void_type()
        }
    }

    fn check_for_of_stmt(&mut self, stmt: &ForOfStmt) -> Type {
        let iterable_type = self.check_expr(&stmt.iterable, None);
        let mut element_type = error_type();

        if let Type::Array(element) = &iterable_type {
            if !matches!(element.as_ref(), Type::Error) {
                element_type = element.as_ref().clone();
            }
        } else if !matches!(iterable_type, Type::Error | Type::Never) {
            self.error(
                "E0214",
                format!(
                    "`for...of` loops iterate over arrays, found `{}`",
                    type_to_string(&iterable_type)
                ),
                stmt.iterable.span(),
                note("write `for (const item of array) { ... }`"),
            );
        }

        self.push_scope();
        if let Some(pattern) = &stmt.pattern {
            self.bind_binding_pattern(
                pattern,
                element_type,
                stmt.decl_kind == DeclKind::Let,
                LocalKind::Loop,
            );
        } else {
            self.declare_local(
                stmt.name.clone(),
                stmt.name_span,
                element_type,
                stmt.decl_kind == DeclKind::Let,
                LocalKind::Loop,
            );
        }
        self.loop_depth += 1;
        let _ = self.check_block(&stmt.body, true);
        self.loop_depth -= 1;
        self.pop_scope();

        if matches!(iterable_type, Type::Never) {
            never_type()
        } else {
            void_type()
        }
    }

    fn check_expr(&mut self, expr: &Expr, expected: Option<Type>) -> Type {
        let actual = self.infer_expr(expr, expected.clone());
        let result = match &expected {
            None => actual,
            Some(expected) if matches!(expected, Type::Error) => actual,
            Some(expected) => {
                if is_assignable(&actual, expected) {
                    actual
                } else {
                    self.error(
                        "E0201",
                        format!(
                            "expected `{}`, found `{}`",
                            type_to_string(expected),
                            type_to_string(&actual)
                        ),
                        expr.span(),
                        None,
                    );
                    expected.clone()
                }
            }
        };
        self.types.insert(expr.id(), result.clone());
        result
    }

    fn infer_expr(&mut self, expr: &Expr, expected: Option<Type>) -> Type {
        match expr {
            Expr::Number(_) => number_type(),
            Expr::String(_) => string_type(),
            Expr::Boolean(_) => boolean_type(),
            Expr::Identifier(identifier) => self.infer_identifier(identifier),
            Expr::Array(array) => self.infer_array(array, expected),
            Expr::Object(object) => self.infer_object_literal(object, expected),
            Expr::Unary(unary) => self.infer_unary(unary),
            Expr::Update(update) => self.infer_update(update),
            Expr::Binary(binary) => self.infer_binary(binary),
            Expr::Conditional(conditional) => self.infer_conditional(conditional, expected),
            Expr::Assign(assign) => self.infer_assign(assign),
            Expr::Call(call) => self.infer_call(call, expected),
            Expr::Field(field) => self.infer_field(field, expected),
            Expr::Index(index) => self.infer_index(index),
            Expr::Match(match_expr) => self.infer_match(match_expr, expected),
            Expr::Arrow(arrow) => self.infer_arrow(arrow),
            Expr::Template(template) => self.infer_template(template),
            Expr::Await(await_expr) => {
                if !self.in_async_fn {
                    self.error(
                        "E0240",
                        "`await` can only be used inside an `async` function",
                        await_expr.span,
                        note("mark the enclosing function as `async function`"),
                    );
                }
                let inner_ty = self.check_expr(&await_expr.expr, None);
                match inner_ty {
                    Type::Promise(t) => *t,
                    Type::Error => error_type(),
                    other => {
                        self.error(
                            "E0201",
                            format!(
                                "cannot `await` value of type `{}`",
                                type_to_string(&other)
                            ),
                            await_expr.expr.span(),
                            note("`await` expects a `Promise<T>`"),
                        );
                        error_type()
                    }
                }
            }
        }
    }

    fn infer_template(&mut self, expr: &TemplateLiteral) -> Type {
        for sub in &expr.expressions {
            let ty = self.check_expr(sub, None);
            if !matches!(
                ty,
                Type::String | Type::Number | Type::Boolean | Type::Never | Type::Error
            ) {
                self.error(
                    "E0201",
                    format!(
                        "template interpolation requires `string`, `number`, or `boolean`, found `{}`",
                        type_to_string(&ty)
                    ),
                    sub.span(),
                    None,
                );
            }
        }
        string_type()
    }

    fn report_name_not_value(&mut self, name: &str, span: Span) {
        if is_builtin_name(name) {
            self.error(
                "E0226",
                format!("builtin `{name}` can only be used in a call"),
                span,
                None,
            );
            return;
        }
        if self.functions.iter().any(|info| info.decl.name == name) {
            self.error(
                "E0226",
                format!("function `{name}` can only be used in a call"),
                span,
                note("functions are not first-class values in TiedScript"),
            );
            return;
        }
        if self.enums.iter().any(|info| info.decl.name == name) {
            self.error(
                "E0226",
                format!("enum `{name}` cannot be used as a value"),
                span,
                note(format!("write an enum variant such as `{name}.Variant`")),
            );
            return;
        }
        if self.aliases.iter().any(|info| info.decl.name == name) {
            self.error(
                "E0226",
                format!("type `{name}` is not a value"),
                span,
                note("type aliases describe object shapes; write an object literal `{ ... }` instead"),
            );
            return;
        }
        self.error(
            "E0200",
            format!("unknown name `{name}`"),
            span,
            note("no variable, function, builtin, or type with this name is in scope"),
        );
    }

    fn infer_identifier(&mut self, expr: &IdentifierExpr) -> Type {
        if let Some(local) = self.lookup_local(&expr.name) {
            self.mark_local_used(&expr.name);
            self.check_capture(&expr.name, expr.span);
            return local.ty;
        }
        if let Some(function) = self
            .functions
            .iter()
            .find(|info| info.decl.name == expr.name)
            .cloned()
        {
            if !function.type_params.is_empty() {
                self.error(
                    "E0226",
                    format!("generic function `{}` cannot be used as a value", expr.name),
                    expr.span,
                    note("call it directly so its type arguments can be inferred"),
                );
                return error_type();
            }
            if matches!(function.return_type, Type::Error)
                || function.params.iter().any(|param| matches!(param.ty, Type::Error))
            {
                return error_type();
            }
            return Type::Function {
                params: function.params.iter().map(|param| param.ty.clone()).collect(),
                ret: Box::new(function.return_type.clone()),
            };
        }
        self.report_name_not_value(&expr.name, expr.span);
        error_type()
    }

    fn infer_array(&mut self, expr: &ArrayLiteral, expected: Option<Type>) -> Type {
        let expected_array = match expected {
            Some(Type::Array(element)) => Some(element.as_ref().clone()),
            _ => None,
        };

        if expr.elements.is_empty() {
            if let Some(element) = expected_array {
                if matches!(element, Type::Error) {
                    return error_type();
                }
                return array_of(element);
            }
            self.error(
                "E0222",
                "cannot infer the element type of an empty array literal",
                expr.span,
                note("add a type annotation, for example `const xs: number[] = []`"),
            );
            return error_type();
        }

        let mut saw_never = false;

        if let Some(element_type) = expected_array {
            let mut any_error = false;
            for element in &expr.elements {
                let expected_element = if matches!(element_type, Type::Error) {
                    None
                } else {
                    Some(element_type.clone())
                };
                let checked = self.check_expr(element, expected_element);
                if matches!(checked, Type::Never) {
                    saw_never = true;
                }
                if matches!(checked, Type::Error) {
                    any_error = true;
                }
            }
            if saw_never {
                return never_type();
            }
            if any_error {
                return error_type();
            }
            return array_of(element_type);
        }

        let mut element_type: Option<Type> = None;
        let mut any_error = false;
        for element in &expr.elements {
            let current = self.check_expr(element, None);
            if matches!(current, Type::Never) {
                saw_never = true;
                continue;
            }
            if matches!(current, Type::Error) {
                any_error = true;
                continue;
            }
            if element_type.is_none() {
                element_type = Some(current);
            } else {
                element_type = Some(self.unify(
                    element_type.unwrap(),
                    current,
                    element.span(),
                    "array elements have incompatible types",
                ));
            }
        }

        if saw_never {
            return never_type();
        }
        if any_error || element_type.is_none() {
            return error_type();
        }
        array_of(element_type.unwrap())
    }

    fn infer_object_literal(&mut self, expr: &ObjectLiteral, expected: Option<Type>) -> Type {
        let expected_object = match expected {
            Some(Type::Object {
                name,
                type_args,
                fields,
            }) => Some((name, type_args, fields)),
            _ => None,
        };

        if let Some((_name, type_args, expected_fields)) = expected_object {
            let seen: HashSet<String> = HashSet::new();
            let mut seen = seen;
            let mut saw_never = false;
            for field in &expr.fields {
                let field_info = expected_fields
                    .iter()
                    .find(|item| item.name == field.name)
                    .cloned();
                let Some(field_info) = field_info else {
                    let expected_type = Type::Object {
                        name: _name.clone(),
                        type_args: type_args.clone(),
                        fields: expected_fields.clone(),
                    };
                    let notes = if !expected_fields.is_empty() {
                        Some(vec![format!(
                            "available fields: {}",
                            expected_fields
                                .iter()
                                .map(|item| format!("`{}`", item.name))
                                .collect::<Vec<_>>()
                                .join(", ")
                        )])
                    } else {
                        None
                    };
                    self.error(
                        "E0207",
                        format!(
                            "type `{}` has no field `{}`",
                            type_to_string(&expected_type),
                            field.name
                        ),
                        field.name_span,
                        notes,
                    );
                    let _ = self.check_expr(&field.value, None);
                    continue;
                };
                let expected_field = if matches!(field_info.ty, Type::Error) {
                    None
                } else {
                    Some(field_info.ty.clone())
                };
                if seen.contains(&field.name) {
                    self.error(
                        "E0208",
                        format!("field `{}` is specified more than once", field.name),
                        field.name_span,
                        note("remove the duplicate field from the object literal"),
                    );
                    let _ = self.check_expr(&field.value, expected_field);
                    continue;
                }
                seen.insert(field.name.clone());
                let value_type = self.check_expr(&field.value, expected_field);
                if matches!(value_type, Type::Never) {
                    saw_never = true;
                }
            }

            let missing: Vec<&ObjectFieldType> = expected_fields
                .iter()
                .filter(|field| !field.optional && !seen.contains(&field.name))
                .collect();
            if !missing.is_empty() {
                let expected_type = Type::Object {
                    name: _name.clone(),
                    type_args: type_args.clone(),
                    fields: expected_fields.clone(),
                };
                self.error(
                    "E0208",
                    format!(
                        "missing {} {} in `{}` literal",
                        plural(missing.len(), "field", None),
                        missing
                            .iter()
                            .map(|field| format!("`{}`", field.name))
                            .collect::<Vec<_>>()
                            .join(", "),
                        type_to_string(&expected_type)
                    ),
                    expr.span,
                    Some(vec![format!(
                        "all fields must be provided: {}",
                        expected_fields
                            .iter()
                            .map(|field| format!("`{}`", field.name))
                            .collect::<Vec<_>>()
                            .join(", ")
                    )]),
                );
            }

            if saw_never {
                return never_type();
            }
            return Type::Object {
                name: _name,
                type_args,
                fields: expected_fields,
            };
        }

        let mut fields: Vec<ObjectFieldType> = Vec::new();
        let mut seen = HashSet::new();
        let mut saw_never = false;
        for field in &expr.fields {
            let value_type = self.check_expr(&field.value, None);
            if matches!(value_type, Type::Never) {
                saw_never = true;
            }
            if seen.contains(&field.name) {
                self.error(
                    "E0208",
                    format!("field `{}` is specified more than once", field.name),
                    field.name_span,
                    note("remove the duplicate field from the object literal"),
                );
                continue;
            }
            seen.insert(field.name.clone());
            fields.push(ObjectFieldType {
                name: field.name.clone(),
                ty: value_type,
                readonly: false,
                optional: false,
            });
        }
        if saw_never {
            return never_type();
        }
        object_type(None, fields, Vec::new())
    }

    fn type_args_span(type_args: &[TypeExpr], fallback: Span) -> Span {
        match (type_args.first(), type_args.last()) {
            (Some(first), Some(last)) => Span {
                start: first.span().start,
                end: last.span().end,
            },
            _ => fallback,
        }
    }

    fn contains_own_type_param(&self, ty: &Type, own_ids: &HashSet<usize>) -> bool {
        match ty {
            Type::TypeParam { id, .. } => own_ids.contains(id),
            Type::Array(element) => self.contains_own_type_param(element, own_ids),
            Type::Promise(inner) => self.contains_own_type_param(inner, own_ids),
            Type::Function { params, ret } => {
                params
                    .iter()
                    .any(|param| self.contains_own_type_param(param, own_ids))
                    || self.contains_own_type_param(ret, own_ids)
            }
            Type::Object {
                type_args, fields, ..
            } => {
                type_args
                    .iter()
                    .any(|arg| self.contains_own_type_param(arg, own_ids))
                    || fields
                        .iter()
                        .any(|field| self.contains_own_type_param(&field.ty, own_ids))
            }
            Type::Enum { type_args, .. } => type_args
                .iter()
                .any(|arg| self.contains_own_type_param(arg, own_ids)),
            _ => false,
        }
    }

    fn bind_pattern(
        &mut self,
        pattern: &Type,
        actual: &Type,
        mapping: &mut HashMap<usize, Type>,
        conflicts: &mut Vec<InferenceConflict>,
        span: Span,
    ) {
        if matches!(actual, Type::Error | Type::Never) {
            return;
        }
        match pattern {
            Type::TypeParam { id, name } => {
                if let Some(existing) = mapping.get(id).cloned() {
                    if !matches!(existing, Type::Error) && !same_type(&existing, actual) {
                        conflicts.push(InferenceConflict {
                            param_name: name.clone(),
                            bound: existing,
                            actual: actual.clone(),
                            span,
                        });
                    }
                } else {
                    mapping.insert(*id, actual.clone());
                }
            }
            Type::Array(pattern_element) => {
                if let Type::Array(actual_element) = actual {
                    self.bind_pattern(
                        pattern_element,
                        actual_element,
                        mapping,
                        conflicts,
                        span,
                    );
                }
            }
            Type::Promise(pattern_inner) => {
                if let Type::Promise(actual_inner) = actual {
                    self.bind_pattern(
                        pattern_inner,
                        actual_inner,
                        mapping,
                        conflicts,
                        span,
                    );
                }
            }
            Type::Function { params, ret } => {
                if let Type::Function {
                    params: actual_params,
                    ret: actual_ret,
                } = actual
                {
                    if params.len() == actual_params.len() {
                        for (param, actual_param) in params.iter().zip(actual_params.iter()) {
                            self.bind_pattern(param, actual_param, mapping, conflicts, span);
                        }
                        self.bind_pattern(ret, actual_ret, mapping, conflicts, span);
                    }
                }
            }
            Type::Object { fields, .. } => {
                if let Type::Object {
                    fields: actual_fields,
                    ..
                } = actual
                {
                    for field in fields {
                        if let Some(actual_field) =
                            actual_fields.iter().find(|candidate| candidate.name == field.name)
                        {
                            self.bind_pattern(
                                &field.ty,
                                &actual_field.ty,
                                mapping,
                                conflicts,
                                span,
                            );
                        }
                    }
                }
            }
            Type::Enum { name, type_args } => {
                if let Type::Enum {
                    name: actual_name,
                    type_args: actual_args,
                } = actual
                {
                    if actual_name == name && actual_args.len() == type_args.len() {
                        for (arg, actual_arg) in type_args.iter().zip(actual_args.iter()) {
                            self.bind_pattern(arg, actual_arg, mapping, conflicts, span);
                        }
                    }
                }
            }
            _ => {}
        }
    }

    fn report_conflicts(&mut self, conflicts: &[InferenceConflict]) -> bool {
        let mut seen = HashSet::new();
        let mut reported = false;
        for conflict in conflicts {
            let key = format!(
                "{}|{}|{}",
                conflict.param_name,
                type_to_string(&conflict.bound),
                type_to_string(&conflict.actual)
            );
            if seen.contains(&key) {
                continue;
            }
            seen.insert(key);
            reported = true;
            self.error(
                "E0229",
                format!(
                    "conflicting types for type parameter `{}`: `{}` and `{}`",
                    conflict.param_name,
                    type_to_string(&conflict.bound),
                    type_to_string(&conflict.actual)
                ),
                conflict.span,
                note("type arguments must have a single consistent type"),
            );
        }
        reported
    }

    fn missing_type_arguments_message(description: &str, missing: &[TypeParamInfo]) -> String {
        let names = missing
            .iter()
            .map(|param| format!("`{}`", param.name))
            .collect::<Vec<_>>()
            .join(", ");
        let noun = if missing.len() == 1 {
            "type argument"
        } else {
            "type arguments"
        };
        format!("cannot infer {noun} {names} for {description}")
    }

    fn check_generic_arguments(
        &mut self,
        args: &[Expr],
        patterns: &[Type],
        mapping: &mut HashMap<usize, Type>,
        own_ids: &HashSet<usize>,
        conflicts: &mut Vec<InferenceConflict>,
    ) -> (bool, bool) {
        struct Deferred {
            arg: Expr,
            arg_type: Type,
            pattern: Type,
            had_conflict: bool,
        }

        let mut has_error = false;
        let mut saw_never = false;
        let mut deferred: Vec<Deferred> = Vec::new();
        let mut done: HashSet<usize> = HashSet::new();

        while done.len() < args.len() {
            let mut progress = false;
            for index in 0..args.len() {
                if done.contains(&index) {
                    continue;
                }
                let arg = &args[index];
                let Some(pattern) = patterns.get(index) else {
                    let arg_type = self.check_expr(arg, None);
                    if matches!(arg_type, Type::Never) {
                        saw_never = true;
                    }
                    if matches!(arg_type, Type::Error) {
                        has_error = true;
                    }
                    done.insert(index);
                    progress = true;
                    continue;
                };
                let instantiated = substitute_type(pattern, mapping);
                if !self.contains_own_type_param(&instantiated, own_ids) {
                    let arg_type = if matches!(instantiated, Type::Error) {
                        self.check_expr(arg, None)
                    } else {
                        self.check_expr(arg, Some(instantiated))
                    };
                    if matches!(arg_type, Type::Never) {
                        saw_never = true;
                    }
                    if matches!(arg_type, Type::Error) {
                        has_error = true;
                    }
                    done.insert(index);
                    progress = true;
                }
            }
            if progress {
                continue;
            }

            let remaining: Vec<usize> = (0..args.len())
                .filter(|index| !done.contains(index))
                .collect();
            let pick = remaining
                .iter()
                .copied()
                .find(|index| {
                    patterns.get(*index).is_some_and(|pattern| {
                        if let Type::TypeParam { id, .. } = pattern {
                            !mapping.contains_key(id)
                        } else {
                            false
                        }
                    })
                })
                .or_else(|| remaining.first().copied());
            let Some(pick) = pick else {
                break;
            };
            let arg = &args[pick];
            let Some(pattern) = patterns.get(pick) else {
                let arg_type = self.check_expr(arg, None);
                if matches!(arg_type, Type::Never) {
                    saw_never = true;
                }
                if matches!(arg_type, Type::Error) {
                    has_error = true;
                }
                done.insert(pick);
                continue;
            };
            let arg_type = self.check_expr(arg, None);
            if matches!(arg_type, Type::Never) {
                saw_never = true;
            }
            if matches!(arg_type, Type::Error) {
                has_error = true;
            }
            let conflict_count = conflicts.len();
            self.bind_pattern(
                pattern,
                &arg_type,
                mapping,
                conflicts,
                arg.span(),
            );
            deferred.push(Deferred {
                arg: arg.clone(),
                arg_type,
                pattern: pattern.clone(),
                had_conflict: conflicts.len() > conflict_count,
            });
            done.insert(pick);
        }

        for item in &deferred {
            if item.had_conflict
                || matches!(item.arg_type, Type::Never)
                || matches!(item.arg_type, Type::Error)
            {
                continue;
            }
            let instantiated = substitute_type(&item.pattern, mapping);
            if self.contains_own_type_param(&instantiated, own_ids) {
                continue;
            }
            if !is_assignable(&item.arg_type, &instantiated) {
                self.error(
                    "E0201",
                    format!(
                        "expected `{}`, found `{}`",
                        type_to_string(&instantiated),
                        type_to_string(&item.arg_type)
                    ),
                    item.arg.span(),
                    None,
                );
                has_error = true;
            }
        }

        (has_error, saw_never)
    }

    fn infer_enum_constructor(
        &mut self,
        call: &CallExpr,
        callee: &FieldAccessExpr,
        enum_info: &EnumInfo,
        expected: Option<Type>,
    ) -> Type {
        let variant = enum_info.variants.get(&callee.field).cloned();
        let Some(variant) = variant else {
            for arg in &call.args {
                let _ = self.check_expr(arg, None);
            }
            let notes = if !enum_info.order.is_empty() {
                Some(vec![format!(
                    "available variants: {}",
                    available_names(
                        &enum_info
                            .order
                            .iter()
                            .map(|item| item.name.clone())
                            .collect::<Vec<_>>()
                    )
                )])
            } else {
                None
            };
            self.error(
                "E0221",
                format!(
                    "enum `{}` has no variant `{}`",
                    enum_info.decl.name, callee.field
                ),
                callee.field_span,
                notes,
            );
            return error_type();
        };

        if variant.payload.is_empty() {
            for arg in &call.args {
                let _ = self.check_expr(arg, None);
            }
            self.error(
                "E0205",
                format!(
                    "unit variant `{}.{}` takes no arguments",
                    enum_info.decl.name, variant.name
                ),
                call.span,
                note(format!(
                    "write `{}.{}` without parentheses",
                    enum_info.decl.name, variant.name
                )),
            );
            return error_type();
        }

        let enum_params = &enum_info.type_params;
        let own_ids: HashSet<usize> = enum_params.iter().map(|param| param.id).collect();
        let mut mapping: HashMap<usize, Type> = HashMap::new();
        let mut conflicts: Vec<InferenceConflict> = Vec::new();
        let mut has_error = false;
        let explicit = !call.type_args.is_empty();

        if explicit {
            if enum_params.is_empty() {
                self.error(
                    "E0231",
                    format!("enum `{}` is not generic", enum_info.decl.name),
                    Self::type_args_span(&call.type_args, call.span),
                    note("remove the type arguments"),
                );
                has_error = true;
            } else {
                let env = self.current_type_env.clone();
                let resolved = self.resolve_type_args(&call.type_args, &env);
                if resolved.iter().any(|arg| matches!(arg, Type::Error)) {
                    has_error = true;
                }
                if resolved.len() != enum_params.len() {
                    self.error(
                        "E0228",
                        type_argument_arity_message(
                            &format!("enum `{}`", enum_info.decl.name),
                            enum_params.len(),
                            resolved.len(),
                        ),
                        Self::type_args_span(&call.type_args, call.span),
                        None,
                    );
                    has_error = true;
                    for (index, param) in enum_params.iter().enumerate() {
                        mapping.insert(
                            param.id,
                            resolved.get(index).cloned().unwrap_or_else(error_type),
                        );
                    }
                } else {
                    for (index, param) in enum_params.iter().enumerate() {
                        mapping.insert(param.id, resolved[index].clone());
                    }
                }
            }
        } else if !enum_params.is_empty() {
            if let Some(Type::Enum {
                name,
                type_args: expected_args,
            }) = &expected
            {
                if name == &enum_info.decl.name && expected_args.len() == enum_params.len() {
                    let pattern = enum_type(
                        enum_info.decl.name.clone(),
                        enum_params
                            .iter()
                            .map(|param| type_param_type(param.id, param.name.clone()))
                            .collect(),
                    );
                    self.bind_pattern(
                        &pattern,
                        &expected.clone().unwrap(),
                        &mut mapping,
                        &mut conflicts,
                        call.span,
                    );
                }
            }
        }

        let arity_mismatch = call.args.len() != variant.payload.len();
        if arity_mismatch {
            self.error(
                "E0205",
                format!(
                    "variant `{}.{}` expects {} {}, found {}",
                    enum_info.decl.name,
                    variant.name,
                    variant.payload.len(),
                    plural(variant.payload.len(), "argument", None),
                    call.args.len()
                ),
                call.span,
                note(format!(
                    "signature: `{}.{}({})`",
                    enum_info.decl.name,
                    variant.name,
                    variant
                        .payload
                        .iter()
                        .map(type_to_string)
                        .collect::<Vec<_>>()
                        .join(", ")
                )),
            );
            has_error = true;
        }

        let checked = self.check_generic_arguments(
            &call.args,
            &variant.payload,
            &mut mapping,
            &own_ids,
            &mut conflicts,
        );
        if checked.0 {
            has_error = true;
        }
        let saw_never = checked.1;

        if self.report_conflicts(&conflicts) {
            has_error = true;
        }

        if !explicit
            && !has_error
            && !enum_params.is_empty()
            && !variant.payload.iter().any(|ty| matches!(ty, Type::Error))
        {
            let missing: Vec<TypeParamInfo> = enum_params
                .iter()
                .filter(|param| !mapping.contains_key(&param.id))
                .cloned()
                .collect();
            if !missing.is_empty() {
                let description = format!(
                    "enum variant `{}.{}`",
                    enum_info.decl.name, variant.name
                );
                self.error(
                    "E0229",
                    Self::missing_type_arguments_message(&description, &missing),
                    call.span,
                    note(format!(
                        "write explicit type arguments: `{}.{}<{}>(...)` or add a type annotation",
                        enum_info.decl.name,
                        variant.name,
                        enum_params
                            .iter()
                            .map(|_| "number")
                            .collect::<Vec<_>>()
                            .join(", ")
                    )),
                );
                has_error = true;
            }
        }

        self.variant_uses.insert(
            call.id,
            VariantUse {
                enum_name: enum_info.decl.name.clone(),
                variant_name: variant.name.clone(),
            },
        );
        if saw_never {
            return never_type();
        }
        if has_error {
            return error_type();
        }
        let type_args = enum_params
            .iter()
            .map(|param| mapping.get(&param.id).cloned().unwrap_or_else(error_type))
            .collect();
        enum_type(enum_info.decl.name.clone(), type_args)
    }

    fn check_value_call(&mut self, expr: &CallExpr, callee_type: Type, name: &str) -> Type {
        let Type::Function { params, ret } = callee_type else {
            for arg in &expr.args {
                let _ = self.check_expr(arg, None);
            }
            if !matches!(callee_type, Type::Error) {
                self.error(
                    "E0206",
                    format!("`{name}` is not a function"),
                    expr.callee.span(),
                    note(format!(
                        "`{name}` has type `{}`; only functions can be called",
                        type_to_string(&callee_type)
                    )),
                );
            }
            return error_type();
        };
        if !expr.type_args.is_empty() {
            self.error(
                "E0231",
                "function values cannot take type arguments",
                Self::type_args_span(&expr.type_args, expr.span),
                note("remove the type arguments"),
            );
        }
        let mut has_error = false;
        let mut saw_never = false;
        for (index, arg) in expr.args.iter().enumerate() {
            let expected_arg = params.get(index).cloned();
            let arg_type = self.check_expr(arg, expected_arg);
            if matches!(arg_type, Type::Never) {
                saw_never = true;
            }
            if matches!(arg_type, Type::Error) {
                has_error = true;
            }
        }
        if expr.args.len() != params.len() {
            self.error(
                "E0205",
                format!(
                    "function `{name}` expects {} {}, found {}",
                    params.len(),
                    plural(params.len(), "argument", None),
                    expr.args.len()
                ),
                expr.span,
                note(format!(
                    "type: `{}`",
                    type_to_string(&Type::Function {
                        params: params.clone(),
                        ret: ret.clone()
                    })
                )),
            );
            has_error = true;
        }
        if saw_never {
            return never_type();
        }
        if has_error || matches!(*ret, Type::Error) {
            return error_type();
        }
        *ret
    }

    fn infer_call(&mut self, expr: &CallExpr, expected: Option<Type>) -> Type {
        let callee = &expr.callee;

        if let Expr::Field(field) = callee.as_ref() {
            if let Expr::Identifier(object_identifier) = field.object.as_ref() {
                if self.lookup_local(&object_identifier.name).is_none() {
                    if object_identifier.name == "console" {
                        if field.field == "log" {
                            if !expr.type_args.is_empty() {
                                self.error(
                                    "E0231",
                                    "builtin `console.log` is not generic",
                                    Self::type_args_span(&expr.type_args, expr.span),
                                    note("remove the type arguments"),
                                );
                            }
                            return self.infer_print(expr);
                        }
                        for arg in &expr.args {
                            let _ = self.check_expr(arg, None);
                        }
                        self.error(
                            "E0206",
                            format!("`console.{}` is not supported", field.field),
                            callee.span(),
                            note("only `console.log(value)` is available"),
                        );
                        return error_type();
                    }
                    if let Some(enum_index) = self
                        .enums
                        .iter()
                        .position(|info| info.decl.name == object_identifier.name)
                    {
                        let enum_info = self.enums[enum_index].clone();
                        return self.infer_enum_constructor(expr, field, &enum_info, expected);
                    }
                    if !self
                        .aliases
                        .iter()
                        .any(|info| info.decl.name == object_identifier.name)
                        && !self
                            .functions
                            .iter()
                            .any(|info| info.decl.name == object_identifier.name)
                        && !is_builtin_name(&object_identifier.name)
                    {
                        for arg in &expr.args {
                            let _ = self.check_expr(arg, None);
                        }
                        self.error(
                            "E0200",
                            format!("unknown enum `{}`", object_identifier.name),
                            field.object.span(),
                            note("method calls are not supported; enum variants are called as `Enum.Variant(...)`"),
                        );
                        return error_type();
                    }
                }
            }
        }

        let Expr::Identifier(callee_identifier) = callee.as_ref() else {
            let callee_type = self.check_expr(callee, None);
            return self.check_value_call(expr, callee_type, "expression");
        };

        let name = callee_identifier.name.clone();
        if let Some(local) = self.lookup_local(&name) {
            self.mark_local_used(&name);
            self.check_capture(&name, callee.span());
            self.types.insert(callee.id(), local.ty.clone());
            return self.check_value_call(expr, local.ty, &name);
        }

        if name == "panic" {
            if !expr.type_args.is_empty() {
                self.error(
                    "E0231",
                    "builtin `panic` is not generic",
                    Self::type_args_span(&expr.type_args, expr.span),
                    note("remove the type arguments"),
                );
            }
            return self.infer_panic(expr);
        }

        if name == "has" {
            if !expr.type_args.is_empty() {
                self.error(
                    "E0231",
                    "builtin `has` is not generic",
                    Self::type_args_span(&expr.type_args, expr.span),
                    note("remove the type arguments"),
                );
            }
            return self.infer_has(expr);
        }

        if name == "__tiedArgs" {
            return array_of(string_type());
        }

        if name == "__tiedReadFile" {
            if expr.args.len() == 3 {
                let _ = self.check_expr(&expr.args[0], Some(string_type()));
                let ok_ty = self.check_expr(&expr.args[1], None);
                let _ = self.check_expr(&expr.args[2], None);
                if let Type::Function { ret, .. } = ok_ty {
                    return *ret;
                }
            }
            return error_type();
        }

        if name == "__tiedWriteFile" {
            if expr.args.len() == 4 {
                let _ = self.check_expr(&expr.args[0], Some(string_type()));
                let _ = self.check_expr(&expr.args[1], Some(string_type()));
                let ok_ty = self.check_expr(&expr.args[2], None);
                let _ = self.check_expr(&expr.args[3], None);
                if let Type::Function { ret, .. } = ok_ty {
                    return *ret;
                }
            }
            return error_type();
        }

        if name == "__tiedFileExists" {
            if expr.args.len() == 1 {
                let _ = self.check_expr(&expr.args[0], Some(string_type()));
                return boolean_type();
            }
            return error_type();
        }

        if name == "__tiedGetEnv" {
            if expr.args.len() == 3 {
                let _ = self.check_expr(&expr.args[0], Some(string_type()));
                let some_ty = self.check_expr(&expr.args[1], None);
                let _ = self.check_expr(&expr.args[2], None);
                if let Type::Function { ret, .. } = some_ty {
                    return *ret;
                }
            }
            return error_type();
        }

        if name == "__tiedSleepMs" {
            if expr.args.len() == 1 {
                let _ = self.check_expr(&expr.args[0], Some(number_type()));
                return promise_of(void_type());
            }
            return error_type();
        }

        if name == "__tiedRemoveFile" {
            if expr.args.len() == 3 {
                let _ = self.check_expr(&expr.args[0], Some(string_type()));
                let ok_ty = self.check_expr(&expr.args[1], None);
                let _ = self.check_expr(&expr.args[2], None);
                if let Type::Function { ret, .. } = ok_ty {
                    return *ret;
                }
            }
            return error_type();
        }

        if name == "__tiedPromiseAll" {
            if expr.args.len() == 1 {
                let arg_ty = self.check_expr(&expr.args[0], None);
                if let Type::Array(elem) = arg_ty {
                    if let Type::Promise(inner) = *elem {
                        return promise_of(array_of(*inner));
                    }
                }
            }
            return error_type();
        }

        if name == "__tiedPromiseRace" {
            if expr.args.len() == 1 {
                let arg_ty = self.check_expr(&expr.args[0], None);
                if let Type::Array(elem) = arg_ty {
                    if let Type::Promise(inner) = *elem {
                        return promise_of(*inner);
                    }
                }
            }
            return error_type();
        }

        if name == "__tiedStrTrim" || name == "__tiedStrToUpper" || name == "__tiedStrToLower" || name == "__tiedJsonQuoteStr" {
            if expr.args.len() == 1 {
                let _ = self.check_expr(&expr.args[0], Some(string_type()));
                return string_type();
            }
            return error_type();
        }

        if name == "__tiedStrStartsWith" || name == "__tiedStrEndsWith" {
            if expr.args.len() == 2 {
                let _ = self.check_expr(&expr.args[0], Some(string_type()));
                let _ = self.check_expr(&expr.args[1], Some(string_type()));
                return boolean_type();
            }
            return error_type();
        }

        if name == "__tiedStrLen" {
            if expr.args.len() == 1 {
                let _ = self.check_expr(&expr.args[0], Some(string_type()));
                return number_type();
            }
            return error_type();
        }

        if name == "__tiedStrSplit" {
            if expr.args.len() == 2 {
                let _ = self.check_expr(&expr.args[0], Some(string_type()));
                let _ = self.check_expr(&expr.args[1], Some(string_type()));
                return array_of(string_type());
            }
            return error_type();
        }

        if name == "__tiedStrIndexOf" {
            if expr.args.len() == 2 {
                let _ = self.check_expr(&expr.args[0], Some(string_type()));
                let _ = self.check_expr(&expr.args[1], Some(string_type()));
                return number_type();
            }
            return error_type();
        }

        if name == "__tiedStrReplace" {
            if expr.args.len() == 3 {
                let _ = self.check_expr(&expr.args[0], Some(string_type()));
                let _ = self.check_expr(&expr.args[1], Some(string_type()));
                let _ = self.check_expr(&expr.args[2], Some(string_type()));
                return string_type();
            }
            return error_type();
        }

        if name == "__tiedStrSlice" {
            if expr.args.len() == 3 {
                let _ = self.check_expr(&expr.args[0], Some(string_type()));
                let _ = self.check_expr(&expr.args[1], Some(number_type()));
                let _ = self.check_expr(&expr.args[2], Some(number_type()));
                return string_type();
            }
            return error_type();
        }

        if name == "__tiedJsonParseNum" {
            if expr.args.len() == 3 {
                let _ = self.check_expr(&expr.args[0], Some(string_type()));
                let ok_ty = self.check_expr(&expr.args[1], None);
                let _ = self.check_expr(&expr.args[2], None);
                if let Type::Function { ret, .. } = ok_ty {
                    return *ret;
                }
            }
            return error_type();
        }

        if name == "__tiedArrAppend" {
            if expr.args.len() == 2 {
                let arr_ty = self.check_expr(&expr.args[0], None);
                let _ = self.check_expr(&expr.args[1], None);
                return arr_ty;
            }
            return error_type();
        }

        if name == "__tiedArrSlice" {
            if expr.args.len() == 3 {
                let arr_ty = self.check_expr(&expr.args[0], None);
                let _ = self.check_expr(&expr.args[1], Some(number_type()));
                let _ = self.check_expr(&expr.args[2], Some(number_type()));
                return arr_ty;
            }
            return error_type();
        }

        if name == "__tiedArrMap" {
            if expr.args.len() == 2 {
                let _ = self.check_expr(&expr.args[0], None);
                let fn_ty = self.check_expr(&expr.args[1], None);
                if let Type::Function { ret, .. } = fn_ty {
                    return array_of(*ret);
                }
            }
            return error_type();
        }

        if name == "__tiedArrFilter" {
            if expr.args.len() == 2 {
                let arr_ty = self.check_expr(&expr.args[0], None);
                let _ = self.check_expr(&expr.args[1], None);
                return arr_ty;
            }
            return error_type();
        }

        let Some(fn_index) = self
            .functions
            .iter()
            .position(|info| info.decl.name == name)
        else {
            for arg in &expr.args {
                let _ = self.check_expr(arg, None);
            }
            if self.enums.iter().any(|info| info.decl.name == name) {
                self.error(
                    "E0226",
                    format!("enum `{name}` is not callable"),
                    callee.span(),
                    note(format!("construct values with `{name}.Variant(...)`")),
                );
            } else if self.aliases.iter().any(|info| info.decl.name == name) {
                self.error(
                    "E0226",
                    format!("type `{name}` is not callable"),
                    callee.span(),
                    note(format!("write an object literal `{{ ... }}` for `{name}`")),
                );
            } else if name == "print" {
                self.error(
                    "E0200",
                    "unknown function `print`",
                    callee.span(),
                    note("use `console.log(value)` for output"),
                );
            } else {
                self.error(
                    "E0200",
                    format!("unknown function `{name}`"),
                    callee.span(),
                    None,
                );
            }
            return error_type();
        };
        let function = self.functions[fn_index].clone();

        if function.type_params.is_empty() {
            let mut has_error = false;
            if !expr.type_args.is_empty() {
                self.error(
                    "E0231",
                    format!("function `{name}` is not generic"),
                    Self::type_args_span(&expr.type_args, expr.span),
                    note("remove the type arguments"),
                );
                has_error = true;
            }
            let mut saw_never = false;
            for (index, arg) in expr.args.iter().enumerate() {
                let param_type = function.params.get(index).map(|param| &param.ty);
                let expected_arg = param_type
                    .filter(|ty| !matches!(ty, Type::Error))
                    .cloned();
                let arg_type = self.check_expr(arg, expected_arg);
                if matches!(arg_type, Type::Never) {
                    saw_never = true;
                }
                if matches!(arg_type, Type::Error) {
                    has_error = true;
                }
            }

            if expr.args.len() != function.params.len() {
                self.error(
                    "E0205",
                    format!(
                        "function `{name}` expects {} {}, found {}",
                        function.params.len(),
                        plural(function.params.len(), "argument", None),
                        expr.args.len()
                    ),
                    expr.span,
                    note(format!(
                        "signature: `function {name}({}){}`",
                        function
                            .params
                            .iter()
                            .map(|param| format!(
                                "{}: {}",
                                param.decl.name,
                                type_to_string(&param.ty)
                            ))
                            .collect::<Vec<_>>()
                            .join(", "),
                        if matches!(function.return_type, Type::Void) {
                            String::new()
                        } else {
                            format!(": {}", type_to_string(&function.return_type))
                        }
                    )),
                );
                has_error = true;
            }

            if saw_never {
                return never_type();
            }
            if has_error || matches!(function.return_type, Type::Error) {
                return error_type();
            }
            return function.return_type;
        }

        let type_params = &function.type_params;
        let own_ids: HashSet<usize> = type_params.iter().map(|param| param.id).collect();
        let mut mapping: HashMap<usize, Type> = HashMap::new();
        let mut conflicts: Vec<InferenceConflict> = Vec::new();
        let mut has_error = false;
        let explicit = !expr.type_args.is_empty();

        if explicit {
            let env = self.current_type_env.clone();
            let resolved = self.resolve_type_args(&expr.type_args, &env);
            if resolved.iter().any(|arg| matches!(arg, Type::Error)) {
                has_error = true;
            }
            if resolved.len() != type_params.len() {
                self.error(
                    "E0228",
                    type_argument_arity_message(
                        &format!("function `{name}`"),
                        type_params.len(),
                        resolved.len(),
                    ),
                    Self::type_args_span(&expr.type_args, expr.span),
                    None,
                );
                has_error = true;
                for (index, param) in type_params.iter().enumerate() {
                    mapping.insert(
                        param.id,
                        resolved.get(index).cloned().unwrap_or_else(error_type),
                    );
                }
            } else {
                for (index, param) in type_params.iter().enumerate() {
                    mapping.insert(param.id, resolved[index].clone());
                }
            }
        } else if let Some(expected_type) = expected.as_ref() {
            if !matches!(expected_type, Type::Error | Type::Never) {
                self.bind_pattern(
                    &function.return_type,
                    expected_type,
                    &mut mapping,
                    &mut conflicts,
                    expr.span,
                );
            }
        }

        let arity_mismatch = expr.args.len() != function.params.len();
        let patterns: Vec<Type> = function.params.iter().map(|param| param.ty.clone()).collect();
        let checked = self.check_generic_arguments(
            &expr.args,
            &patterns,
            &mut mapping,
            &own_ids,
            &mut conflicts,
        );
        if checked.0 {
            has_error = true;
        }
        let saw_never = checked.1;

        if arity_mismatch {
            self.error(
                "E0205",
                format!(
                    "function `{name}` expects {} {}, found {}",
                    function.params.len(),
                    plural(function.params.len(), "argument", None),
                    expr.args.len()
                ),
                expr.span,
                note(format!(
                    "signature: `function {name}<{}>({}){}`",
                    type_params
                        .iter()
                        .map(|param| param.name.clone())
                        .collect::<Vec<_>>()
                        .join(", "),
                    function
                        .params
                        .iter()
                        .map(|param| format!(
                            "{}: {}",
                            param.decl.name,
                            type_to_string(&param.ty)
                        ))
                        .collect::<Vec<_>>()
                        .join(", "),
                    if matches!(function.return_type, Type::Void) {
                        String::new()
                    } else {
                        format!(": {}", type_to_string(&function.return_type))
                    }
                )),
            );
            has_error = true;
        }

        if self.report_conflicts(&conflicts) {
            has_error = true;
        }

        let signature_has_error = matches!(function.return_type, Type::Error)
            || function
                .params
                .iter()
                .any(|param| matches!(param.ty, Type::Error));
        if !explicit && !has_error && !signature_has_error {
            let missing: Vec<TypeParamInfo> = type_params
                .iter()
                .filter(|param| !mapping.contains_key(&param.id))
                .cloned()
                .collect();
            if !missing.is_empty() {
                let description = format!("function `{name}`");
                self.error(
                    "E0229",
                    Self::missing_type_arguments_message(&description, &missing),
                    expr.span,
                    note(format!(
                        "write explicit type arguments: `{name}<{}>(...)` or add a type annotation",
                        type_params
                            .iter()
                            .map(|_| "number")
                            .collect::<Vec<_>>()
                            .join(", ")
                    )),
                );
                has_error = true;
            }
        }

        if saw_never {
            return never_type();
        }
        if has_error {
            return error_type();
        }
        let return_type = substitute_type(&function.return_type, &mapping);
        if matches!(return_type, Type::Error) {
            return error_type();
        }
        return_type
    }

    fn infer_print(&mut self, expr: &CallExpr) -> Type {
        let mut has_error = false;
        let mut saw_never = false;
        if expr.args.len() != 1 {
            self.error(
                "E0205",
                format!(
                    "builtin `console.log` expects 1 argument, found {}",
                    expr.args.len()
                ),
                expr.span,
                note("signature: `console.log(value: number | string | boolean): void`"),
            );
            has_error = true;
        }
        for arg in &expr.args {
            let arg_type = self.check_expr(arg, None);
            if matches!(arg_type, Type::Never) {
                saw_never = true;
                continue;
            }
            if matches!(arg_type, Type::Error) {
                has_error = true;
                continue;
            }
            if !matches!(arg_type, Type::Number | Type::String | Type::Boolean) {
                self.error(
                    "E0201",
                    format!(
                        "`console.log` only supports `number`, `string`, and `boolean`, found `{}`",
                        type_to_string(&arg_type)
                    ),
                    arg.span(),
                    note("aggregate values must be destructured or formatted before printing"),
                );
                has_error = true;
            }
        }
        if saw_never {
            return never_type();
        }
        if has_error {
            error_type()
        } else {
            void_type()
        }
    }

    fn infer_panic(&mut self, expr: &CallExpr) -> Type {
        if expr.args.len() != 1 {
            self.error(
                "E0205",
                format!(
                    "builtin `panic` expects 1 argument, found {}",
                    expr.args.len()
                ),
                expr.span,
                note("signature: `panic(message: string): never`"),
            );
        }
        for (index, arg) in expr.args.iter().enumerate() {
            let expected = if index == 0 {
                Some(string_type())
            } else {
                None
            };
            let _ = self.check_expr(arg, expected);
        }
        never_type()
    }

    fn infer_has(&mut self, expr: &CallExpr) -> Type {
        if expr.args.len() != 1 {
            self.error(
                "E0205",
                format!(
                    "builtin `has` expects 1 argument, found {}",
                    expr.args.len()
                ),
                expr.span,
                note("signature: `has(obj.field): boolean`"),
            );
            for arg in &expr.args {
                let _ = self.check_expr(arg, None);
            }
            return boolean_type();
        }
        let Expr::Field(field) = &expr.args[0] else {
            let _ = self.check_expr(&expr.args[0], None);
            self.error(
                "E0201",
                "`has(...)` requires an object field access like `has(obj.field)`",
                expr.args[0].span(),
                None,
            );
            return boolean_type();
        };
        let obj_ty = self.check_expr(&field.object, None);
        if !matches!(obj_ty, Type::Error | Type::Never) {
            let _ = self.field_type_inner(&obj_ty, &field.field, field.field_span, FieldMode::Read, true);
        }
        boolean_type()
    }

    fn infer_field(&mut self, expr: &FieldAccessExpr, expected: Option<Type>) -> Type {
        if let Expr::Identifier(object_identifier) = expr.object.as_ref() {
            if self.lookup_local(&object_identifier.name).is_none() {
                if let Some(enum_index) = self
                    .enums
                    .iter()
                    .position(|info| info.decl.name == object_identifier.name)
                {
                    let enum_info = self.enums[enum_index].clone();
                    let variant = enum_info.variants.get(&expr.field).cloned();
                    let Some(variant) = variant else {
                        let notes = if !enum_info.order.is_empty() {
                            Some(vec![format!(
                                "available variants: {}",
                                available_names(
                                    &enum_info
                                        .order
                                        .iter()
                                        .map(|item| item.name.clone())
                                        .collect::<Vec<_>>()
                                )
                            )])
                        } else {
                            None
                        };
                        self.error(
                            "E0221",
                            format!(
                                "enum `{}` has no variant `{}`",
                                enum_info.decl.name, expr.field
                            ),
                            expr.field_span,
                            notes,
                        );
                        return error_type();
                    };
                    if !variant.payload.is_empty() {
                        self.error(
                            "E0205",
                            format!(
                                "variant `{}.{}` expects {} {}, found 0",
                                enum_info.decl.name,
                                variant.name,
                                variant.payload.len(),
                                plural(variant.payload.len(), "argument", None)
                            ),
                            expr.span,
                            note(format!(
                                "call it as `{}.{}(...)`",
                                enum_info.decl.name, variant.name
                            )),
                        );
                        return error_type();
                    }
                    let enum_params = &enum_info.type_params;
                    let mut mapping: HashMap<usize, Type> = HashMap::new();
                    let mut conflicts: Vec<InferenceConflict> = Vec::new();
                    if !enum_params.is_empty() {
                        if let Some(Type::Enum {
                            name,
                            type_args: expected_args,
                        }) = &expected
                        {
                            if name == &enum_info.decl.name
                                && expected_args.len() == enum_params.len()
                            {
                                let pattern = enum_type(
                                    enum_info.decl.name.clone(),
                                    enum_params
                                        .iter()
                                        .map(|param| {
                                            type_param_type(param.id, param.name.clone())
                                        })
                                        .collect(),
                                );
                                let expected_clone = expected.clone().unwrap();
                                self.bind_pattern(
                                    &pattern,
                                    &expected_clone,
                                    &mut mapping,
                                    &mut conflicts,
                                    expr.span,
                                );
                                let _ = self.report_conflicts(&conflicts);
                            }
                        }
                    }
                    let missing: Vec<TypeParamInfo> = enum_params
                        .iter()
                        .filter(|param| !mapping.contains_key(&param.id))
                        .cloned()
                        .collect();
                    if !missing.is_empty() {
                        let description = format!(
                            "enum variant `{}.{}`",
                            enum_info.decl.name, variant.name
                        );
                        self.error(
                            "E0229",
                            Self::missing_type_arguments_message(&description, &missing),
                            expr.span,
                            note(format!(
                                "add a type annotation, for example `const value: {}<{}> = {}.{}`",
                                enum_info.decl.name,
                                enum_params
                                    .iter()
                                    .map(|_| "number")
                                    .collect::<Vec<_>>()
                                    .join(", "),
                                enum_info.decl.name,
                                variant.name
                            )),
                        );
                        self.variant_uses.insert(
                            expr.id,
                            VariantUse {
                                enum_name: enum_info.decl.name.clone(),
                                variant_name: variant.name.clone(),
                            },
                        );
                        return error_type();
                    }
                    self.variant_uses.insert(
                        expr.id,
                        VariantUse {
                            enum_name: enum_info.decl.name.clone(),
                            variant_name: variant.name.clone(),
                        },
                    );
                    let type_args = enum_params
                        .iter()
                        .map(|param| mapping.get(&param.id).cloned().unwrap_or_else(error_type))
                        .collect();
                    return enum_type(enum_info.decl.name.clone(), type_args);
                }
            }
        }

        let object_type_value = self.check_expr(&expr.object, None);
        if matches!(object_type_value, Type::Never) {
            return never_type();
        }
        let is_present = if let Expr::Identifier(obj_id) = expr.object.as_ref() {
            self.present_fields.contains(&(obj_id.name.clone(), expr.field.clone()))
        } else {
            false
        };
        self.field_type_inner(&object_type_value, &expr.field, expr.field_span, FieldMode::Read, is_present)
    }

    fn field_type(&mut self, object_type_value: &Type, field: &str, span: Span, mode: FieldMode) -> Type {
        self.field_type_inner(object_type_value, field, span, mode, false)
    }

    fn field_type_inner(
        &mut self,
        object_type_value: &Type,
        field: &str,
        span: Span,
        mode: FieldMode,
        allow_optional: bool,
    ) -> Type {
        match object_type_value {
            Type::Error => error_type(),
            Type::Never => never_type(),
            Type::Array(_) => {
                if field == "length" {
                    if mode == FieldMode::Write {
                        self.error(
                            "E0220",
                            "cannot assign to an array's `length`",
                            span,
                            note("arrays have a fixed length in TiedScript"),
                        );
                        return error_type();
                    }
                    return number_type();
                }
                self.error(
                    "E0207",
                    format!("arrays have no field `{field}`"),
                    span,
                    note("the only field available on an array is `length`"),
                );
                error_type()
            }
            Type::Object { fields, .. } => {
                if let Some(field_info) = fields.iter().find(|item| item.name == field) {
                    if mode == FieldMode::Write && field_info.readonly {
                        self.error(
                            "E0203",
                            format!("cannot assign to readonly field `{field}`"),
                            span,
                            note("remove `readonly` from the type alias field if mutation is intended"),
                        );
                        return error_type();
                    }
                    if mode == FieldMode::Read && field_info.optional && !allow_optional {
                        self.error(
                            "E0237",
                            format!("cannot read optional field `{field}` without a presence check"),
                            span,
                            note(format!("check presence with `if (has(...))` or match on `{{ {field} }}`")),
                        );
                        return error_type();
                    }
                    return field_info.ty.clone();
                }
                let notes = if !fields.is_empty() {
                    Some(vec![format!(
                        "available fields: {}",
                        fields
                            .iter()
                            .map(|item| format!("`{}`", item.name))
                            .collect::<Vec<_>>()
                            .join(", ")
                    )])
                } else {
                    None
                };
                self.error(
                    "E0207",
                    format!(
                        "type `{}` has no field `{field}`",
                        type_to_string(object_type_value)
                    ),
                    span,
                    notes,
                );
                error_type()
            }
            _ => {
                self.error(
                    "E0219",
                    format!("type `{}` has no fields", type_to_string(object_type_value)),
                    span,
                    note("field access is only supported on objects and arrays"),
                );
                error_type()
            }
        }
    }

    fn infer_index(&mut self, expr: &IndexExpr) -> Type {
        let object_type_value = self.check_expr(&expr.object, None);
        let index_type = self.check_expr(&expr.index, Some(number_type()));
        if matches!(object_type_value, Type::Never) || matches!(index_type, Type::Never) {
            return never_type();
        }
        if matches!(object_type_value, Type::Error) {
            return error_type();
        }
        let Type::Array(element) = object_type_value else {
            self.error(
                "E0214",
                format!(
                    "only arrays can be indexed, found `{}`",
                    type_to_string(&object_type_value)
                ),
                expr.object.span(),
                note("indexing requires an array and a numeric index"),
            );
            return error_type();
        };
        if matches!(element.as_ref(), Type::Error) {
            return error_type();
        }
        if matches!(element.as_ref(), Type::Never) {
            never_type()
        } else {
            element.as_ref().clone()
        }
    }

    fn infer_unary(&mut self, expr: &UnaryExpr) -> Type {
        let operand_type = self.check_expr(&expr.operand, None);
        if matches!(operand_type, Type::Error) {
            return error_type();
        }
        if matches!(operand_type, Type::Never) {
            return never_type();
        }
        match expr.op {
            UnaryOperator::Minus => {
                if !matches!(operand_type, Type::Number) {
                    self.error(
                        "E0209",
                        format!(
                            "unary `-` requires a `number` operand, found `{}`",
                            type_to_string(&operand_type)
                        ),
                        expr.span,
                        None,
                    );
                    return error_type();
                }
                number_type()
            }
            UnaryOperator::Bang => {
                if !matches!(operand_type, Type::Boolean) {
                    self.error(
                        "E0209",
                        format!(
                            "unary `!` requires a `boolean` operand, found `{}`",
                            type_to_string(&operand_type)
                        ),
                        expr.span,
                        None,
                    );
                    return error_type();
                }
                boolean_type()
            }
        }
    }

    fn check_target_mutability(&mut self, target: &AssignTarget, span: Span) {
        if let Some(root) = &target.root {
            if !root.mutable {
                self.error(
                    "E0203",
                    format!("cannot assign to immutable binding `{}`", root.name),
                    span,
                    note(immutable_note(root.kind)),
                );
            }
        }
    }

    fn infer_update(&mut self, expr: &UpdateExpr) -> Type {
        let target = self.resolve_assign_target(&expr.operand);
        self.check_target_mutability(&target, expr.operand.span());
        if !matches!(target.ty, Type::Number | Type::Error | Type::Never) {
            self.error(
                "E0209",
                format!(
                    "update operator `{}` requires a `number` target, found `{}`",
                    expr.op.text(),
                    type_to_string(&target.ty)
                ),
                expr.operand.span(),
                None,
            );
            return error_type();
        }
        if matches!(target.ty, Type::Never) {
            return never_type();
        }
        if matches!(target.ty, Type::Error) {
            error_type()
        } else {
            void_type()
        }
    }

    fn infer_conditional(&mut self, expr: &ConditionalExpr, expected: Option<Type>) -> Type {
        let condition_type = self.check_expr(&expr.condition, Some(boolean_type()));
        let consequent_type = self.check_expr(&expr.consequent, expected.clone());
        let alternate_type = self.check_expr(&expr.alternate, expected);

        if matches!(condition_type, Type::Never) {
            return never_type();
        }
        if matches!(consequent_type, Type::Error) {
            return alternate_type;
        }
        if matches!(alternate_type, Type::Error) {
            return consequent_type;
        }
        if matches!(consequent_type, Type::Never) {
            return alternate_type;
        }
        if matches!(alternate_type, Type::Never) {
            return consequent_type;
        }
        if !same_type(&consequent_type, &alternate_type) {
            self.error(
                "E0201",
                format!(
                    "conditional branches have incompatible types: `{}` and `{}`",
                    type_to_string(&consequent_type),
                    type_to_string(&alternate_type)
                ),
                expr.alternate.span(),
                note("both branches of a `? :` expression must have the same type"),
            );
            return consequent_type;
        }
        consequent_type
    }

    fn infer_binary(&mut self, expr: &BinaryExpr) -> Type {
        let left = self.check_expr(&expr.left, None);
        let right = self.check_expr(&expr.right, None);
        self.binary_result(expr, left, right)
    }

    fn binary_result(&mut self, expr: &BinaryExpr, left: Type, right: Type) -> Type {
        if matches!(left, Type::Error) || matches!(right, Type::Error) {
            return error_type();
        }
        let left_never = matches!(left, Type::Never);
        let right_never = matches!(right, Type::Never);
        let op = expr.op;

        match op {
            BinaryOperator::And | BinaryOperator::Or => {
                let left_bad = !left_never && !matches!(left, Type::Boolean);
                let right_bad = !right_never && !matches!(right, Type::Boolean);
                if left_bad || right_bad {
                    self.error(
                        "E0209",
                        format!(
                            "operator `{}` requires `boolean` operands, found `{}` and `{}`",
                            op.text(),
                            type_to_string(&left),
                            type_to_string(&right)
                        ),
                        expr.span,
                        None,
                    );
                    return error_type();
                }
                if left_never {
                    never_type()
                } else {
                    boolean_type()
                }
            }
            BinaryOperator::StrictEqual | BinaryOperator::StrictNotEqual => {
                let left_primitive = left_never || is_primitive_type(&left);
                let right_primitive = right_never || is_primitive_type(&right);
                if !left_primitive || !right_primitive {
                    let culprit = if !left_primitive { &left } else { &right };
                    self.error(
                        "E0209",
                        format!(
                            "operator `{}` is not supported for `{}`",
                            op.text(),
                            type_to_string(culprit)
                        ),
                        expr.span,
                        note("equality is only defined for primitive values of the same type (`number`, `string`, or `boolean`)"),
                    );
                    return error_type();
                }
                if !left_never && !right_never && !same_kind(&left, &right) {
                    self.error(
                        "E0209",
                        format!(
                            "operator `{}` cannot compare `{}` with `{}`",
                            op.text(),
                            type_to_string(&left),
                            type_to_string(&right)
                        ),
                        expr.span,
                        note("both operands of an equality check must have the same type"),
                    );
                    return error_type();
                }
                if left_never || right_never {
                    never_type()
                } else {
                    boolean_type()
                }
            }
            BinaryOperator::Less
            | BinaryOperator::LessEqual
            | BinaryOperator::Greater
            | BinaryOperator::GreaterEqual => {
                let left_bad = !left_never && !matches!(left, Type::Number);
                let right_bad = !right_never && !matches!(right, Type::Number);
                if left_bad || right_bad {
                    self.error(
                        "E0209",
                        format!(
                            "operator `{}` requires `number` operands, found `{}` and `{}`",
                            op.text(),
                            type_to_string(&left),
                            type_to_string(&right)
                        ),
                        expr.span,
                        None,
                    );
                    return error_type();
                }
                if left_never || right_never {
                    never_type()
                } else {
                    boolean_type()
                }
            }
            BinaryOperator::Plus => {
                let left_bad = !left_never
                    && !matches!(left, Type::Number | Type::String);
                let right_bad = !right_never
                    && !matches!(right, Type::Number | Type::String);
                if left_bad || right_bad {
                    self.error(
                        "E0209",
                        format!(
                            "operator `+` is not defined for `{}` and `{}`",
                            type_to_string(&left),
                            type_to_string(&right)
                        ),
                        expr.span,
                        note("`+` works on two numbers or two strings"),
                    );
                    return error_type();
                }
                if !left_never && !right_never && !same_kind(&left, &right) {
                    self.error(
                        "E0209",
                        format!(
                            "operator `+` cannot combine `{}` and `{}`",
                            type_to_string(&left),
                            type_to_string(&right)
                        ),
                        expr.span,
                        note("`+` works on two numbers or two strings; convert values explicitly instead of relying on coercion"),
                    );
                    return error_type();
                }
                if left_never || right_never {
                    return never_type();
                }
                if matches!(left, Type::String) {
                    string_type()
                } else {
                    number_type()
                }
            }
            BinaryOperator::Minus
            | BinaryOperator::Star
            | BinaryOperator::Slash
            | BinaryOperator::Percent => {
                let left_bad = !left_never && !matches!(left, Type::Number);
                let right_bad = !right_never && !matches!(right, Type::Number);
                if left_bad || right_bad {
                    self.error(
                        "E0209",
                        format!(
                            "operator `{}` requires `number` operands, found `{}` and `{}`",
                            op.text(),
                            type_to_string(&left),
                            type_to_string(&right)
                        ),
                        expr.span,
                        None,
                    );
                    return error_type();
                }
                if left_never || right_never {
                    never_type()
                } else {
                    number_type()
                }
            }
        }
    }

    fn infer_assign(&mut self, expr: &AssignExpr) -> Type {
        let target = self.resolve_assign_target(&expr.target);
        self.check_target_mutability(&target, expr.target.span());

        if expr.op == AssignOperator::Equal {
            let target_type_is_known = !matches!(target.ty, Type::Error | Type::Void | Type::Never);
            let value_type = self.check_expr(
                &expr.value,
                if target_type_is_known {
                    Some(target.ty.clone())
                } else {
                    None
                },
            );
            if matches!(value_type, Type::Never) {
                return never_type();
            }
            if matches!(target.ty, Type::Error | Type::Void) {
                return error_type();
            }
            return void_type();
        }

        let target_ok = matches!(target.ty, Type::Number | Type::Error | Type::Never);
        let value_type = self.check_expr(
            &expr.value,
            if matches!(target.ty, Type::Number) {
                Some(number_type())
            } else {
                None
            },
        );
        if !target_ok {
            self.error(
                "E0209",
                format!(
                    "compound assignment `{}` requires a `number` target, found `{}`",
                    expr.op.text(),
                    type_to_string(&target.ty)
                ),
                expr.op_span,
                note("compound assignment operators are only defined for numbers; write the assignment explicitly"),
            );
        }
        if matches!(value_type, Type::Never) || matches!(target.ty, Type::Never) {
            return never_type();
        }
        if matches!(target.ty, Type::Error) || !target_ok || matches!(value_type, Type::Error) {
            return error_type();
        }
        void_type()
    }

    fn resolve_assign_target(&mut self, expr: &Expr) -> AssignTarget {
        match expr {
            Expr::Identifier(identifier) => {
                let Some(local) = self.lookup_local(&identifier.name) else {
                    self.report_assign_non_local(&identifier.name, identifier.span);
                    self.types.insert(identifier.id, error_type());
                    return AssignTarget {
                        ty: error_type(),
                        root: None,
                    };
                };
                self.mark_local_used(&identifier.name);
                self.check_capture(&identifier.name, identifier.span);
                if local.mutable {
                    self.mark_local_mutated(&identifier.name);
                }
                self.types.insert(identifier.id, local.ty.clone());
                AssignTarget {
                    ty: local.ty.clone(),
                    root: Some(local),
                }
            }
            Expr::Field(field) => {
                let base = self.resolve_assign_target(&field.object);
                let ty = self.field_type(&base.ty, &field.field, field.field_span, FieldMode::Write);
                self.types.insert(field.id, ty.clone());
                AssignTarget {
                    ty,
                    root: base.root,
                }
            }
            Expr::Index(index) => {
                let base = self.resolve_assign_target(&index.object);
                let index_type = self.check_expr(&index.index, Some(number_type()));
                let ty = if matches!(base.ty, Type::Never) || matches!(index_type, Type::Never) {
                    never_type()
                } else if matches!(base.ty, Type::Error) {
                    error_type()
                } else if let Type::Array(element) = &base.ty {
                    if matches!(element.as_ref(), Type::Error) {
                        error_type()
                    } else {
                        element.as_ref().clone()
                    }
                } else {
                    self.error(
                        "E0214",
                        format!(
                            "only arrays can be indexed, found `{}`",
                            type_to_string(&base.ty)
                        ),
                        index.object.span(),
                        note("indexing requires an array and a numeric index"),
                    );
                    error_type()
                };
                self.types.insert(index.id, ty.clone());
                AssignTarget {
                    ty,
                    root: base.root,
                }
            }
            _ => {
                let ty = self.check_expr(expr, None);
                self.error(
                    "E0220",
                    "invalid assignment target",
                    expr.span(),
                    note("assignments can target variables, object fields, or array elements"),
                );
                AssignTarget { ty, root: None }
            }
        }
    }

    fn report_assign_non_local(&mut self, name: &str, span: Span) {
        if is_builtin_name(name) {
            self.error(
                "E0220",
                format!("cannot assign to builtin `{name}`"),
                span,
                None,
            );
            return;
        }
        if self.functions.iter().any(|info| info.decl.name == name) {
            self.error(
                "E0220",
                format!("cannot assign to function `{name}`"),
                span,
                None,
            );
            return;
        }
        if self.enums.iter().any(|info| info.decl.name == name)
            || self.aliases.iter().any(|info| info.decl.name == name)
        {
            self.error(
                "E0220",
                format!("cannot assign to type `{name}`"),
                span,
                None,
            );
            return;
        }
        self.error(
            "E0200",
            format!("unknown name `{name}`"),
            span,
            note("no variable with this name is in scope"),
        );
    }

    fn unify(&mut self, left: Type, right: Type, span: Span, context: &str) -> Type {
        if matches!(left, Type::Error) {
            return right;
        }
        if matches!(right, Type::Error) {
            return left;
        }
        if matches!(left, Type::Never) {
            return right;
        }
        if matches!(right, Type::Never) {
            return left;
        }
        if same_type(&left, &right) {
            return left;
        }
        self.error(
            "E0201",
            format!(
                "{}: expected `{}`, found `{}`",
                context,
                type_to_string(&left),
                type_to_string(&right)
            ),
            span,
            None,
        );
        left
    }

    fn is_irrefutable_pattern(pattern: &Pattern) -> bool {
        matches!(pattern, Pattern::Wildcard(_) | Pattern::Binding(_))
    }

    fn check_arm_guard(&mut self, guard: &Option<Expr>) {
        if let Some(guard_expr) = guard {
            let _ = self.check_expr(guard_expr, Some(boolean_type()));
        }
    }

    fn check_nested_pattern(&mut self, pattern: &Pattern, ty: &Type) {
        match pattern {
            Pattern::Wildcard(_) => {}
            Pattern::Binding(b) => {
                self.declare_local(b.name.clone(), b.span, ty.clone(), false, LocalKind::Match);
            }
            Pattern::Boolean(b) => {
                if !matches!(ty, Type::Boolean | Type::Error | Type::Never) {
                    self.error(
                        "E0201",
                        format!("boolean pattern does not match `{}`", type_to_string(ty)),
                        b.span,
                        None,
                    );
                }
            }
            Pattern::Number(n) => {
                if !matches!(ty, Type::Number | Type::Error | Type::Never) {
                    self.error(
                        "E0201",
                        format!("number pattern does not match `{}`", type_to_string(ty)),
                        n.span,
                        None,
                    );
                }
            }
            Pattern::String(s) => {
                if !matches!(ty, Type::String | Type::Error | Type::Never) {
                    self.error(
                        "E0201",
                        format!("string pattern does not match `{}`", type_to_string(ty)),
                        s.span,
                        None,
                    );
                }
            }
            Pattern::Object(obj) => {
                let Type::Object { fields, .. } = ty else {
                    if !matches!(ty, Type::Error | Type::Never) {
                        self.error(
                            "E0201",
                            format!("object pattern does not match `{}`", type_to_string(ty)),
                            obj.span,
                            None,
                        );
                    }
                    return;
                };
                for f in &obj.fields {
                    if let Some(field_info) = fields.iter().find(|item| item.name == f.name) {
                        self.check_nested_pattern(&f.pattern, &field_info.ty);
                    } else {
                        self.error(
                            "E0207",
                            format!("type `{}` has no field `{}`", type_to_string(ty), f.name),
                            f.name_span,
                            None,
                        );
                        self.check_nested_pattern(&f.pattern, &error_type());
                    }
                }
            }
            Pattern::Array(arr) => {
                let Type::Array(element) = ty else {
                    if !matches!(ty, Type::Error | Type::Never) {
                        self.error(
                            "E0201",
                            format!("array pattern does not match `{}`", type_to_string(ty)),
                            arr.span,
                            None,
                        );
                    }
                    return;
                };
                for el in &arr.elements {
                    self.check_nested_pattern(el, element.as_ref());
                }
            }
            Pattern::Variant(vp) => {
                let Type::Enum { name, type_args } = ty else {
                    if !matches!(ty, Type::Error | Type::Never) {
                        self.error(
                            "E0218",
                            format!("enum pattern `{}.{}` does not match `{}`", vp.enum_name, vp.variant_name, type_to_string(ty)),
                            vp.span,
                            None,
                        );
                    }
                    return;
                };
                if name != &vp.enum_name {
                    self.error(
                        "E0218",
                        format!("pattern matches enum `{}`, but value has type `{name}`", vp.enum_name),
                        vp.enum_name_span,
                        None,
                    );
                    return;
                }
                let Some(enum_index) = self.enums.iter().position(|e| e.decl.name == *name) else {
                    return;
                };
                let enum_info = self.enums[enum_index].clone();
                let Some(variant) = enum_info.variants.get(&vp.variant_name).cloned() else {
                    self.error(
                        "E0221",
                        format!("enum `{}` has no variant `{}`", enum_info.decl.name, vp.variant_name),
                        vp.variant_span,
                        None,
                    );
                    return;
                };
                let mut mapping = HashMap::new();
                for (i, p) in enum_info.type_params.iter().enumerate() {
                    if let Some(arg) = type_args.get(i) {
                        mapping.insert(p.id, arg.clone());
                    }
                }
                let arg_count = vp.patterns.as_ref().map(|p| p.len()).unwrap_or(vp.bindings.len());
                if arg_count != variant.payload.len() {
                    self.error(
                        "E0218",
                        format!(
                            "variant `{}.{}` has {} payload {}, but pattern has {}",
                            enum_info.decl.name,
                            variant.name,
                            variant.payload.len(),
                            plural(variant.payload.len(), "field", None),
                            arg_count
                        ),
                        vp.span,
                        None,
                    );
                }
                if let Some(patterns) = &vp.patterns {
                    for (i, pat) in patterns.iter().enumerate() {
                        let pty = variant
                            .payload
                            .get(i)
                            .map(|t| substitute_type(t, &mapping))
                            .unwrap_or_else(error_type);
                        self.check_nested_pattern(pat, &pty);
                    }
                } else {
                    for (i, b) in vp.bindings.iter().enumerate() {
                        if b.name == "_" {
                            continue;
                        }
                        let pty = variant
                            .payload
                            .get(i)
                            .map(|t| substitute_type(t, &mapping))
                            .unwrap_or_else(error_type);
                        self.declare_local(b.name.clone(), b.span, pty, false, LocalKind::Match);
                    }
                }
            }
        }
    }

    fn infer_primitive_match(
        &mut self,
        expr: &MatchExpr,
        scrutinee_type: &Type,
        expected: Option<Type>,
    ) -> Type {
        let mut wildcard_seen = false;
        let mut seen_true = false;
        let mut seen_false = false;
        let mut result_type: Option<Type> = None;
        let mut saw_error = false;

        for arm in &expr.arms {
            let pattern = &arm.pattern;
            let unguarded = arm.guard.is_none();
            if wildcard_seen {
                self.error(
                    "E0213",
                    "unreachable match arm: `_` already covers every value",
                    pattern.span(),
                    note("remove this arm or move it before the `_` arm"),
                );
            }
            self.push_scope();
            match pattern {
                Pattern::Wildcard(_) => {
                    if unguarded {
                        wildcard_seen = true;
                    }
                }
                Pattern::Binding(b) => {
                    self.declare_local(
                        b.name.clone(),
                        b.span,
                        scrutinee_type.clone(),
                        false,
                        LocalKind::Match,
                    );
                    if unguarded {
                        wildcard_seen = true;
                    }
                }
                Pattern::Boolean(b) if matches!(scrutinee_type, Type::Boolean) => {
                    if b.value {
                        if seen_true && unguarded {
                            self.error("E0213", "duplicate match arm for `true`", b.span, None);
                        }
                        if unguarded {
                            seen_true = true;
                        }
                    } else {
                        if seen_false && unguarded {
                            self.error("E0213", "duplicate match arm for `false`", b.span, None);
                        }
                        if unguarded {
                            seen_false = true;
                        }
                    }
                }
                Pattern::Number(_) if matches!(scrutinee_type, Type::Number) => {}
                Pattern::String(_) if matches!(scrutinee_type, Type::String) => {}
                _ => {
                    self.error(
                        "E0201",
                        format!(
                            "pattern does not match scrutinee type `{}`",
                            type_to_string(scrutinee_type)
                        ),
                        pattern.span(),
                        None,
                    );
                    saw_error = true;
                }
            }

            self.check_arm_guard(&arm.guard);
            let arm_type = self.check_expr(&arm.body, expected.clone());
            self.pop_scope();

            if matches!(arm_type, Type::Never) {
                continue;
            }
            if matches!(arm_type, Type::Error) {
                saw_error = true;
                continue;
            }
            result_type = Some(match result_type {
                None => arm_type,
                Some(previous) => self.unify(
                    previous,
                    arm_type,
                    arm.body.span(),
                    "`match` arms have incompatible types",
                ),
            });
        }

        let exhaustive = wildcard_seen
            || (matches!(scrutinee_type, Type::Boolean) && seen_true && seen_false);
        if !exhaustive {
            self.error(
                "E0212",
                format!(
                    "non-exhaustive `match` on `{}`",
                    type_to_string(scrutinee_type)
                ),
                expr.span,
                note("add the missing cases or a `_ => ...` fallback arm"),
            );
        }

        if saw_error {
            error_type()
        } else {
            result_type.unwrap_or_else(never_type)
        }
    }

    fn is_irrefutable_for_type(pattern: &Pattern, ty: &Type) -> bool {
        match pattern {
            Pattern::Wildcard(_) | Pattern::Binding(_) => true,
            Pattern::Object(obj) => {
                let Type::Object { fields, .. } = ty else {
                    return false;
                };
                obj.fields.iter().all(|f| {
                    fields
                        .iter()
                        .find(|fi| fi.name == f.name)
                        .is_some_and(|fi| !fi.optional && Self::is_irrefutable_for_type(&f.pattern, &fi.ty))
                })
            }
            _ => false,
        }
    }

    fn infer_structural_match(
        &mut self,
        expr: &MatchExpr,
        scrutinee_type: &Type,
        expected: Option<Type>,
    ) -> Type {
        let mut wildcard_seen = false;
        let mut result_type: Option<Type> = None;
        let mut saw_error = false;

        for arm in &expr.arms {
            let unguarded = arm.guard.is_none();
            if wildcard_seen {
                self.error(
                    "E0213",
                    "unreachable match arm: previous arm already covers every value",
                    arm.pattern.span(),
                    note("remove this arm or move it before the catch-all arm"),
                );
            }
            self.push_scope();
            self.check_nested_pattern(&arm.pattern, scrutinee_type);
            if unguarded && Self::is_irrefutable_for_type(&arm.pattern, scrutinee_type) {
                wildcard_seen = true;
            }
            self.check_arm_guard(&arm.guard);
            let arm_type = self.check_expr(&arm.body, expected.clone());
            self.pop_scope();

            if matches!(arm_type, Type::Never) {
                continue;
            }
            if matches!(arm_type, Type::Error) {
                saw_error = true;
                continue;
            }
            result_type = Some(match result_type {
                None => arm_type,
                Some(previous) => self.unify(
                    previous,
                    arm_type,
                    arm.body.span(),
                    "`match` arms have incompatible types",
                ),
            });
        }

        if !wildcard_seen {
            self.error(
                "E0212",
                format!(
                    "non-exhaustive `match` on `{}`",
                    type_to_string(scrutinee_type)
                ),
                expr.span,
                note("add a `_ => ...` fallback arm"),
            );
        }

        if saw_error {
            error_type()
        } else {
            result_type.unwrap_or_else(never_type)
        }
    }

    fn infer_match(&mut self, expr: &MatchExpr, expected: Option<Type>) -> Type {
        let scrutinee_type = self.check_expr(&expr.scrutinee, None);
        if matches!(scrutinee_type, Type::Error) {
            return error_type();
        }
        if matches!(scrutinee_type, Type::Boolean | Type::Number | Type::String) {
            return self.infer_primitive_match(expr, &scrutinee_type, expected);
        }
        if matches!(scrutinee_type, Type::Object { .. } | Type::Array(_)) {
            return self.infer_structural_match(expr, &scrutinee_type, expected);
        }
        let Type::Enum {
            name: scrutinee_name,
            type_args: scrutinee_args,
        } = scrutinee_type.clone()
        else {
            self.error(
                "E0218",
                format!(
                    "`match` requires an enum, `boolean`, `number`, `string`, object, or array value, found `{}`",
                    type_to_string(&scrutinee_type)
                ),
                expr.scrutinee.span(),
                note("`match` expressions support enums, primitives, objects, and arrays"),
            );
            return error_type();
        };
        let Some(enum_index) = self
            .enums
            .iter()
            .position(|info| info.decl.name == scrutinee_name)
        else {
            return error_type();
        };
        let enum_info = self.enums[enum_index].clone();

        let mut covered: HashSet<String> = HashSet::new();
        let mut wildcard_seen = false;
        let mut result_type: Option<Type> = None;
        let mut saw_error = false;

        for arm in &expr.arms {
            let pattern = &arm.pattern;
            let unguarded = arm.guard.is_none();

            if wildcard_seen {
                self.error(
                    "E0213",
                    "unreachable match arm: `_` already covers every value",
                    pattern.span(),
                    note("remove this arm or move it before the `_` arm"),
                );
            }

            if matches!(pattern, Pattern::Wildcard(_) | Pattern::Binding(_)) {
                self.push_scope();
                if let Pattern::Binding(b) = pattern {
                    self.declare_local(
                        b.name.clone(),
                        b.span,
                        scrutinee_type.clone(),
                        false,
                        LocalKind::Match,
                    );
                }
                if unguarded {
                    wildcard_seen = true;
                }
                self.check_arm_guard(&arm.guard);
                let arm_type = self.check_expr(&arm.body, expected.clone());
                self.pop_scope();
                if matches!(arm_type, Type::Never) {
                    continue;
                }
                if matches!(arm_type, Type::Error) {
                    saw_error = true;
                    continue;
                }
                result_type = Some(match result_type {
                    None => arm_type,
                    Some(previous) => self.unify(
                        previous,
                        arm_type,
                        arm.body.span(),
                        "`match` arms have incompatible types",
                    ),
                });
                continue;
            }

            let Pattern::Variant(variant_pattern) = pattern else {
                self.error(
                    "E0218",
                    format!("pattern does not match enum `{}`", enum_info.decl.name),
                    pattern.span(),
                    None,
                );
                continue;
            };
            let same_enum = variant_pattern.enum_name == enum_info.decl.name;
            if !same_enum {
                self.error(
                    "E0218",
                    format!(
                        "pattern matches enum `{}`, but the scrutinee has type `{}`",
                        variant_pattern.enum_name, enum_info.decl.name
                    ),
                    variant_pattern.enum_name_span,
                    note(format!(
                        "use `{}.Variant` patterns or a `_` wildcard",
                        enum_info.decl.name
                    )),
                );
            }
            let variant = if same_enum {
                enum_info.variants.get(&variant_pattern.variant_name).cloned()
            } else {
                None
            };
            if same_enum && variant.is_none() {
                let notes = if !enum_info.order.is_empty() {
                    Some(vec![format!(
                        "available variants: {}",
                        available_names(
                            &enum_info
                                .order
                                .iter()
                                .map(|item| item.name.clone())
                                .collect::<Vec<_>>()
                        )
                    )])
                } else {
                    None
                };
                self.error(
                    "E0221",
                    format!(
                        "enum `{}` has no variant `{}`",
                        enum_info.decl.name, variant_pattern.variant_name
                    ),
                    variant_pattern.variant_span,
                    notes,
                );
            }

            let all_payload_irrefutable = variant_pattern
                .patterns
                .as_ref()
                .is_none_or(|pats| pats.iter().all(Self::is_irrefutable_pattern));

            if same_enum && variant.is_some() && !wildcard_seen && unguarded && all_payload_irrefutable {
                if covered.contains(&variant_pattern.variant_name) {
                    self.error(
                        "E0213",
                        format!(
                            "unreachable match arm: variant `{}.{}` is already covered",
                            enum_info.decl.name, variant_pattern.variant_name
                        ),
                        variant_pattern.span,
                        note("remove this duplicate arm"),
                    );
                } else {
                    covered.insert(variant_pattern.variant_name.clone());
                }
            }

            let arg_count = variant_pattern
                .patterns
                .as_ref()
                .map(|p| p.len())
                .unwrap_or(variant_pattern.bindings.len());

            if let Some(variant) = &variant {
                if variant.payload.is_empty() {
                    if arg_count > 0 {
                        self.error(
                            "E0218",
                            format!(
                                "unit variant `{}.{}` binds no payload, but the pattern has {} {}",
                                enum_info.decl.name,
                                variant.name,
                                arg_count,
                                plural(arg_count, "binding", None)
                            ),
                            variant_pattern.span,
                            note(format!(
                                "write `{}.{}` without parentheses",
                                enum_info.decl.name, variant.name
                            )),
                        );
                    }
                } else if arg_count != variant.payload.len() {
                    self.error(
                        "E0218",
                        format!(
                            "variant `{}.{}` has {} payload {}, but the pattern binds {}",
                            enum_info.decl.name,
                            variant.name,
                            variant.payload.len(),
                            plural(variant.payload.len(), "field", None),
                            arg_count
                        ),
                        variant_pattern.span,
                        note(format!(
                            "expected pattern: `{}.{}({})`",
                            enum_info.decl.name,
                            variant.name,
                            variant
                                .payload
                                .iter()
                                .map(|_| "_")
                                .collect::<Vec<_>>()
                                .join(", ")
                        )),
                    );
                }
            }

            self.push_scope();
            let enum_params = &enum_info.type_params;
            let mut type_arg_mapping: HashMap<usize, Type> = HashMap::new();
            for (index, param) in enum_params.iter().enumerate() {
                type_arg_mapping.insert(
                    param.id,
                    scrutinee_args[index].clone(),
                );
            }
            if let Some(patterns) = &variant_pattern.patterns {
                for (index, subpat) in patterns.iter().enumerate() {
                    let mut binding_type = error_type();
                    if let Some(variant) = &variant {
                        if index < variant.payload.len() {
                            let payload_type = &variant.payload[index];
                            if !matches!(payload_type, Type::Error) {
                                let substituted = substitute_type(payload_type, &type_arg_mapping);
                                if !matches!(substituted, Type::Error) {
                                    binding_type = substituted;
                                }
                            }
                        }
                    }
                    self.check_nested_pattern(subpat, &binding_type);
                }
            } else {
                for (index, binding) in variant_pattern.bindings.iter().enumerate() {
                    if binding.name == "_" {
                        continue;
                    }
                    let mut binding_type = error_type();
                    if let Some(variant) = &variant {
                        if index < variant.payload.len() {
                            let payload_type = &variant.payload[index];
                            if !matches!(payload_type, Type::Error) {
                                let substituted = substitute_type(payload_type, &type_arg_mapping);
                                binding_type = if matches!(substituted, Type::Error) {
                                    error_type()
                                } else {
                                    substituted
                                };
                            }
                        }
                    }
                    self.declare_local(
                        binding.name.clone(),
                        binding.span,
                        binding_type,
                        false,
                        LocalKind::Match,
                    );
                }
            }
            self.check_arm_guard(&arm.guard);
            let arm_type = self.check_expr(&arm.body, expected.clone());
            self.pop_scope();

            if matches!(arm_type, Type::Never) {
                continue;
            }
            if matches!(arm_type, Type::Error) {
                saw_error = true;
                continue;
            }
            result_type = Some(match result_type {
                None => arm_type,
                Some(previous) => self.unify(
                    previous,
                    arm_type,
                    arm.body.span(),
                    "`match` arms have incompatible types",
                ),
            });
        }

        if !wildcard_seen {
            let missing: Vec<String> = enum_info
                .order
                .iter()
                .filter(|variant| !covered.contains(&variant.name))
                .map(|variant| format!("`{}.{}`", enum_info.decl.name, variant.name))
                .collect();
            if !missing.is_empty() {
                self.error(
                    "E0212",
                    format!("non-exhaustive match: missing {}", missing.join(", ")),
                    expr.span,
                    note("add the missing arm(s) or a `_` wildcard arm"),
                );
            }
        }

        if let Some(result) = result_type {
            return result;
        }
        if saw_error {
            error_type()
        } else {
            never_type()
        }
    }
}

fn same_kind(left: &Type, right: &Type) -> bool {
    match (left, right) {
        (Type::Number, Type::Number)
        | (Type::String, Type::String)
        | (Type::Boolean, Type::Boolean)
        | (Type::Void, Type::Void)
        | (Type::Never, Type::Never)
        | (Type::Error, Type::Error)
        | (Type::Array(_), Type::Array(_))
        | (Type::Object { .. }, Type::Object { .. })
        | (Type::Enum { .. }, Type::Enum { .. }) => true,
        (Type::TypeParam { id: a, .. }, Type::TypeParam { id: b, .. }) => a == b,
        _ => false,
    }
}

pub fn check_program(program: &Program) -> CheckResult {
    Checker::new().run(program)
}
