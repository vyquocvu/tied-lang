use super::*;
use crate::ast::*;
use crate::types::*;
use std::collections::{HashMap, HashSet};

impl Checker {
    pub(super) fn type_args_span(type_args: &[TypeExpr], fallback: Span) -> Span {
        match (type_args.first(), type_args.last()) {
            (Some(first), Some(last)) => Span {
                start: first.span().start,
                end: last.span().end,
            },
            _ => fallback,
        }
    }

    pub(super) fn contains_own_type_param(&self, ty: &Type, own_ids: &HashSet<usize>) -> bool {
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

    pub(super) fn bind_pattern(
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

    pub(super) fn report_conflicts(&mut self, conflicts: &[InferenceConflict]) -> bool {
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

    pub(super) fn missing_type_arguments_message(description: &str, missing: &[TypeParamInfo]) -> String {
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

    pub(super) fn check_generic_arguments(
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
                if let Some(field_path) = find_readonly_violation(&item.arg_type, &instantiated) {
                    self.error(
                        "E0242",
                        format!(
                            "cannot assign `{}` to `{}`: readonly field `{}` cannot become mutable",
                            type_to_string(&item.arg_type),
                            type_to_string(&instantiated),
                            field_path
                        ),
                        item.arg.span(),
                        note(format!(
                            "mark field `{}` as `readonly` on the target type or construct a new mutable object",
                            field_path
                        )),
                    );
                } else {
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
                }
                has_error = true;
            }
        }

        (has_error, saw_never)
    }

    pub(super) fn infer_enum_constructor(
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

    pub(super) fn check_value_call(&mut self, expr: &CallExpr, callee_type: Type, name: &str) -> Type {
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

    pub(super) fn infer_call(&mut self, expr: &CallExpr, expected: Option<Type>) -> Type {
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

        if matches!(name.as_str(), "i32" | "i64" | "u32" | "u64" | "f64") {
            let target_ty = match name.as_str() {
                "i32" => int_type(IntKind::I32),
                "i64" => int_type(IntKind::I64),
                "u32" => int_type(IntKind::U32),
                "u64" => int_type(IntKind::U64),
                _ => number_type(),
            };
            if expr.args.len() != 1 {
                self.error(
                    "E0205",
                    format!("`{name}` expects 1 argument, found {}", expr.args.len()),
                    expr.span,
                    None,
                );
                return target_ty;
            }
            let arg_ty = self.check_expr(&expr.args[0], None);
            if !matches!(arg_ty, Type::Number | Type::Int(_) | Type::Never | Type::Error) {
                self.error(
                    "E0243",
                    format!("cannot convert `{}` to `{name}`", type_to_string(&arg_ty)),
                    expr.args[0].span(),
                    None,
                );
            }
            return target_ty;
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
        if !function.decl.needs.is_empty() && self.current_fn_name != "main" {
            for req in &function.decl.needs {
                if self.current_effects.contains(req) {
                    self.used_effects.insert(req.clone());
                } else {
                    self.error(
                        "E0260",
                        format!(
                            "function `{}` requires effect `{}`, which is not declared in `{}`'s `needs` clause",
                            function.decl.name,
                            req,
                            self.current_fn_name
                        ),
                        expr.span,
                        note(format!("add `needs {{ {} }}` to function `{}`", req, self.current_fn_name)),
                    );
                }
            }
        }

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

    pub(super) fn infer_print(&mut self, expr: &CallExpr) -> Type {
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

    pub(super) fn infer_panic(&mut self, expr: &CallExpr) -> Type {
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

    pub(super) fn infer_has(&mut self, expr: &CallExpr) -> Type {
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

}
