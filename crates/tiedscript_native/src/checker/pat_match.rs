use super::*;
use crate::ast::*;
use crate::types::*;
use std::collections::{HashMap, HashSet};

impl Checker {
    pub(super) fn unify(&mut self, left: Type, right: Type, span: Span, context: &str) -> Type {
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

    pub(super) fn is_irrefutable_pattern(pattern: &Pattern) -> bool {
        matches!(pattern, Pattern::Wildcard(_) | Pattern::Binding(_))
    }

    pub(super) fn check_arm_guard(&mut self, guard: &Option<Expr>) {
        if let Some(guard_expr) = guard {
            let _ = self.check_expr(guard_expr, Some(boolean_type()));
        }
    }

    pub(super) fn check_nested_pattern(&mut self, pattern: &Pattern, ty: &Type) {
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

    pub(super) fn infer_primitive_match(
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

    pub(super) fn is_irrefutable_for_type(pattern: &Pattern, ty: &Type) -> bool {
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

    pub(super) fn infer_structural_match(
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

    pub(super) fn infer_match(&mut self, expr: &MatchExpr, expected: Option<Type>) -> Type {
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
