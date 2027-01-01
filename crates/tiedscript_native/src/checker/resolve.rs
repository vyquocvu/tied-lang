use super::*;
use crate::ast::*;
use crate::types::*;
use std::collections::{HashMap, HashSet};

impl Checker {
    pub(super) fn create_type_params(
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

    pub(super) fn extract_refinement_bounds(expr: &Expr) -> (Option<f64>, bool, Option<f64>, bool) {
        let mut min: Option<f64> = None;
        let mut min_inc = true;
        let mut max: Option<f64> = None;
        let mut max_inc = true;
        fn walk(
            e: &Expr,
            min: &mut Option<f64>,
            min_inc: &mut bool,
            max: &mut Option<f64>,
            max_inc: &mut bool,
        ) {
            if let Expr::Binary(b) = e {
                if b.op == BinaryOperator::And {
                    walk(&b.left, min, min_inc, max, max_inc);
                    walk(&b.right, min, min_inc, max, max_inc);
                    return;
                }
                let val_of = |x: &Expr| -> Option<f64> {
                    match x {
                        Expr::Number(n) => Some(n.value),
                        Expr::Unary(u) if u.op == UnaryOperator::Minus => {
                            if let Expr::Number(n) = u.operand.as_ref() {
                                Some(-n.value)
                            } else {
                                None
                            }
                        }
                        _ => None,
                    }
                };
                if let Expr::Identifier(id) = b.left.as_ref() {
                    if id.name == "self" {
                        if let Some(v) = val_of(&b.right) {
                            match b.op {
                                BinaryOperator::GreaterEqual => { *min = Some(v); *min_inc = true; }
                                BinaryOperator::Greater => { *min = Some(v); *min_inc = false; }
                                BinaryOperator::LessEqual => { *max = Some(v); *max_inc = true; }
                                BinaryOperator::Less => { *max = Some(v); *max_inc = false; }
                                _ => {}
                            }
                        }
                    }
                }
            }
        }
        walk(expr, &mut min, &mut min_inc, &mut max, &mut max_inc);
        (min, min_inc, max, max_inc)
    }

    pub(super) fn collect_types(&mut self, program: &Program) {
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
                Decl::Refinement(ref_decl) => {
                    let base = self.resolve_type_expr(&ref_decl.base_type, TypeContext::Value, &TypeEnv::new());
                    let (min, min_inc, max, max_inc) = Self::extract_refinement_bounds(&ref_decl.predicate);
                    self.refinements.insert(
                        ref_decl.name.clone(),
                        Type::Refined {
                            name: ref_decl.name.clone(),
                            base: Box::new(base),
                            min,
                            max,
                            min_inclusive: min_inc,
                            max_inclusive: max_inc,
                        },
                    );
                }
                Decl::Function(_) | Decl::Extern(_) => unreachable!(),
            }
        }
    }

    pub(super) fn resolve_enums(&mut self) {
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

    pub(super) fn resolve_aliases(&mut self) {
        for index in 0..self.aliases.len() {
            let span = self.aliases[index].decl.name_span;
            let _ = self.ensure_alias_resolved(index, span);
        }
    }

    pub(super) fn ensure_alias_resolved(&mut self, index: usize, reference_span: Span) -> Type {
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

    pub(super) fn resolve_type_args(&mut self, type_args: &[TypeExpr], env: &TypeEnv) -> Vec<Type> {
        type_args
            .iter()
            .map(|arg| self.resolve_type_expr(arg, TypeContext::Value, env))
            .collect()
    }

    pub(super) fn resolve_type_expr(&mut self, type_expr: &TypeExpr, context: TypeContext, env: &TypeEnv) -> Type {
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
                    "number" | "f64" | "i32" | "i64" | "u32" | "u64" | "string" | "boolean" | "void" => {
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
                            "number" | "f64" => number_type(),
                            "i32" => int_type(IntKind::I32),
                            "i64" => int_type(IntKind::I64),
                            "u32" => int_type(IntKind::U32),
                            "u64" => int_type(IntKind::U64),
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
                        if let Some(refined) = self.refinements.get(&name).cloned() {
                            return refined;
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

    pub(super) fn is_extern_boundary_type(ty: &Type, allow_void: bool) -> bool {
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

    pub(super) fn collect_functions(&mut self, program: &Program) {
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
                        needs: Vec::new(),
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

    pub(super) fn check_main(&mut self, program: &Program) {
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

}
