use super::*;
use crate::ast::*;
use crate::types::*;

impl Checker {
    pub(super) fn push_scope(&mut self) {
        self.scopes.push(Scope::default());
    }

    pub(super) fn pop_scope(&mut self) {
        let Some(scope) = self.scopes.pop() else {
            return;
        };
        for (_, local) in &scope.entries {
            self.report_scope_local(local);
        }
    }

    pub(super) fn report_scope_local(&mut self, local: &LocalInfo) {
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
    pub(super) fn check_capture(&mut self, name: &str, span: Span) {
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

    pub(super) fn infer_arrow(&mut self, expr: &ArrowExpr) -> Type {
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

    pub(super) fn lookup_local(&self, name: &str) -> Option<LocalInfo> {
        for scope in self.scopes.iter().rev() {
            if let Some(local) = scope.get(name) {
                return Some(local.clone());
            }
        }
        None
    }

    pub(super) fn mark_local_used(&mut self, name: &str) {
        for scope in self.scopes.iter_mut().rev() {
            if let Some(local) = scope.get_mut(name) {
                local.used = true;
                return;
            }
        }
    }

    pub(super) fn mark_local_mutated(&mut self, name: &str) {
        for scope in self.scopes.iter_mut().rev() {
            if let Some(local) = scope.get_mut(name) {
                local.mutated = true;
                return;
            }
        }
    }

    pub(super) fn declare_local(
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

    pub(super) fn declare_param(&mut self, param: &Param, ty: Type) {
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

    pub(super) fn bind_binding_pattern(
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

}
