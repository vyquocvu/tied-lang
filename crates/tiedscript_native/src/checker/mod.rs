mod calls;
mod env;
mod expr;
mod ops;
mod pat_match;
mod resolve;
mod stmt;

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
    moved_locals: HashSet<String>,
    refinements: HashMap<String, Type>,
    current_fn_name: String,
    current_effects: HashSet<String>,
    used_effects: HashSet<String>,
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
            moved_locals: HashSet::new(),
            refinements: HashMap::new(),
            current_fn_name: String::new(),
            current_effects: HashSet::new(),
            used_effects: HashSet::new(),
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

}

fn same_kind(left: &Type, right: &Type) -> bool {
    match (left, right) {
        (Type::Int(a), Type::Int(b)) => a == b,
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
