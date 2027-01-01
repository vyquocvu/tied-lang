use super::*;
use crate::ast::*;
use crate::types::*;

impl Checker {
    pub(super) fn check_function(&mut self, info: &FunctionInfo) {
        self.scopes = Vec::new();
        self.loop_depth = 0;
        self.closure_floors.clear();
        self.present_fields.clear();
        self.in_async_fn = info.decl.is_async;
        self.current_fn_name = info.decl.name.clone();
        self.current_effects = info.decl.needs.iter().cloned().collect();
        self.used_effects.clear();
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
        if info.decl.name != "main" {
            for eff in &info.decl.needs {
                if !self.used_effects.contains(eff) {
                    self.warning(
                        "W0306",
                        format!("declared effect `{}` in `needs` is never used by `{}`", eff, info.decl.name),
                        info.decl.name_span,
                        None,
                    );
                }
            }
        }
        self.current_effects.clear();
        self.used_effects.clear();
        self.current_fn_name.clear();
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

    pub(super) fn check_block(&mut self, block: &Block, push_scope: bool) -> Type {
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

    pub(super) fn check_stmt(&mut self, stmt: &Stmt) -> Type {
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
            Stmt::Defer(defer_stmt) => {
                let _ = self.check_block(&defer_stmt.body, true);
                void_type()
            }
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

    pub(super) fn check_var_decl(&mut self, stmt: &VarDeclStmt) -> Type {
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

    pub(super) fn check_return(&mut self, stmt: &ReturnStmt) -> Type {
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

    pub(super) fn collect_has_narrowings(expr: &Expr, positive: bool, out: &mut Vec<(String, String)>) {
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

    pub(super) fn check_if_stmt(&mut self, stmt: &IfStmt) -> Type {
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

    pub(super) fn check_while_stmt(&mut self, stmt: &WhileStmt) -> Type {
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

    pub(super) fn check_for_stmt(&mut self, stmt: &ForStmt) -> Type {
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

    pub(super) fn check_for_of_stmt(&mut self, stmt: &ForOfStmt) -> Type {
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

}
