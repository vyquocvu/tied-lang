use super::*;
use crate::ast::*;
use crate::types::*;
use std::collections::HashSet;

impl Checker {
    pub(super) fn check_expr(&mut self, expr: &Expr, expected: Option<Type>) -> Type {
        let actual = self.infer_expr(expr, expected.clone());
        let result = match &expected {
            None => actual,
            Some(expected) if matches!(expected, Type::Error) => actual,
            Some(expected) => {
                if is_assignable(&actual, expected) {
                    actual
                } else if let Type::Refined { name, .. } = expected {
                    self.error(
                        "E0271",
                        format!(
                            "cannot assign unvalidated `{}` to refined type `{}`",
                            type_to_string(&actual),
                            name
                        ),
                        expr.span(),
                        note("use a valid compile-time literal or validate the value before assigning"),
                    );
                    expected.clone()
                } else if let Some(field_path) = find_readonly_violation(&actual, expected) {
                    self.error(
                        "E0242",
                        format!(
                            "cannot assign `{}` to `{}`: readonly field `{}` cannot become mutable",
                            type_to_string(&actual),
                            type_to_string(expected),
                            field_path
                        ),
                        expr.span(),
                        note(format!(
                            "mark field `{}` as `readonly` on the target type or construct a new mutable object",
                            field_path
                        )),
                    );
                    expected.clone()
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

    pub(super) fn infer_expr(&mut self, expr: &Expr, expected: Option<Type>) -> Type {
        match expr {
            Expr::Number(lit) => {
                if let Some(Type::Refined { name, base, min, max, min_inclusive, max_inclusive }) = expected {
                    let mut violated = false;
                    if let Some(lo) = min {
                        if (min_inclusive && lit.value < lo) || (!min_inclusive && lit.value <= lo) {
                            violated = true;
                        }
                    }
                    if let Some(hi) = max {
                        if (max_inclusive && lit.value > hi) || (!max_inclusive && lit.value >= hi) {
                            violated = true;
                        }
                    }
                    if violated {
                        self.error(
                            "E0270",
                            format!("literal `{}` violates refinement constraint for `{}`", lit.value, name),
                            lit.span,
                            note("provide a value within the refined range"),
                        );
                    }
                    return Type::Refined {
                        name,
                        base,
                        min,
                        max,
                        min_inclusive,
                        max_inclusive,
                    };
                }
                if let Some(Type::Int(kind)) = expected {
                    let (min_v, max_v) = kind.bounds();
                    if lit.value.fract() != 0.0 || lit.value < min_v || lit.value > max_v {
                        self.error(
                            "E0243",
                            format!(
                                "numeric literal `{}` is out of range or not a valid `{}` integer",
                                lit.value,
                                kind.name()
                            ),
                            lit.span,
                            None,
                        );
                    }
                    int_type(kind)
                } else {
                    number_type()
                }
            }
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
            Expr::Try(try_expr) => self.infer_try(try_expr),
            Expr::Move(move_expr) => {
                let ty = self.check_expr(&move_expr.expr, expected);
                if let Expr::Identifier(id) = move_expr.expr.as_ref() {
                    if self.lookup_local(&id.name).is_some() {
                        self.moved_locals.insert(id.name.clone());
                    }
                }
                ty
            }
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

    pub(super) fn infer_template(&mut self, expr: &TemplateLiteral) -> Type {
        for sub in &expr.expressions {
            let ty = self.check_expr(sub, None);
            if !matches!(
                ty,
                Type::String | Type::Number | Type::Int(_) | Type::Refined { .. } | Type::Boolean | Type::Never | Type::Error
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

    pub(super) fn report_name_not_value(&mut self, name: &str, span: Span) {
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

    pub(super) fn infer_identifier(&mut self, expr: &IdentifierExpr) -> Type {
        if let Some(local) = self.lookup_local(&expr.name) {
            if self.moved_locals.contains(&expr.name) {
                self.error(
                    "E0250",
                    format!("use of moved value `{}`", expr.name),
                    expr.span,
                    note("value was moved earlier; reassign it or avoid using it after `move`"),
                );
            }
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

    pub(super) fn infer_array(&mut self, expr: &ArrayLiteral, expected: Option<Type>) -> Type {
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

    pub(super) fn infer_object_literal(&mut self, expr: &ObjectLiteral, expected: Option<Type>) -> Type {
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

}
