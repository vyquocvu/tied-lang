use super::*;
use crate::ast::*;
use crate::types::*;
use std::collections::HashMap;

impl Checker {
    pub(super) fn infer_field(&mut self, expr: &FieldAccessExpr, expected: Option<Type>) -> Type {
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

    pub(super) fn field_type(&mut self, object_type_value: &Type, field: &str, span: Span, mode: FieldMode) -> Type {
        self.field_type_inner(object_type_value, field, span, mode, false)
    }

    pub(super) fn field_type_inner(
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

    pub(super) fn infer_index(&mut self, expr: &IndexExpr) -> Type {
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

    pub(super) fn infer_unary(&mut self, expr: &UnaryExpr) -> Type {
        let operand_type = self.check_expr(&expr.operand, None);
        if matches!(operand_type, Type::Error) {
            return error_type();
        }
        if matches!(operand_type, Type::Never) {
            return never_type();
        }
        match expr.op {
            UnaryOperator::Minus => {
                if let Type::Int(kind) = operand_type {
                    if kind.is_signed() {
                        return int_type(kind);
                    }
                    self.error(
                        "E0209",
                        format!("cannot apply unary `-` to unsigned integer type `{}`", kind.name()),
                        expr.span,
                        None,
                    );
                    return error_type();
                }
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

    pub(super) fn check_target_mutability(&mut self, target: &AssignTarget, span: Span) {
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

    pub(super) fn infer_update(&mut self, expr: &UpdateExpr) -> Type {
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

    pub(super) fn infer_conditional(&mut self, expr: &ConditionalExpr, expected: Option<Type>) -> Type {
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

    pub(super) fn is_result_enum(name: &str) -> bool {
        name == "Result" || (name.starts_with("__tied_m") && name.ends_with("_Result"))
    }

    pub(super) fn is_option_enum(name: &str) -> bool {
        name == "Option" || (name.starts_with("__tied_m") && name.ends_with("_Option"))
    }

    pub(super) fn infer_try(&mut self, expr: &TryExpr) -> Type {
        let inner = self.check_expr(&expr.expr, None);
        if matches!(inner, Type::Error | Type::Never) {
            return inner;
        }
        let expected_ret = if self.in_async_fn {
            match &self.current_return {
                Type::Promise(inner_ret) => inner_ret.as_ref().clone(),
                other => other.clone(),
            }
        } else {
            self.current_return.clone()
        };

        match &inner {
            Type::Enum { name, type_args } if Self::is_result_enum(name) && type_args.len() == 2 => {
                let ok_ty = type_args[0].clone();
                let err_ty = type_args[1].clone();
                match &expected_ret {
                    Type::Enum {
                        name: ret_name,
                        type_args: ret_args,
                    } if Self::is_result_enum(ret_name) && ret_args.len() == 2 => {
                        if !is_assignable(&err_ty, &ret_args[1]) {
                            self.error(
                                "E0246",
                                format!(
                                    "`?` cannot convert error type `{}` to enclosing function error type `{}`",
                                    type_to_string(&err_ty),
                                    type_to_string(&ret_args[1])
                                ),
                                expr.span,
                                note("align the error types or map the error before using `?`"),
                            );
                        }
                        ok_ty
                    }
                    _ => {
                        self.error(
                            "E0245",
                            format!(
                                "`?` on `{}` requires the enclosing function to return `Result<_, _>`, found `{}`",
                                type_to_string(&inner),
                                type_to_string(&self.current_return)
                            ),
                            expr.span,
                            note("change the function return type to `Result<..., ...>` or handle the error with `match`/`??`"),
                        );
                        ok_ty
                    }
                }
            }
            Type::Enum { name, type_args } if Self::is_option_enum(name) && type_args.len() == 1 => {
                let some_ty = type_args[0].clone();
                match &expected_ret {
                    Type::Enum {
                        name: ret_name,
                        type_args: ret_args,
                    } if Self::is_option_enum(ret_name) && ret_args.len() == 1 => some_ty,
                    _ => {
                        self.error(
                            "E0245",
                            format!(
                                "`?` on `{}` requires the enclosing function to return `Option<_>`, found `{}`",
                                type_to_string(&inner),
                                type_to_string(&self.current_return)
                            ),
                            expr.span,
                            note("change the function return type to `Option<...>` or provide a fallback with `??`"),
                        );
                        some_ty
                    }
                }
            }
            _ => {
                self.error(
                    "E0245",
                    format!(
                        "`?` operator can only be applied to `Result<T, E>` or `Option<T>`, found `{}`",
                        type_to_string(&inner)
                    ),
                    expr.span,
                    None,
                );
                error_type()
            }
        }
    }

    pub(super) fn infer_binary(&mut self, expr: &BinaryExpr) -> Type {
        if expr.op == BinaryOperator::Coalesce {
            let left = self.check_expr(&expr.left, None);
            if matches!(left, Type::Error) {
                let _ = self.check_expr(&expr.right, None);
                return error_type();
            }
            if matches!(left, Type::Never) {
                let _ = self.check_expr(&expr.right, None);
                return never_type();
            }
            let inner_ty = match &left {
                Type::Enum { name, type_args }
                    if Self::is_option_enum(name) && type_args.len() == 1 =>
                {
                    Some(type_args[0].clone())
                }
                Type::Enum { name, type_args }
                    if Self::is_result_enum(name) && type_args.len() == 2 =>
                {
                    Some(type_args[0].clone())
                }
                _ => None,
            };
            if let Some(expected_right) = inner_ty {
                let _ = self.check_expr(&expr.right, Some(expected_right.clone()));
                return expected_right;
            }
            let _ = self.check_expr(&expr.right, None);
            self.error(
                "E0209",
                format!(
                    "operator `??` requires `Option<T>` or `Result<T, E>` on the left-hand side, found `{}`",
                    type_to_string(&left)
                ),
                expr.left.span(),
                None,
            );
            return error_type();
        }
        let left = self.check_expr(&expr.left, None);
        let right_expected = match &left {
            Type::Int(k) if matches!(expr.right.as_ref(), Expr::Number(_)) => Some(int_type(*k)),
            _ => None,
        };
        let right = self.check_expr(&expr.right, right_expected);
        self.binary_result(expr, left, right)
    }

    pub(super) fn binary_result(&mut self, expr: &BinaryExpr, left: Type, right: Type) -> Type {
        if matches!(left, Type::Error) || matches!(right, Type::Error) {
            return error_type();
        }
        let left_never = matches!(left, Type::Never);
        let right_never = matches!(right, Type::Never);
        let op = expr.op;

        match op {
            BinaryOperator::Coalesce => unreachable!(),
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
                if let (Type::Int(lk), Type::Int(rk)) = (&left, &right) {
                    if lk == rk {
                        return boolean_type();
                    }
                    self.error(
                        "E0243",
                        format!(
                            "cannot compare numeric types `{}` and `{}` without an explicit conversion",
                            lk.name(),
                            rk.name()
                        ),
                        expr.span,
                        None,
                    );
                    return error_type();
                }
                if (matches!(left, Type::Int(_)) && matches!(right, Type::Number))
                    || (matches!(left, Type::Number) && matches!(right, Type::Int(_)))
                {
                    self.error(
                        "E0243",
                        format!(
                            "cannot compare numeric types `{}` and `{}` without an explicit conversion",
                            type_to_string(&left),
                            type_to_string(&right)
                        ),
                        expr.span,
                        None,
                    );
                    return error_type();
                }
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
                if let (Type::Int(lk), Type::Int(rk)) = (&left, &right) {
                    if lk == rk {
                        return int_type(*lk);
                    }
                    self.error(
                        "E0243",
                        format!(
                            "cannot mix numeric types `{}` and `{}` without an explicit conversion",
                            lk.name(),
                            rk.name()
                        ),
                        expr.span,
                        None,
                    );
                    return error_type();
                }
                if (matches!(left, Type::Int(_)) && matches!(right, Type::Number))
                    || (matches!(left, Type::Number) && matches!(right, Type::Int(_)))
                {
                    self.error(
                        "E0243",
                        format!(
                            "cannot mix numeric types `{}` and `{}` without an explicit conversion",
                            type_to_string(&left),
                            type_to_string(&right)
                        ),
                        expr.span,
                        None,
                    );
                    return error_type();
                }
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
                if let (Type::Int(lk), Type::Int(rk)) = (&left, &right) {
                    if lk == rk {
                        return int_type(*lk);
                    }
                    self.error(
                        "E0243",
                        format!(
                            "cannot mix numeric types `{}` and `{}` without an explicit conversion",
                            lk.name(),
                            rk.name()
                        ),
                        expr.span,
                        None,
                    );
                    return error_type();
                }
                if (matches!(left, Type::Int(_)) && matches!(right, Type::Number))
                    || (matches!(left, Type::Number) && matches!(right, Type::Int(_)))
                {
                    self.error(
                        "E0243",
                        format!(
                            "cannot mix numeric types `{}` and `{}` without an explicit conversion",
                            type_to_string(&left),
                            type_to_string(&right)
                        ),
                        expr.span,
                        None,
                    );
                    return error_type();
                }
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

    pub(super) fn infer_assign(&mut self, expr: &AssignExpr) -> Type {
        let target = self.resolve_assign_target(&expr.target);
        self.check_target_mutability(&target, expr.target.span());

        if expr.op == AssignOperator::Equal {
            if let Expr::Identifier(id) = expr.target.as_ref() {
                self.moved_locals.remove(&id.name);
            }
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

    pub(super) fn resolve_assign_target(&mut self, expr: &Expr) -> AssignTarget {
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

    pub(super) fn report_assign_non_local(&mut self, name: &str, span: Span) {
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

}
