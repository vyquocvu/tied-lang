use crate::types::IntKind;
use crate::ast::*;
use crate::checker::VariantUse;
use crate::types::Type;
use std::collections::{HashMap, HashSet};

fn is_value_type(ty: &Type) -> bool {
    !matches!(ty, Type::Void | Type::Never)
}

fn c_quote_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for b in s.bytes() {
        match b {
            b'"' => out.push_str("\\\""),
            b'\\' => out.push_str("\\\\"),
            b'\n' => out.push_str("\\n"),
            b'\r' => out.push_str("\\r"),
            b'\t' => out.push_str("\\t"),
            b'\0' => out.push_str("\\0"),
            0x20..=0x7e => out.push(b as char),
            other => out.push_str(&format!("\\{other:03o}")),
        }
    }
    out.push('"');
    out
}

fn c_number_string(value: f64) -> String {
    if value.is_nan() {
        "NAN".to_string()
    } else if value == f64::INFINITY {
        "INFINITY".to_string()
    } else if value == f64::NEG_INFINITY {
        "-INFINITY".to_string()
    } else if value == 0.0 && value.is_sign_negative() {
        "-0.0".to_string()
    } else {
        let mut s = format!("{value:?}");
        if !s.contains('.') && !s.contains('e') && !s.contains('E') {
            s.push_str(".0");
        }
        s
    }
}

enum CLoopContext {
    Native,
    ForContinue(String),
}

struct CCodeGenerator<'a> {
    types: &'a HashMap<usize, Type>,
    variant_uses: &'a HashMap<usize, VariantUse>,
    top_functions: HashSet<String>,
    hoisted_fns: Vec<String>,
    lines: Vec<String>,
    indent_level: usize,
    temp_counter: usize,
    arrow_counter: usize,
    loop_stack: Vec<CLoopContext>,
    defer_scopes: Vec<Vec<Block>>,
    current_fn_async: bool,
    const_locals: HashSet<String>,
    local_bindings: HashSet<String>,
}

impl<'a> CCodeGenerator<'a> {
    fn new(
        program: &Program,
        types: &'a HashMap<usize, Type>,
        variant_uses: &'a HashMap<usize, VariantUse>,
    ) -> Self {
        let mut top_functions = HashSet::new();
        for decl in &program.decls {
            match decl {
                Decl::Function(f) => {
                    top_functions.insert(f.name.clone());
                }
                Decl::Enum(e) => {
                    top_functions.insert(e.name.clone());
                }
                _ => {}
            }
        }
        CCodeGenerator {
            types,
            variant_uses,
            top_functions,
            hoisted_fns: Vec::new(),
            lines: Vec::new(),
            indent_level: 0,
            temp_counter: 0,
            arrow_counter: 0,
            loop_stack: Vec::new(),
            defer_scopes: Vec::new(),
            current_fn_async: false,
            const_locals: HashSet::new(),
            local_bindings: HashSet::new(),
        }
    }

    fn fresh(&mut self) -> String {
        let name = format!("__tied_{}", self.temp_counter);
        self.temp_counter += 1;
        name
    }

    fn emit(&mut self, line: &str) {
        self.lines
            .push(format!("{}{}", "  ".repeat(self.indent_level), line));
    }

    fn type_of(&self, expr: &Expr) -> Type {
        self.types
            .get(&expr.id())
            .cloned()
            .unwrap_or(Type::Error)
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

    fn generate(mut self, program: &Program) -> String {
        let mut protos = Vec::new();
        for decl in &program.decls {
            if let Decl::Function(f) = decl {
                protos.push(format!(
                    "static TiedVal __fn_{}(TiedVal* __tied_fn_env, int __tied_fn_argc, TiedVal* __tied_fn_argv);",
                    f.name
                ));
            }
        }

        let mut fn_bodies = Vec::new();
        for decl in &program.decls {
            if let Decl::Function(f) = decl {
                self.lines.clear();
                self.indent_level = 0;
                self.emit_function(f);
                fn_bodies.push(self.lines.join("\n"));
            }
        }

        let mut out = String::new();
        out.push_str(C_RUNTIME_HEADER);
        out.push('\n');
        for p in &protos {
            out.push_str(p);
            out.push('\n');
        }
        out.push('\n');
        for h in &self.hoisted_fns {
            out.push_str(h);
            out.push_str("\n\n");
        }
        for b in &fn_bodies {
            out.push_str(b);
            out.push_str("\n\n");
        }
        out.push_str(
            "int main(int argc, char** argv) {\n#ifdef _WIN32\n  _setmode(_fileno(stdout), _O_BINARY);\n  _setmode(_fileno(stderr), _O_BINARY);\n#endif\n  __tied_argc = argc;\n  __tied_argv = argv;\n  __fn_main(NULL, 0, NULL);\n  tied_event_loop_drain();\n  tied_arena_free();\n  return 0;\n}\n",
        );
        out
    }

    fn emit_function(&mut self, decl: &FunctionDecl) {
        self.current_fn_async = decl.is_async;
        self.const_locals.clear();
        self.local_bindings.clear();
        self.emit(&format!(
            "static TiedVal __fn_{}(TiedVal* __tied_fn_env, int __tied_fn_argc, TiedVal* __tied_fn_argv) {{",
            decl.name
        ));
        self.indent_level += 1;
        self.emit("(void)__tied_fn_env; (void)__tied_fn_argc; (void)__tied_fn_argv;");
        for (i, param) in decl.params.iter().enumerate() {
            if let Some(pattern) = &param.pattern {
                self.emit_binding_pattern(pattern, &format!("__tied_fn_argv[{i}]"), None);
            } else {
                self.const_locals.insert(param.name.clone());
                self.local_bindings.insert(param.name.clone());
                self.emit(&format!("TiedVal {} = __tied_fn_argv[{i}];", param.name));
            }
        }
        self.lower_block_statements(&decl.body);
        if decl.is_async {
            self.emit("return tied_promise_resolve(tied_void());");
        } else {
            self.emit("return tied_void();");
        }
        self.indent_level -= 1;
        self.emit("}");
        self.current_fn_async = false;
    }

    fn emit_binding_pattern(
        &mut self,
        pattern: &BindingPattern,
        source_c: &str,
        ty: Option<&Type>,
    ) {
        match pattern {
            BindingPattern::Identifier(id) => {
                let needs_clone = match ty {
                    Some(t) => matches!(t, Type::Object { .. } | Type::Array(_)),
                    None => true,
                };
                if needs_clone {
                    self.emit(&format!("TiedVal {} = tied_clone({source_c});", id.name));
                } else {
                    self.emit(&format!("TiedVal {} = {source_c};", id.name));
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
                    self.emit(&format!(
                        "TiedVal {sub} = tied_obj_get({source_c}, {});",
                        c_quote_string(&field.name)
                    ));
                    self.emit_binding_pattern(&field.pattern, &sub, field_ty);
                }
            }
            BindingPattern::Array(arr) => {
                let elem_ty = ty.and_then(|t| match t {
                    Type::Array(e) => Some(e.as_ref()),
                    _ => None,
                });
                for (i, elem) in arr.elements.iter().enumerate() {
                    let sub = self.fresh();
                    self.emit(&format!(
                        "TiedVal {sub} = tied_arr_get({source_c}, {i}.0);"
                    ));
                    self.emit_binding_pattern(elem, &sub, elem_ty);
                }
            }
        }
    }

    fn emit_defers_for_scope(&mut self, defers: &[Block]) {
        for d in defers.iter().rev() {
            self.lower_block_statements(d);
        }
    }

    fn emit_all_active_defers(&mut self) {
        let scopes = self.defer_scopes.clone();
        for scope in scopes.iter().rev() {
            self.emit_defers_for_scope(scope);
        }
    }

    fn lower_block_statements(&mut self, block: &Block) {
        self.defer_scopes.push(Vec::new());
        for stmt in &block.statements {
            self.lower_stmt(stmt);
        }
        if let Some(defers) = self.defer_scopes.pop() {
            self.emit_defers_for_scope(&defers);
        }
    }

    fn lower_stmt(&mut self, stmt: &Stmt) {
        match stmt {
            Stmt::Var(s) => self.lower_var_decl(s),
            Stmt::Return(s) => self.lower_return(s),
            Stmt::If(s) => self.lower_if(s),
            Stmt::While(s) => self.lower_while(s),
            Stmt::For(s) => self.lower_for(s),
            Stmt::ForOf(s) => self.lower_for_of(s),
            Stmt::Break(_) => self.emit("break;"),
            Stmt::Continue(_) => match self.loop_stack.last() {
                Some(CLoopContext::ForContinue(label)) => {
                    let lbl = label.clone();
                    self.emit(&format!("goto {lbl};"));
                }
                _ => self.emit("continue;"),
            },
            Stmt::Block(b) => {
                self.emit("{");
                self.indent_level += 1;
                self.lower_block_statements(&b.block);
                self.indent_level -= 1;
                self.emit("}");
            }
            Stmt::Defer(d) => {
                if let Some(scope) = self.defer_scopes.last_mut() {
                    scope.push(d.body.clone());
                }
            }
            Stmt::Expr(e) => {
                let ty = self.type_of(&e.expr);
                self.lower_expr(&e.expr, None, &ty);
            }
        }
    }

    fn lower_var_decl(&mut self, stmt: &VarDeclStmt) {
        let ty = self.type_of(&stmt.init);
        let is_const = stmt.decl_kind == DeclKind::Const;
        let can_elide_clone = is_const
            && matches!(&stmt.init, Expr::Identifier(id) if self.const_locals.contains(&id.name));
        let val = if can_elide_clone {
            self.materialize(&stmt.init)
        } else {
            self.materialize_value(&stmt.init)
        };
        if let Some(pattern) = &stmt.pattern {
            self.emit_binding_pattern(pattern, &val, Some(&ty));
        } else {
            if is_const {
                self.const_locals.insert(stmt.name.clone());
            }
            self.local_bindings.insert(stmt.name.clone());
            self.emit(&format!("TiedVal {} = {val};", stmt.name));
        }
    }

    fn lower_return(&mut self, stmt: &ReturnStmt) {
        let Some(value) = &stmt.value else {
            self.emit_all_active_defers();
            if self.current_fn_async {
                self.emit("return tied_promise_resolve(tied_void());");
            } else {
                self.emit("return tied_void();");
            }
            return;
        };
        let ty = self.type_of(value);
        if matches!(ty, Type::Never) {
            self.lower_expr(value, None, &ty);
            if self.current_fn_async {
                self.emit("return tied_promise_resolve(tied_void());");
            } else {
                self.emit("return tied_void();");
            }
            return;
        }
        let temp = self.materialize_value(value);
        self.emit_all_active_defers();
        if self.current_fn_async {
            self.emit(&format!("return tied_promise_resolve({temp});"));
        } else {
            self.emit(&format!("return {temp};"));
        }
    }

    fn lower_if(&mut self, stmt: &IfStmt) {
        let cond = self.materialize(&stmt.condition);
        self.emit(&format!("if (tied_as_bool({cond})) {{"));
        self.indent_level += 1;
        self.lower_block_statements(&stmt.then_branch);
        self.indent_level -= 1;
        if let Some(else_branch) = &stmt.else_branch {
            self.emit("} else {");
            self.indent_level += 1;
            match else_branch.as_ref() {
                ElseBranch::Block(b) => self.lower_block_statements(b),
                ElseBranch::If(i) => self.lower_if(i),
            }
            self.indent_level -= 1;
        }
        self.emit("}");
    }

    fn lower_while(&mut self, stmt: &WhileStmt) {
        self.emit("while (1) {");
        self.indent_level += 1;
        let cond = self.materialize(&stmt.condition);
        self.emit(&format!("if (!tied_as_bool({cond})) break;"));
        self.loop_stack.push(CLoopContext::Native);
        self.lower_block_statements(&stmt.body);
        self.loop_stack.pop();
        self.indent_level -= 1;
        self.emit("}");
    }

    fn lower_for(&mut self, stmt: &ForStmt) {
        self.emit("{");
        self.indent_level += 1;
        if let Some(init) = &stmt.init {
            match init.as_ref() {
                ForInit::Var(v) => self.lower_var_decl(v),
                ForInit::Expr(e) => {
                    let ty = self.type_of(e);
                    self.lower_expr(e, None, &ty);
                }
            }
        }
        let cont_label = format!("__tied_cont_{}", self.temp_counter);
        self.temp_counter += 1;
        self.emit("while (1) {");
        self.indent_level += 1;
        if let Some(cond) = &stmt.condition {
            let c = self.materialize(cond);
            self.emit(&format!("if (!tied_as_bool({c})) break;"));
        }
        self.loop_stack
            .push(CLoopContext::ForContinue(cont_label.clone()));
        self.lower_block_statements(&stmt.body);
        self.loop_stack.pop();
        self.emit(&format!("{cont_label}:;"));
        if let Some(update) = &stmt.update {
            let ty = self.type_of(update);
            self.lower_expr(update, None, &ty);
        }
        self.indent_level -= 1;
        self.emit("}");
        self.indent_level -= 1;
        self.emit("}");
    }

    fn lower_for_of(&mut self, stmt: &ForOfStmt) {
        let arr = self.materialize(&stmt.iterable);
        let idx = self.fresh();
        let len = self.fresh();
        let elem_ty = match self.type_of(&stmt.iterable) {
            Type::Array(e) => Some(*e),
            _ => None,
        };
        self.emit(&format!("int {len} = tied_arr_len({arr});"));
        self.emit(&format!("for (int {idx} = 0; {idx} < {len}; {idx}++) {{"));
        self.indent_level += 1;
        let item = self.fresh();
        self.emit(&format!("TiedVal {item} = tied_arr_get({arr}, (double){idx});"));
        if let Some(pattern) = &stmt.pattern {
            self.emit_binding_pattern(pattern, &item, elem_ty.as_ref());
        } else {
            self.emit(&format!("TiedVal {} = {item};", stmt.name));
        }
        self.loop_stack.push(CLoopContext::Native);
        self.lower_block_statements(&stmt.body);
        self.loop_stack.pop();
        self.indent_level -= 1;
        self.emit("}");
    }

    fn materialize(&mut self, expr: &Expr) -> String {
        let ty = self.type_of(expr);
        let temp = self.fresh();
        self.emit(&format!("TiedVal {temp} = tied_void();"));
        self.lower_expr(expr, Some(temp.clone()), &ty);
        temp
    }

    fn materialize_value(&mut self, expr: &Expr) -> String {
        let temp = self.materialize(expr);
        if self.is_place_aggregate(expr) {
            let copy = self.fresh();
            self.emit(&format!("TiedVal {copy} = tied_clone({temp});"));
            return copy;
        }
        temp
    }

    fn assign_target(&mut self, target: &Option<String>, val_c: &str, ty: &Type) {
        if let Some(t) = target {
            if is_value_type(ty) {
                self.emit(&format!("{t} = {val_c};"));
            }
        }
    }

    fn lower_expr(&mut self, expr: &Expr, target: Option<String>, ty: &Type) {
        match expr {
            Expr::Number(n) => {
                self.assign_target(&target, &format!("tied_num({})", c_number_string(n.value)), ty);
            }
            Expr::Boolean(b) => {
                self.assign_target(
                    &target,
                    &format!("tied_bool({})", if b.value { "true" } else { "false" }),
                    ty,
                );
            }
            Expr::String(s) => {
                self.assign_target(&target, &format!("tied_str({})", c_quote_string(&s.value)), ty);
            }
            Expr::Move(m) => {
                let inner = self.materialize(&m.expr);
                self.assign_target(&target, &inner, ty);
            }
            Expr::Await(await_expr) => {
                let inner = self.materialize(&await_expr.expr);
                self.assign_target(&target, &format!("tied_await({inner})"), ty);
            }
            Expr::Try(try_expr) => {
                let inner_ty = self.type_of(&try_expr.expr);
                let inner = self.materialize(&try_expr.expr);
                let fail_tag = match &inner_ty {
                    Type::Enum { name, type_args } if type_args.len() == 2 => format!("{name}.Err"),
                    Type::Enum { name, .. } => format!("{name}.None"),
                    _ => "Result.Err".to_string(),
                };
                self.emit(&format!(
                    "if ({inner}.tag == TIED_ENUM && strcmp({inner}.as.en->tag, {}) == 0) {{",
                    c_quote_string(&fail_tag)
                ));
                self.indent_level += 1;
                self.emit_all_active_defers();
                if self.current_fn_async {
                    self.emit(&format!("return tied_promise_resolve({inner});"));
                } else {
                    self.emit(&format!("return {inner};"));
                }
                self.indent_level -= 1;
                self.emit("}");
                self.assign_target(&target, &format!("{inner}.as.en->values[0]"), ty);
            }
            Expr::Template(t) => {
                let mut acc = self.fresh();
                let first_q = t.quasis.first().map(|s| s.as_str()).unwrap_or("");
                self.emit(&format!("TiedVal {acc} = tied_str({});", c_quote_string(first_q)));
                for (i, sub) in t.expressions.iter().enumerate() {
                    let sub_v = self.materialize(sub);
                    let s_v = self.fresh();
                    self.emit(&format!("TiedVal {s_v} = tied_to_str({sub_v});"));
                    let next_acc = self.fresh();
                    self.emit(&format!("TiedVal {next_acc} = tied_str_concat({acc}, {s_v});"));
                    acc = next_acc;
                    if let Some(q) = t.quasis.get(i + 1) {
                        if !q.is_empty() {
                            let next2 = self.fresh();
                            self.emit(&format!(
                                "TiedVal {next2} = tied_str_concat({acc}, tied_str({}));",
                                c_quote_string(q)
                            ));
                            acc = next2;
                        }
                    }
                }
                self.assign_target(&target, &acc, ty);
            }
            Expr::Identifier(id) => {
                if self.top_functions.contains(&id.name) && !self.local_bindings.contains(&id.name) {
                    self.assign_target(
                        &target,
                        &format!("tied_fn(__fn_{}, NULL, 0)", id.name),
                        ty,
                    );
                } else {
                    self.assign_target(&target, &id.name, ty);
                }
            }
            Expr::Array(arr) => {
                let temps: Vec<String> = arr
                    .elements
                    .iter()
                    .map(|el| self.materialize_value(el))
                    .collect();
                let out = self.fresh();
                self.emit(&format!("TiedVal {out} = tied_arr_new({});", temps.len()));
                for (i, t) in temps.iter().enumerate() {
                    self.emit(&format!("tied_arr_init({out}, {i}, {t});"));
                }
                self.assign_target(&target, &out, ty);
            }
            Expr::Object(obj) => {
                let temps: Vec<(String, String)> = obj
                    .fields
                    .iter()
                    .map(|f| (f.name.clone(), self.materialize_value(&f.value)))
                    .collect();
                let out = self.fresh();
                self.emit(&format!("TiedVal {out} = tied_obj_new({});", temps.len()));
                for (name, t) in &temps {
                    self.emit(&format!(
                        "tied_obj_init({out}, {}, {t});",
                        c_quote_string(name)
                    ));
                }
                self.assign_target(&target, &out, ty);
            }
            Expr::Unary(u) => {
                let op_v = self.materialize(&u.operand);
                let res = match u.op {
                    UnaryOperator::Minus => format!("tied_num(-tied_as_num({op_v}))"),
                    UnaryOperator::Bang => format!("tied_bool(!tied_as_bool({op_v}))"),
                };
                self.assign_target(&target, &res, ty);
            }
            Expr::Update(u) => {
                let delta = if u.op == UpdateOperator::PlusPlus {
                    "1.0"
                } else {
                    "-1.0"
                };
                match u.operand.as_ref() {
                    Expr::Identifier(id) => {
                        self.emit(&format!(
                            "{} = tied_num(tied_as_num({}) + {delta});",
                            id.name, id.name
                        ));
                    }
                    Expr::Field(f) => {
                        let obj = self.materialize(&f.object);
                        let fk = c_quote_string(&f.field);
                        self.emit(&format!(
                            "tied_obj_set({obj}, {fk}, tied_num(tied_as_num(tied_obj_get({obj}, {fk})) + {delta}));"
                        ));
                    }
                    Expr::Index(ix) => {
                        let arr = self.materialize(&ix.object);
                        let idx = self.materialize(&ix.index);
                        self.emit(&format!(
                            "tied_arr_set({arr}, tied_as_num({idx}), tied_num(tied_as_num(tied_arr_get({arr}, tied_as_num({idx}))) + {delta}));"
                        ));
                    }
                    _ => {}
                }
            }
            Expr::Binary(b) => {
                if b.op == BinaryOperator::And {
                    let l = self.materialize(&b.left);
                    let out = self.fresh();
                    self.emit(&format!("TiedVal {out} = tied_bool(false);"));
                    self.emit(&format!("if (tied_as_bool({l})) {{"));
                    self.indent_level += 1;
                    let r = self.materialize(&b.right);
                    self.emit(&format!("{out} = {r};"));
                    self.indent_level -= 1;
                    self.emit("}");
                    self.assign_target(&target, &out, ty);
                    return;
                }
                if b.op == BinaryOperator::Coalesce {
                    let left_ty = self.type_of(&b.left);
                    let l = self.materialize(&b.left);
                    let ok_tag = match &left_ty {
                        Type::Enum { name, type_args } if type_args.len() == 2 => format!("{name}.Ok"),
                        Type::Enum { name, .. } => format!("{name}.Some"),
                        _ => "Option.Some".to_string(),
                    };
                    let out = self.fresh();
                    self.emit(&format!("TiedVal {out} = tied_void();"));
                    self.emit(&format!(
                        "if ({l}.tag == TIED_ENUM && strcmp({l}.as.en->tag, {}) == 0) {{",
                        c_quote_string(&ok_tag)
                    ));
                    self.indent_level += 1;
                    self.emit(&format!("{out} = {l}.as.en->values[0];"));
                    self.indent_level -= 1;
                    self.emit("} else {");
                    self.indent_level += 1;
                    let r = self.materialize(&b.right);
                    self.emit(&format!("{out} = {r};"));
                    self.indent_level -= 1;
                    self.emit("}");
                    self.assign_target(&target, &out, ty);
                    return;
                }
                if b.op == BinaryOperator::Or {
                    let l = self.materialize(&b.left);
                    let out = self.fresh();
                    self.emit(&format!("TiedVal {out} = tied_bool(true);"));
                    self.emit(&format!("if (!tied_as_bool({l})) {{"));
                    self.indent_level += 1;
                    let r = self.materialize(&b.right);
                    self.emit(&format!("{out} = {r};"));
                    self.indent_level -= 1;
                    self.emit("}");
                    self.assign_target(&target, &out, ty);
                    return;
                }
                let l = self.materialize(&b.left);
                let r = self.materialize(&b.right);
                let lty = self.type_of(&b.left);
                if let Type::Int(kind) = ty {
                    let (min_v, max_v) = kind.bounds();
                    let kname = kind.name();
                    let res = self.fresh();
                    if matches!(b.op, BinaryOperator::Slash | BinaryOperator::Percent) {
                        self.emit(&format!(
                            "if (tied_as_num({r}) == 0.0) {{ tied_panic(tied_str(\"integer division by zero\")); }}"
                        ));
                        let calc = if b.op == BinaryOperator::Slash {
                            format!("trunc(tied_as_num({l}) / tied_as_num({r}))")
                        } else {
                            format!("fmod(tied_as_num({l}), tied_as_num({r}))")
                        };
                        self.emit(&format!("double {res}_n = {calc}; if ({res}_n == 0.0) {res}_n = 0.0;"));
                    } else {
                        let op_c = match b.op {
                            BinaryOperator::Plus => "+",
                            BinaryOperator::Minus => "-",
                            BinaryOperator::Star => "*",
                            _ => "+",
                        };
                        self.emit(&format!("double {res}_n = tied_as_num({l}) {op_c} tied_as_num({r});"));
                        self.emit(&format!(
                            "if ({res}_n < {min_v:.1} || {res}_n > {max_v:.1}) {{ tied_panic(tied_str(\"integer overflow for `{kname}`\")); }}"
                        ));
                    }
                    self.assign_target(&target, &format!("tied_num({res}_n)"), ty);
                    return;
                }
                let expr_c = match b.op {
                    BinaryOperator::Plus => {
                        if matches!(lty, Type::String) {
                            format!("tied_str_concat({l}, {r})")
                        } else {
                            format!("tied_num(tied_as_num({l}) + tied_as_num({r}))")
                        }
                    }
                    BinaryOperator::Minus => format!("tied_num(tied_as_num({l}) - tied_as_num({r}))"),
                    BinaryOperator::Star => format!("tied_num(tied_as_num({l}) * tied_as_num({r}))"),
                    BinaryOperator::Slash => format!("tied_num(tied_as_num({l}) / tied_as_num({r}))"),
                    BinaryOperator::Percent => format!("tied_num(fmod(tied_as_num({l}), tied_as_num({r})))"),
                    BinaryOperator::StrictEqual => format!("tied_bool(tied_eq({l}, {r}))"),
                    BinaryOperator::StrictNotEqual => format!("tied_bool(!tied_eq({l}, {r}))"),
                    BinaryOperator::Less => format!("tied_bool(tied_as_num({l}) < tied_as_num({r}))"),
                    BinaryOperator::LessEqual => format!("tied_bool(tied_as_num({l}) <= tied_as_num({r}))"),
                    BinaryOperator::Greater => format!("tied_bool(tied_as_num({l}) > tied_as_num({r}))"),
                    BinaryOperator::GreaterEqual => format!("tied_bool(tied_as_num({l}) >= tied_as_num({r}))"),
                    BinaryOperator::And | BinaryOperator::Or | BinaryOperator::Coalesce => unreachable!(),
                };
                self.assign_target(&target, &expr_c, ty);
            }
            Expr::Conditional(c) => {
                let cond = self.materialize(&c.condition);
                self.emit(&format!("if (tied_as_bool({cond})) {{"));
                self.indent_level += 1;
                let ct = self.type_of(&c.consequent);
                self.lower_expr(&c.consequent, target.clone(), &ct);
                self.indent_level -= 1;
                self.emit("} else {");
                self.indent_level += 1;
                let at = self.type_of(&c.alternate);
                self.lower_expr(&c.alternate, target, &at);
                self.indent_level -= 1;
                self.emit("}");
            }
            Expr::Assign(a) => self.lower_assign(a, target, ty),
            Expr::Call(c) => self.lower_call(c, target, ty),
            Expr::Field(f) => {
                if let Some(v) = self.variant_uses.get(&f.id).cloned() {
                    let tag = c_quote_string(&format!("{}.{}", v.enum_name, v.variant_name));
                    self.assign_target(&target, &format!("tied_enum_new({tag}, 0)"), ty);
                    return;
                }
                let obj = self.materialize(&f.object);
                let obj_ty = self.type_of(&f.object);
                if matches!(obj_ty, Type::Array(_)) && f.field == "length" {
                    self.assign_target(&target, &format!("tied_num((double)tied_arr_len({obj}))"), ty);
                } else {
                    self.assign_target(
                        &target,
                        &format!("tied_obj_get({obj}, {})", c_quote_string(&f.field)),
                        ty,
                    );
                }
            }
            Expr::Index(ix) => {
                let arr = self.materialize(&ix.object);
                let idx = self.materialize(&ix.index);
                self.assign_target(
                    &target,
                    &format!("tied_arr_get({arr}, tied_as_num({idx}))"),
                    ty,
                );
            }
            Expr::Match(m) => self.lower_match(m, target),
            Expr::Arrow(a) => self.lower_arrow(a, target),
        }
    }

    fn lower_assign(&mut self, a: &AssignExpr, target: Option<String>, ty: &Type) {
        if a.op == AssignOperator::Equal {
            match a.target.as_ref() {
                Expr::Identifier(id) => {
                    let rhs = self.materialize_value(&a.value);
                    self.emit(&format!("{} = {rhs};", id.name));
                    self.assign_target(&target, &rhs, ty);
                }
                Expr::Field(f) => {
                    let obj = self.materialize(&f.object);
                    let rhs = self.materialize_value(&a.value);
                    self.emit(&format!(
                        "tied_obj_set({obj}, {}, {rhs});",
                        c_quote_string(&f.field)
                    ));
                    self.assign_target(&target, &rhs, ty);
                }
                Expr::Index(ix) => {
                    let arr = self.materialize(&ix.object);
                    let idx = self.materialize(&ix.index);
                    let rhs = self.materialize_value(&a.value);
                    self.emit(&format!("tied_arr_set({arr}, tied_as_num({idx}), {rhs});"));
                    self.assign_target(&target, &rhs, ty);
                }
                _ => {
                    let rhs = self.materialize_value(&a.value);
                    self.assign_target(&target, &rhs, ty);
                }
            }
            return;
        }

        let apply_op = |old_expr: &str, rhs_expr: &str| -> String {
            match a.op {
                AssignOperator::PlusEqual => {
                    format!("tied_num(tied_as_num({old_expr}) + tied_as_num({rhs_expr}))")
                }
                AssignOperator::MinusEqual => {
                    format!("tied_num(tied_as_num({old_expr}) - tied_as_num({rhs_expr}))")
                }
                AssignOperator::StarEqual => {
                    format!("tied_num(tied_as_num({old_expr}) * tied_as_num({rhs_expr}))")
                }
                AssignOperator::SlashEqual => {
                    format!("tied_num(tied_as_num({old_expr}) / tied_as_num({rhs_expr}))")
                }
                AssignOperator::PercentEqual => {
                    format!("tied_num(fmod(tied_as_num({old_expr}), tied_as_num({rhs_expr})))")
                }
                AssignOperator::Equal => unreachable!(),
            }
        };
        let new_val = self.fresh();
        match a.target.as_ref() {
            Expr::Identifier(id) => {
                let old_val = self.fresh();
                self.emit(&format!("TiedVal {old_val} = {};", id.name));
                let rhs = self.materialize(&a.value);
                self.emit(&format!("TiedVal {new_val} = {};", apply_op(&old_val, &rhs)));
                self.emit(&format!("{} = {new_val};", id.name));
            }
            Expr::Field(f) => {
                let obj = self.materialize(&f.object);
                let fk = c_quote_string(&f.field);
                let old_val = self.fresh();
                self.emit(&format!("TiedVal {old_val} = tied_obj_get({obj}, {fk});"));
                let rhs = self.materialize(&a.value);
                self.emit(&format!("TiedVal {new_val} = {};", apply_op(&old_val, &rhs)));
                self.emit(&format!("tied_obj_set({obj}, {fk}, {new_val});"));
            }
            Expr::Index(ix) => {
                let arr = self.materialize(&ix.object);
                let idx = self.materialize(&ix.index);
                let old_val = self.fresh();
                self.emit(&format!(
                    "TiedVal {old_val} = tied_arr_get({arr}, tied_as_num({idx}));"
                ));
                let rhs = self.materialize(&a.value);
                self.emit(&format!("TiedVal {new_val} = {};", apply_op(&old_val, &rhs)));
                self.emit(&format!("tied_arr_set({arr}, tied_as_num({idx}), {new_val});"));
            }
            _ => {
                let _rhs = self.materialize(&a.value);
                self.emit(&format!("TiedVal {new_val} = tied_void();"));
            }
        }
        self.assign_target(&target, &new_val, ty);
    }

    fn lower_call(&mut self, expr: &CallExpr, target: Option<String>, ty: &Type) {
        if let Some(variant) = self.variant_uses.get(&expr.id).cloned() {
            let temps: Vec<String> = expr
                .args
                .iter()
                .map(|a| self.materialize_value(a))
                .collect();
            let out = self.fresh();
            let tag = c_quote_string(&format!("{}.{}", variant.enum_name, variant.variant_name));
            self.emit(&format!("TiedVal {out} = tied_enum_new({tag}, {});", temps.len()));
            for (i, t) in temps.iter().enumerate() {
                self.emit(&format!("tied_enum_init({out}, {i}, {t});"));
            }
            self.assign_target(&target, &out, ty);
            return;
        }

        if let Expr::Field(f) = expr.callee.as_ref() {
            if let Expr::Identifier(obj) = f.object.as_ref() {
                if obj.name == "console" && f.field == "log" {
                    let arg = self.materialize(&expr.args[0]);
                    self.emit(&format!("tied_log({arg});"));
                    return;
                }
            }
        }

        if let Expr::Identifier(id) = expr.callee.as_ref() {
            if matches!(id.name.as_str(), "i32" | "i64" | "u32" | "u64" | "f64") {
                let arg = self.materialize(&expr.args[0]);
                if id.name == "f64" {
                    self.assign_target(&target, &arg, ty);
                } else {
                    let kind = match id.name.as_str() {
                        "i32" => IntKind::I32,
                        "i64" => IntKind::I64,
                        "u32" => IntKind::U32,
                        _ => IntKind::U64,
                    };
                    let (min_v, max_v) = kind.bounds();
                    let kname = kind.name();
                    let res = self.fresh();
                    self.emit(&format!("double {res}_n = trunc(tied_as_num({arg})); if ({res}_n == 0.0) {res}_n = 0.0;"));
                    self.emit(&format!(
                        "if (!isfinite({res}_n) || {res}_n < {min_v:.1} || {res}_n > {max_v:.1}) {{ tied_panic(tied_str(\"integer conversion out of range for `{kname}`\")); }}"
                    ));
                    self.assign_target(&target, &format!("tied_num({res}_n)"), ty);
                }
                return;
            }
            if id.name == "panic" {
                let arg = self.materialize(&expr.args[0]);
                self.emit(&format!("tied_panic({arg});"));
                return;
            }
            if id.name == "has" {
                if let Some(Expr::Field(field)) = expr.args.first() {
                    let obj = self.materialize(&field.object);
                    self.assign_target(
                        &target,
                        &format!("tied_bool(tied_obj_has({obj}, {}))", c_quote_string(&field.field)),
                        ty,
                    );
                }
                return;
            }
            if id.name == "__tiedArgs" {
                self.assign_target(&target, "tied_args()", ty);
                return;
            }
            if id.name == "__tiedReadFile" {
                let path = self.materialize(&expr.args[0]);
                let ok_fn = self.materialize(&expr.args[1]);
                let err_fn = self.materialize(&expr.args[2]);
                let out = self.fresh();
                self.emit(&format!(
                    "TiedVal {out} = tied_read_file({path}, {ok_fn}, {err_fn});"
                ));
                self.assign_target(&target, &out, ty);
                return;
            }
            if id.name == "__tiedWriteFile" {
                let path = self.materialize(&expr.args[0]);
                let content = self.materialize(&expr.args[1]);
                let ok_fn = self.materialize(&expr.args[2]);
                let err_fn = self.materialize(&expr.args[3]);
                let out = self.fresh();
                self.emit(&format!(
                    "TiedVal {out} = tied_write_file({path}, {content}, {ok_fn}, {err_fn});"
                ));
                self.assign_target(&target, &out, ty);
                return;
            }
            if id.name == "__tiedFileExists" {
                let path = self.materialize(&expr.args[0]);
                self.assign_target(&target, &format!("tied_file_exists({path})"), ty);
                return;
            }
            if id.name == "__tiedGetEnv" {
                let name = self.materialize(&expr.args[0]);
                let some_fn = self.materialize(&expr.args[1]);
                let none_fn = self.materialize(&expr.args[2]);
                let out = self.fresh();
                self.emit(&format!(
                    "TiedVal {out} = tied_get_env({name}, {some_fn}, {none_fn});"
                ));
                self.assign_target(&target, &out, ty);
                return;
            }
            if id.name == "__tiedSleepMs" {
                let ms = self.materialize(&expr.args[0]);
                self.assign_target(&target, &format!("tied_sleep_ms({ms})"), ty);
                return;
            }
            if id.name == "__tiedStrTrim" {
                let s = self.materialize(&expr.args[0]);
                self.assign_target(&target, &format!("tied_str_trim({s})"), ty);
                return;
            }
            if id.name == "__tiedStrStartsWith" {
                let s = self.materialize(&expr.args[0]);
                let p = self.materialize(&expr.args[1]);
                self.assign_target(&target, &format!("tied_str_starts_with({s}, {p})"), ty);
                return;
            }
            if id.name == "__tiedStrEndsWith" {
                let s = self.materialize(&expr.args[0]);
                let p = self.materialize(&expr.args[1]);
                self.assign_target(&target, &format!("tied_str_ends_with({s}, {p})"), ty);
                return;
            }
            if id.name == "__tiedStrToUpper" {
                let s = self.materialize(&expr.args[0]);
                self.assign_target(&target, &format!("tied_str_to_upper({s})"), ty);
                return;
            }
            if id.name == "__tiedStrToLower" {
                let s = self.materialize(&expr.args[0]);
                self.assign_target(&target, &format!("tied_str_to_lower({s})"), ty);
                return;
            }
            if id.name == "__tiedStrLen" {
                let s = self.materialize(&expr.args[0]);
                self.assign_target(&target, &format!("tied_str_len({s})"), ty);
                return;
            }
            if id.name == "__tiedStrSplit" {
                let s = self.materialize(&expr.args[0]);
                let sep = self.materialize(&expr.args[1]);
                self.assign_target(&target, &format!("tied_str_split({s}, {sep})"), ty);
                return;
            }
            if id.name == "__tiedStrIndexOf" {
                let s = self.materialize(&expr.args[0]);
                let needle = self.materialize(&expr.args[1]);
                self.assign_target(&target, &format!("tied_str_index_of({s}, {needle})"), ty);
                return;
            }
            if id.name == "__tiedStrReplace" {
                let s = self.materialize(&expr.args[0]);
                let target_s = self.materialize(&expr.args[1]);
                let repl = self.materialize(&expr.args[2]);
                self.assign_target(&target, &format!("tied_str_replace({s}, {target_s}, {repl})"), ty);
                return;
            }
            if id.name == "__tiedStrSlice" {
                let s = self.materialize(&expr.args[0]);
                let st = self.materialize(&expr.args[1]);
                let en = self.materialize(&expr.args[2]);
                self.assign_target(&target, &format!("tied_str_slice({s}, {st}, {en})"), ty);
                return;
            }
            if id.name == "__tiedJsonQuoteStr" {
                let s = self.materialize(&expr.args[0]);
                self.assign_target(&target, &format!("tied_json_quote_str({s})"), ty);
                return;
            }
            if id.name == "__tiedJsonParseNum" {
                let s = self.materialize(&expr.args[0]);
                let ok_fn = self.materialize(&expr.args[1]);
                let err_fn = self.materialize(&expr.args[2]);
                let out = self.fresh();
                self.emit(&format!(
                    "TiedVal {out} = tied_json_parse_num({s}, {ok_fn}, {err_fn});"
                ));
                self.assign_target(&target, &out, ty);
                return;
            }
            if id.name == "__tiedArrAppend" {
                let a = self.materialize(&expr.args[0]);
                let item = self.materialize_value(&expr.args[1]);
                self.assign_target(&target, &format!("tied_arr_append({a}, {item})"), ty);
                return;
            }
            if id.name == "__tiedArrSlice" {
                let a = self.materialize(&expr.args[0]);
                let s = self.materialize(&expr.args[1]);
                let e = self.materialize(&expr.args[2]);
                self.assign_target(&target, &format!("tied_arr_slice({a}, {s}, {e})"), ty);
                return;
            }
            if id.name == "__tiedArrMap" {
                let a = self.materialize(&expr.args[0]);
                let f = self.materialize(&expr.args[1]);
                self.assign_target(&target, &format!("tied_arr_map({a}, {f})"), ty);
                return;
            }
            if id.name == "__tiedArrFilter" {
                let a = self.materialize(&expr.args[0]);
                let pred = self.materialize(&expr.args[1]);
                self.assign_target(&target, &format!("tied_arr_filter({a}, {pred})"), ty);
                return;
            }
            if id.name == "__tiedRemoveFile" {
                let path = self.materialize(&expr.args[0]);
                let ok_fn = self.materialize(&expr.args[1]);
                let err_fn = self.materialize(&expr.args[2]);
                let out = self.fresh();
                self.emit(&format!(
                    "TiedVal {out} = tied_remove_file({path}, {ok_fn}, {err_fn});"
                ));
                self.assign_target(&target, &out, ty);
                return;
            }
            if id.name == "__tiedPromiseAll" {
                let tasks = self.materialize(&expr.args[0]);
                self.assign_target(&target, &format!("tied_promise_all({tasks})"), ty);
                return;
            }
            if id.name == "__tiedPromiseRace" {
                let tasks = self.materialize(&expr.args[0]);
                self.assign_target(&target, &format!("tied_promise_race({tasks})"), ty);
                return;
            }
        }

        let direct_fn = match expr.callee.as_ref() {
            Expr::Identifier(id)
                if self.top_functions.contains(&id.name)
                    && !self.local_bindings.contains(&id.name) =>
            {
                Some(id.name.clone())
            }
            _ => None,
        };
        let indirect_callee = if direct_fn.is_none() {
            Some(self.materialize(&expr.callee))
        } else {
            None
        };

        let arg_temps: Vec<String> = expr
            .args
            .iter()
            .map(|a| self.materialize_value(a))
            .collect();
        let argv_name = self.fresh();
        if arg_temps.is_empty() {
            self.emit(&format!("TiedVal* {argv_name} = NULL;"));
        } else {
            self.emit(&format!(
                "TiedVal {argv_name}[] = {{ {} }};",
                arg_temps.join(", ")
            ));
        }

        let res_name = self.fresh();
        if let Some(fn_name) = direct_fn {
            self.emit(&format!(
                "TiedVal {res_name} = __fn_{}(NULL, {}, {argv_name});",
                fn_name,
                arg_temps.len()
            ));
            self.assign_target(&target, &res_name, ty);
            return;
        }

        let callee_val = indirect_callee.unwrap();
        self.emit(&format!(
            "TiedVal {res_name} = tied_call({callee_val}, {}, {argv_name});",
            arg_temps.len()
        ));
        self.assign_target(&target, &res_name, ty);
    }

    fn collect_free_vars_block(block: &Block, bound: &mut HashSet<String>, out: &mut Vec<String>) {
        let mut inner = bound.clone();
        for stmt in &block.statements {
            Self::collect_free_vars_stmt(stmt, &mut inner, out);
        }
    }

    fn collect_binding_names(pat: &BindingPattern, bound: &mut HashSet<String>) {
        match pat {
            BindingPattern::Identifier(id) => {
                bound.insert(id.name.clone());
            }
            BindingPattern::Object(obj) => {
                for f in &obj.fields {
                    Self::collect_binding_names(&f.pattern, bound);
                }
            }
            BindingPattern::Array(arr) => {
                for e in &arr.elements {
                    Self::collect_binding_names(e, bound);
                }
            }
        }
    }

    fn collect_pattern_names(pat: &Pattern, bound: &mut HashSet<String>) {
        match pat {
            Pattern::Binding(b) => {
                bound.insert(b.name.clone());
            }
            Pattern::Object(obj) => {
                for f in &obj.fields {
                    Self::collect_pattern_names(&f.pattern, bound);
                }
            }
            Pattern::Array(arr) => {
                for e in &arr.elements {
                    Self::collect_pattern_names(e, bound);
                }
            }
            Pattern::Variant(v) => {
                if let Some(ps) = &v.patterns {
                    for p in ps {
                        Self::collect_pattern_names(p, bound);
                    }
                } else {
                    for b in &v.bindings {
                        if b.name != "_" {
                            bound.insert(b.name.clone());
                        }
                    }
                }
            }
            _ => {}
        }
    }

    fn collect_free_vars_stmt(stmt: &Stmt, bound: &mut HashSet<String>, out: &mut Vec<String>) {
        match stmt {
            Stmt::Var(v) => {
                Self::collect_free_vars_expr(&v.init, bound, out);
                if let Some(pat) = &v.pattern {
                    Self::collect_binding_names(pat, bound);
                } else {
                    bound.insert(v.name.clone());
                }
            }
            Stmt::Return(r) => {
                if let Some(v) = &r.value {
                    Self::collect_free_vars_expr(v, bound, out);
                }
            }
            Stmt::If(i) => {
                Self::collect_free_vars_expr(&i.condition, bound, out);
                Self::collect_free_vars_block(&i.then_branch, bound, out);
                if let Some(eb) = &i.else_branch {
                    match eb.as_ref() {
                        ElseBranch::Block(b) => Self::collect_free_vars_block(b, bound, out),
                        ElseBranch::If(sub) => {
                            let s = Stmt::If(sub.clone());
                            Self::collect_free_vars_stmt(&s, bound, out);
                        }
                    }
                }
            }
            Stmt::While(w) => {
                Self::collect_free_vars_expr(&w.condition, bound, out);
                Self::collect_free_vars_block(&w.body, bound, out);
            }
            Stmt::For(f) => {
                let mut inner = bound.clone();
                if let Some(init) = &f.init {
                    match init.as_ref() {
                        ForInit::Var(v) => {
                            Self::collect_free_vars_stmt(&Stmt::Var(v.clone()), &mut inner, out)
                        }
                        ForInit::Expr(e) => Self::collect_free_vars_expr(e, &mut inner, out),
                    }
                }
                if let Some(c) = &f.condition {
                    Self::collect_free_vars_expr(c, &mut inner, out);
                }
                if let Some(u) = &f.update {
                    Self::collect_free_vars_expr(u, &mut inner, out);
                }
                Self::collect_free_vars_block(&f.body, &mut inner, out);
            }
            Stmt::ForOf(f) => {
                Self::collect_free_vars_expr(&f.iterable, bound, out);
                let mut inner = bound.clone();
                if let Some(pat) = &f.pattern {
                    Self::collect_binding_names(pat, &mut inner);
                } else {
                    inner.insert(f.name.clone());
                }
                Self::collect_free_vars_block(&f.body, &mut inner, out);
            }
            Stmt::Block(b) => Self::collect_free_vars_block(&b.block, bound, out),
            Stmt::Expr(e) => Self::collect_free_vars_expr(&e.expr, bound, out),
            Stmt::Defer(d) => Self::collect_free_vars_block(&d.body, bound, out),
            Stmt::Break(_) | Stmt::Continue(_) => {}
        }
    }

    fn collect_free_vars_expr(expr: &Expr, bound: &HashSet<String>, out: &mut Vec<String>) {
        match expr {
            Expr::Identifier(id) => {
                if !bound.contains(&id.name) && !out.contains(&id.name) {
                    out.push(id.name.clone());
                }
            }
            Expr::Array(a) => {
                for e in &a.elements {
                    Self::collect_free_vars_expr(e, bound, out);
                }
            }
            Expr::Object(o) => {
                for f in &o.fields {
                    Self::collect_free_vars_expr(&f.value, bound, out);
                }
            }
            Expr::Template(t) => {
                for e in &t.expressions {
                    Self::collect_free_vars_expr(e, bound, out);
                }
            }
            Expr::Await(a) => Self::collect_free_vars_expr(&a.expr, bound, out),
            Expr::Try(t) => Self::collect_free_vars_expr(&t.expr, bound, out),
            Expr::Move(m) => Self::collect_free_vars_expr(&m.expr, bound, out),
            Expr::Unary(u) => Self::collect_free_vars_expr(&u.operand, bound, out),
            Expr::Update(u) => Self::collect_free_vars_expr(&u.operand, bound, out),
            Expr::Binary(b) => {
                Self::collect_free_vars_expr(&b.left, bound, out);
                Self::collect_free_vars_expr(&b.right, bound, out);
            }
            Expr::Conditional(c) => {
                Self::collect_free_vars_expr(&c.condition, bound, out);
                Self::collect_free_vars_expr(&c.consequent, bound, out);
                Self::collect_free_vars_expr(&c.alternate, bound, out);
            }
            Expr::Assign(a) => {
                Self::collect_free_vars_expr(&a.target, bound, out);
                Self::collect_free_vars_expr(&a.value, bound, out);
            }
            Expr::Call(c) => {
                Self::collect_free_vars_expr(&c.callee, bound, out);
                for a in &c.args {
                    Self::collect_free_vars_expr(a, bound, out);
                }
            }
            Expr::Field(f) => Self::collect_free_vars_expr(&f.object, bound, out),
            Expr::Index(i) => {
                Self::collect_free_vars_expr(&i.object, bound, out);
                Self::collect_free_vars_expr(&i.index, bound, out);
            }
            Expr::Match(m) => {
                Self::collect_free_vars_expr(&m.scrutinee, bound, out);
                for arm in &m.arms {
                    let mut inner = bound.clone();
                    Self::collect_pattern_names(&arm.pattern, &mut inner);
                    if let Some(g) = &arm.guard {
                        Self::collect_free_vars_expr(g, &inner, out);
                    }
                    Self::collect_free_vars_expr(&arm.body, &inner, out);
                }
            }
            Expr::Arrow(a) => {
                let mut inner = bound.clone();
                for p in &a.params {
                    if let Some(pat) = &p.pattern {
                        Self::collect_binding_names(pat, &mut inner);
                    } else {
                        inner.insert(p.name.clone());
                    }
                }
                Self::collect_free_vars_block(&a.body, &mut inner, out);
            }
            Expr::Number(_) | Expr::String(_) | Expr::Boolean(_) => {}
        }
    }

    fn lower_arrow(&mut self, expr: &ArrowExpr, target: Option<String>) {
        let Some(target) = target else {
            return;
        };
        let fn_id = self.arrow_counter;
        self.arrow_counter += 1;
        let fn_name = format!("__tied_arrow_{fn_id}");

        let mut bound = self.top_functions.clone();
        bound.insert("console".to_string());
        bound.insert("panic".to_string());
        bound.insert("has".to_string());
        for k in ["i32", "i64", "u32", "u64", "f64"] { bound.insert(k.to_string()); }
        bound.insert("__tiedArgs".to_string());
        bound.insert("__tiedReadFile".to_string());
        bound.insert("__tiedWriteFile".to_string());
        bound.insert("__tiedFileExists".to_string());
        bound.insert("__tiedGetEnv".to_string());
        for name in [
            "__tiedSleepMs",
            "__tiedStrTrim",
            "__tiedStrStartsWith",
            "__tiedStrEndsWith",
            "__tiedStrToUpper",
            "__tiedStrToLower",
            "__tiedStrLen",
            "__tiedStrSplit",
            "__tiedStrIndexOf",
            "__tiedStrReplace",
            "__tiedStrSlice",
            "__tiedJsonQuoteStr",
            "__tiedJsonParseNum",
            "__tiedArrAppend",
            "__tiedArrSlice",
            "__tiedArrMap",
            "__tiedArrFilter",
            "__tiedRemoveFile",
            "__tiedPromiseAll",
            "__tiedPromiseRace",
        ] {
            bound.insert(name.to_string());
        }
        for p in &expr.params {
            if let Some(pat) = &p.pattern {
                Self::collect_binding_names(pat, &mut bound);
            } else {
                bound.insert(p.name.clone());
            }
        }
        let mut free_vars = Vec::new();
        Self::collect_free_vars_block(&expr.body, &mut bound, &mut free_vars);

        let saved_lines = std::mem::take(&mut self.lines);
        let saved_indent = self.indent_level;
        let saved_loops = std::mem::take(&mut self.loop_stack);
        let saved_async = self.current_fn_async;
        self.current_fn_async = false;

        self.indent_level = 0;
        self.emit(&format!(
            "static TiedVal {fn_name}(TiedVal* __tied_fn_env, int __tied_fn_argc, TiedVal* __tied_fn_argv) {{"
        ));
        self.indent_level += 1;
        self.emit("(void)__tied_fn_env; (void)__tied_fn_argc; (void)__tied_fn_argv;");
        for (i, fv) in free_vars.iter().enumerate() {
            self.emit(&format!("TiedVal {fv} = __tied_fn_env[{i}];"));
        }
        for (i, param) in expr.params.iter().enumerate() {
            if let Some(pattern) = &param.pattern {
                self.emit_binding_pattern(pattern, &format!("__tied_fn_argv[{i}]"), None);
            } else {
                self.emit(&format!("TiedVal {} = __tied_fn_argv[{i}];", param.name));
            }
        }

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
        self.emit("return tied_void();");
        self.indent_level -= 1;
        self.emit("}");
        self.hoisted_fns.push(self.lines.join("\n"));

        self.lines = saved_lines;
        self.indent_level = saved_indent;
        self.loop_stack = saved_loops;
        self.current_fn_async = saved_async;

        if free_vars.is_empty() {
            self.emit(&format!("{target} = tied_fn({fn_name}, NULL, 0);"));
        } else {
            let env_arr = self.fresh();
            self.emit(&format!(
                "TiedVal {env_arr}[] = {{ {} }};",
                free_vars.join(", ")
            ));
            self.emit(&format!(
                "{target} = tied_fn({fn_name}, {env_arr}, {});",
                free_vars.len()
            ));
        }
    }

    fn collect_c_pattern_match(
        pattern: &Pattern,
        val_c: &str,
        conds: &mut Vec<String>,
        bindings: &mut Vec<(String, String)>,
    ) {
        match pattern {
            Pattern::Wildcard(_) => {}
            Pattern::Binding(b) => {
                bindings.push((b.name.clone(), val_c.to_string()));
            }
            Pattern::Boolean(b) => {
                conds.push(format!(
                    "tied_eq({val_c}, tied_bool({}))",
                    if b.value { "true" } else { "false" }
                ));
            }
            Pattern::Number(n) => {
                conds.push(format!(
                    "tied_eq({val_c}, tied_num({}))",
                    c_number_string(n.value)
                ));
            }
            Pattern::String(s) => {
                conds.push(format!(
                    "tied_eq({val_c}, tied_str({}))",
                    c_quote_string(&s.value)
                ));
            }
            Pattern::Object(obj) => {
                conds.push(format!("({val_c}.tag == TIED_OBJ)"));
                for f in &obj.fields {
                    let fq = c_quote_string(&f.name);
                    conds.push(format!("tied_obj_has({val_c}, {fq})"));
                    let sub_c = format!("tied_obj_get({val_c}, {fq})");
                    Self::collect_c_pattern_match(&f.pattern, &sub_c, conds, bindings);
                }
            }
            Pattern::Array(arr) => {
                conds.push(format!(
                    "({val_c}.tag == TIED_ARR && tied_arr_len({val_c}) == {})",
                    arr.elements.len()
                ));
                for (i, el) in arr.elements.iter().enumerate() {
                    let sub_c = format!("tied_arr_get({val_c}, {i}.0)");
                    Self::collect_c_pattern_match(el, &sub_c, conds, bindings);
                }
            }
            Pattern::Variant(vp) => {
                let tag = c_quote_string(&format!("{}.{}", vp.enum_name, vp.variant_name));
                conds.push(format!("tied_enum_is({val_c}, {tag})"));
                if let Some(patterns) = &vp.patterns {
                    for (i, pat) in patterns.iter().enumerate() {
                        let sub_c = format!("tied_enum_get({val_c}, {i})");
                        Self::collect_c_pattern_match(pat, &sub_c, conds, bindings);
                    }
                } else {
                    for (i, b) in vp.bindings.iter().enumerate() {
                        if b.name != "_" {
                            bindings.push((b.name.clone(), format!("tied_enum_get({val_c}, {i})")));
                        }
                    }
                }
            }
        }
    }

    fn lower_match(&mut self, expr: &MatchExpr, target: Option<String>) {
        let scrutinee = self.materialize(&expr.scrutinee);
        let done = self.fresh();
        self.emit(&format!("bool {done} = false;"));

        for arm in &expr.arms {
            let mut conds = Vec::new();
            let mut bindings = Vec::new();
            Self::collect_c_pattern_match(&arm.pattern, &scrutinee, &mut conds, &mut bindings);
            let cond_c = if conds.is_empty() {
                "true".to_string()
            } else {
                conds.join(" && ")
            };
            self.emit(&format!("if (!{done} && ({cond_c})) {{"));
            self.indent_level += 1;
            for (name, val_c) in &bindings {
                self.emit(&format!("TiedVal {name} = {val_c};"));
            }
            if let Some(guard) = &arm.guard {
                let g = self.materialize(guard);
                self.emit(&format!("if (tied_as_bool({g})) {{"));
                self.indent_level += 1;
                self.emit(&format!("{done} = true;"));
                let arm_ty = self.type_of(&arm.body);
                self.lower_expr(&arm.body, target.clone(), &arm_ty);
                self.indent_level -= 1;
                self.emit("}");
            } else {
                self.emit(&format!("{done} = true;"));
                let arm_ty = self.type_of(&arm.body);
                self.lower_expr(&arm.body, target.clone(), &arm_ty);
            }
            self.indent_level -= 1;
            self.emit("}");
        }

        self.emit(&format!(
            "if (!{done}) {{ tied_panic(tied_str(\"TiedScript: unreachable match arm\")); }}"
        ));
    }
}

pub fn generate_c(
    program: &Program,
    types: &HashMap<usize, Type>,
    variant_uses: &HashMap<usize, VariantUse>,
) -> String {
    CCodeGenerator::new(program, types, variant_uses).generate(program)
}

const C_RUNTIME_HEADER: &str = r#"#ifndef _WIN32
#define _POSIX_C_SOURCE 200809L
#endif
#include <ctype.h>
#include <errno.h>
#include <math.h>
#include <stdbool.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#ifdef _WIN32
#include <fcntl.h>
#include <io.h>
#include <windows.h>
#else
#include <time.h>
#endif

static int __tied_argc = 0;
static char** __tied_argv = NULL;

typedef enum {
  TIED_VOID = 0,
  TIED_NUM,
  TIED_BOOL,
  TIED_STR,
  TIED_ARR,
  TIED_OBJ,
  TIED_ENUM,
  TIED_FN,
  TIED_PROMISE
} TiedTag;

typedef struct TiedVal TiedVal;
typedef struct TiedArr TiedArr;
typedef struct TiedObj TiedObj;
typedef struct TiedEnum TiedEnum;
typedef struct TiedFn TiedFn;
typedef struct TiedPromise TiedPromise;

typedef TiedVal (*TiedFnPtr)(TiedVal* env, int argc, TiedVal* argv);

struct TiedFn {
  TiedFnPtr fn;
  TiedVal* env;
  int env_len;
};

struct TiedVal {
  TiedTag tag;
  union {
    double num;
    bool b;
    const char* str;
    TiedArr* arr;
    TiedObj* obj;
    TiedEnum* en;
    TiedFn fn;
    TiedPromise* promise;
  } as;
};

struct TiedPromise {
  TiedVal value;
};

struct TiedArr {
  int len;
  TiedVal* items;
};

typedef struct {
  const char* key;
  TiedVal val;
} TiedField;

struct TiedObj {
  int len;
  int cap;
  TiedField* fields;
};

struct TiedEnum {
  const char* tag;
  int len;
  TiedVal* values;
};

typedef struct TiedArenaChunk {
  struct TiedArenaChunk* next;
  size_t used;
  size_t cap;
  unsigned char data[];
} TiedArenaChunk;

static TiedArenaChunk* __tied_arena = NULL;

static void* tied_alloc(size_t size) {
  size_t aligned = (size + 7u) & ~7u;
  if (aligned == 0) aligned = 8u;
  if (!__tied_arena || __tied_arena->used + aligned > __tied_arena->cap) {
    size_t chunk_cap = aligned > 65536u ? aligned : 65536u;
    TiedArenaChunk* chunk = (TiedArenaChunk*)malloc(sizeof(TiedArenaChunk) + chunk_cap);
    if (!chunk) {
      fprintf(stderr, "Out of memory\n");
      exit(1);
    }
    chunk->next = __tied_arena;
    chunk->used = 0;
    chunk->cap = chunk_cap;
    __tied_arena = chunk;
  }
  void* ptr = __tied_arena->data + __tied_arena->used;
  __tied_arena->used += aligned;
  return ptr;
}

typedef struct TiedArenaMark {
  TiedArenaChunk* chunk;
  size_t used;
} TiedArenaMark;

static TiedArenaMark tied_arena_mark(void) {
  TiedArenaMark m;
  m.chunk = __tied_arena;
  m.used = __tied_arena ? __tied_arena->used : 0;
  return m;
}

static void tied_arena_release(TiedArenaMark m) {
  while (__tied_arena && __tied_arena != m.chunk) {
    TiedArenaChunk* next = __tied_arena->next;
    free(__tied_arena);
    __tied_arena = next;
  }
  if (__tied_arena && __tied_arena == m.chunk) {
    __tied_arena->used = m.used;
  }
}

static void tied_arena_free(void) {
  TiedArenaChunk* cur = __tied_arena;
  while (cur) {
    TiedArenaChunk* next = cur->next;
    free(cur);
    cur = next;
  }
  __tied_arena = NULL;
}

static TiedVal tied_void(void) {
  TiedVal v; v.tag = TIED_VOID; v.as.num = 0.0; return v;
}
static TiedVal tied_num(double n) {
  TiedVal v; v.tag = TIED_NUM; v.as.num = n; return v;
}
static TiedVal tied_bool(bool b) {
  TiedVal v; v.tag = TIED_BOOL; v.as.b = b; return v;
}
static TiedVal tied_str(const char* s) {
  TiedVal v; v.tag = TIED_STR; v.as.str = s ? s : ""; return v;
}
static TiedVal tied_fn(TiedFnPtr fn, TiedVal* env, int env_len) {
  TiedVal v;
  v.tag = TIED_FN;
  v.as.fn.fn = fn;
  v.as.fn.env_len = env_len;
  if (env_len > 0 && env != NULL) {
    v.as.fn.env = (TiedVal*)tied_alloc(sizeof(TiedVal) * (size_t)env_len);
    memcpy(v.as.fn.env, env, sizeof(TiedVal) * (size_t)env_len);
  } else {
    v.as.fn.env = NULL;
  }
  return v;
}

static double tied_as_num(TiedVal v) { return v.as.num; }
static bool tied_as_bool(TiedVal v) { return v.as.b; }

static void tied_panic(TiedVal msg) {
  fprintf(stderr, "Error: %s\n", msg.tag == TIED_STR ? msg.as.str : "panic");
  tied_arena_free();
  exit(1);
}

static TiedVal tied_clone(TiedVal v) {
  if (v.tag == TIED_ARR) {
    TiedArr* src = v.as.arr;
    TiedArr* dst = (TiedArr*)tied_alloc(sizeof(TiedArr));
    dst->len = src->len;
    dst->items = src->len > 0 ? (TiedVal*)tied_alloc(sizeof(TiedVal) * (size_t)src->len) : NULL;
    for (int i = 0; i < src->len; i++) dst->items[i] = tied_clone(src->items[i]);
    TiedVal out; out.tag = TIED_ARR; out.as.arr = dst; return out;
  }
  if (v.tag == TIED_OBJ) {
    TiedObj* src = v.as.obj;
    TiedObj* dst = (TiedObj*)tied_alloc(sizeof(TiedObj));
    dst->len = src->len;
    dst->cap = src->len > 0 ? src->len : 4;
    dst->fields = (TiedField*)tied_alloc(sizeof(TiedField) * (size_t)dst->cap);
    for (int i = 0; i < src->len; i++) {
      dst->fields[i].key = src->fields[i].key;
      dst->fields[i].val = tied_clone(src->fields[i].val);
    }
    TiedVal out; out.tag = TIED_OBJ; out.as.obj = dst; return out;
  }
  return v;
}

static TiedVal tied_arr_new(int len) {
  TiedArr* a = (TiedArr*)tied_alloc(sizeof(TiedArr));
  a->len = len;
  a->items = len > 0 ? (TiedVal*)tied_alloc(sizeof(TiedVal) * (size_t)len) : NULL;
  TiedVal v; v.tag = TIED_ARR; v.as.arr = a; return v;
}
static void tied_arr_init(TiedVal arr, int idx, TiedVal val) {
  arr.as.arr->items[idx] = val;
}
static int tied_arr_len(TiedVal arr) {
  return arr.as.arr->len;
}
static TiedVal tied_arr_get(TiedVal arr, double index) {
  int i = (int)index;
  if (floor(index) != index || i < 0 || i >= arr.as.arr->len) {
    fprintf(stderr, "RangeError: TiedScript index out of bounds: %g (length %d)\n", index, arr.as.arr->len);
    tied_arena_free();
    exit(1);
  }
  return arr.as.arr->items[i];
}
static void tied_arr_set(TiedVal arr, double index, TiedVal val) {
  int i = (int)index;
  if (floor(index) != index || i < 0 || i >= arr.as.arr->len) {
    fprintf(stderr, "RangeError: TiedScript index out of bounds: %g (length %d)\n", index, arr.as.arr->len);
    tied_arena_free();
    exit(1);
  }
  arr.as.arr->items[i] = val;
}

static TiedVal tied_obj_new(int cap) {
  TiedObj* o = (TiedObj*)tied_alloc(sizeof(TiedObj));
  o->len = 0;
  o->cap = cap > 0 ? cap : 4;
  o->fields = (TiedField*)tied_alloc(sizeof(TiedField) * (size_t)o->cap);
  TiedVal v; v.tag = TIED_OBJ; v.as.obj = o; return v;
}
static void tied_obj_init(TiedVal obj, const char* key, TiedVal val) {
  TiedObj* o = obj.as.obj;
  o->fields[o->len].key = key;
  o->fields[o->len].val = val;
  o->len++;
}
static bool tied_obj_has(TiedVal obj, const char* key) {
  TiedObj* o = obj.as.obj;
  for (int i = 0; i < o->len; i++) {
    if (strcmp(o->fields[i].key, key) == 0) return true;
  }
  return false;
}
static TiedVal tied_obj_get(TiedVal obj, const char* key) {
  TiedObj* o = obj.as.obj;
  for (int i = 0; i < o->len; i++) {
    if (strcmp(o->fields[i].key, key) == 0) return o->fields[i].val;
  }
  fprintf(stderr, "Error: missing field %s\n", key);
  tied_arena_free();
  exit(1);
}
static void tied_obj_set(TiedVal obj, const char* key, TiedVal val) {
  TiedObj* o = obj.as.obj;
  for (int i = 0; i < o->len; i++) {
    if (strcmp(o->fields[i].key, key) == 0) { o->fields[i].val = val; return; }
  }
  if (o->len == o->cap) {
    int new_cap = o->cap * 2;
    TiedField* nf = (TiedField*)tied_alloc(sizeof(TiedField) * (size_t)new_cap);
    memcpy(nf, o->fields, sizeof(TiedField) * (size_t)o->len);
    o->fields = nf;
    o->cap = new_cap;
  }
  o->fields[o->len].key = key;
  o->fields[o->len].val = val;
  o->len++;
}

static TiedVal tied_enum_new(const char* tag, int len) {
  TiedEnum* e = (TiedEnum*)tied_alloc(sizeof(TiedEnum));
  e->tag = tag;
  e->len = len;
  e->values = len > 0 ? (TiedVal*)tied_alloc(sizeof(TiedVal) * (size_t)len) : NULL;
  TiedVal v; v.tag = TIED_ENUM; v.as.en = e; return v;
}
static void tied_enum_init(TiedVal en, int idx, TiedVal val) {
  en.as.en->values[idx] = val;
}
static bool tied_enum_is(TiedVal en, const char* tag) {
  return en.tag == TIED_ENUM && strcmp(en.as.en->tag, tag) == 0;
}
static TiedVal tied_enum_get(TiedVal en, int idx) {
  return en.as.en->values[idx];
}

static TiedVal tied_call(TiedVal fn_val, int argc, TiedVal* argv) {
  return fn_val.as.fn.fn(fn_val.as.fn.env, argc, argv);
}

static const char* tied_format_num(double n, char* buf, size_t cap, bool preserve_neg_zero) {
  if (isnan(n)) return "NaN";
  if (isinf(n)) return n > 0 ? "Infinity" : "-Infinity";
  if (n == 0.0) return (preserve_neg_zero && signbit(n)) ? "-0" : "0";
  snprintf(buf, cap, "%.15g", n);
  return buf;
}

static TiedVal tied_to_str(TiedVal v) {
  if (v.tag == TIED_STR) return v;
  if (v.tag == TIED_BOOL) return tied_str(v.as.b ? "true" : "false");
  if (v.tag == TIED_NUM) {
    char* buf = (char*)tied_alloc(64);
    return tied_str(tied_format_num(v.as.num, buf, 64, false));
  }
  return tied_str("");
}
static TiedVal tied_str_concat(TiedVal a, TiedVal b) {
  const char* sa = a.as.str;
  const char* sb = b.as.str;
  size_t la = strlen(sa), lb = strlen(sb);
  char* buf = (char*)tied_alloc(la + lb + 1);
  memcpy(buf, sa, la);
  memcpy(buf + la, sb, lb);
  buf[la + lb] = '\0';
  return tied_str(buf);
}

static bool tied_eq(TiedVal a, TiedVal b) {
  if (a.tag != b.tag) return false;
  switch (a.tag) {
    case TIED_NUM: return a.as.num == b.as.num;
    case TIED_BOOL: return a.as.b == b.as.b;
    case TIED_STR: return strcmp(a.as.str, b.as.str) == 0;
    case TIED_VOID: return true;
    default: return false;
  }
}

static void tied_log(TiedVal v) {
  char buf[64];
  switch (v.tag) {
    case TIED_NUM: printf("%s\n", tied_format_num(v.as.num, buf, sizeof(buf), true)); break;
    case TIED_BOOL: printf("%s\n", v.as.b ? "true" : "false"); break;
    case TIED_STR: printf("%s\n", v.as.str); break;
    default: printf("[value]\n"); break;
  }
}

static TiedVal tied_args(void) {
  int n = __tied_argc > 1 ? __tied_argc - 1 : 0;
  TiedVal arr = tied_arr_new(n);
  for (int i = 0; i < n; i++) {
    tied_arr_init(arr, i, tied_str(__tied_argv[i + 1]));
  }
  return arr;
}

static TiedVal tied_read_file(TiedVal path_val, TiedVal on_ok, TiedVal on_err) {
  FILE* f = fopen(path_val.as.str, "rb");
  if (!f) {
    TiedVal arg = tied_str(strerror(errno));
    return tied_call(on_err, 1, &arg);
  }
  fseek(f, 0, SEEK_END);
  long sz = ftell(f);
  fseek(f, 0, SEEK_SET);
  char* buf = (char*)tied_alloc((size_t)(sz > 0 ? sz : 0) + 1);
  if (sz > 0) {
    size_t n = fread(buf, 1, (size_t)sz, f);
    buf[n] = '\0';
  } else {
    buf[0] = '\0';
  }
  fclose(f);
  TiedVal arg = tied_str(buf);
  return tied_call(on_ok, 1, &arg);
}

static TiedVal tied_write_file(TiedVal path_val, TiedVal content_val, TiedVal on_ok, TiedVal on_err) {
  FILE* f = fopen(path_val.as.str, "wb");
  if (!f) {
    TiedVal arg = tied_str(strerror(errno));
    return tied_call(on_err, 1, &arg);
  }
  const char* s = content_val.as.str;
  size_t len = strlen(s);
  size_t written = fwrite(s, 1, len, f);
  fclose(f);
  if (written != len) {
    TiedVal arg = tied_str(strerror(errno));
    return tied_call(on_err, 1, &arg);
  }
  TiedVal ok = tied_bool(true);
  return tied_call(on_ok, 1, &ok);
}

static TiedVal tied_file_exists(TiedVal path_val) {
  FILE* f = fopen(path_val.as.str, "rb");
  if (!f) return tied_bool(false);
  fclose(f);
  return tied_bool(true);
}

static TiedVal tied_get_env(TiedVal name_val, TiedVal on_some, TiedVal on_none) {
  const char* val = getenv(name_val.as.str);
  if (!val) {
    return tied_call(on_none, 0, NULL);
  }
  TiedVal arg = tied_str(val);
  return tied_call(on_some, 1, &arg);
}

static TiedVal tied_promise_resolve(TiedVal value) {
  TiedPromise* p = (TiedPromise*)tied_alloc(sizeof(TiedPromise));
  p->value = value;
  TiedVal out;
  out.tag = TIED_PROMISE;
  out.as.promise = p;
  return out;
}

typedef struct TiedJob {
  TiedFn fn;
  struct TiedJob* next;
} TiedJob;

static TiedJob* __tied_job_head = NULL;
static TiedJob* __tied_job_tail = NULL;

static void tied_event_loop_drain(void) {
  while (__tied_job_head != NULL) {
    TiedJob* job = __tied_job_head;
    __tied_job_head = job->next;
    if (__tied_job_head == NULL) __tied_job_tail = NULL;
    job->fn.fn(job->fn.env, 0, NULL);
  }
}

static TiedVal tied_await(TiedVal value) {
  tied_event_loop_drain();
  if (value.tag == TIED_PROMISE && value.as.promise != NULL) {
    return value.as.promise->value;
  }
  return value;
}

static TiedVal tied_sleep_ms(TiedVal ms_val) {
  double ms = ms_val.as.num;
  if (ms > 0.0) {
#ifdef _WIN32
    Sleep((DWORD)ms);
#else
    struct timespec ts;
    long total_ms = (long)ms;
    ts.tv_sec = total_ms / 1000L;
    ts.tv_nsec = (total_ms % 1000L) * 1000000L;
    nanosleep(&ts, NULL);
#endif
  }
  return tied_promise_resolve(tied_void());
}

static TiedVal tied_str_trim(TiedVal s_val) {
  const char* s = s_val.as.str;
  size_t start = 0;
  size_t end = strlen(s);
  while (start < end && isspace((unsigned char)s[start])) start++;
  while (end > start && isspace((unsigned char)s[end - 1])) end--;
  size_t len = end - start;
  char* buf = (char*)tied_alloc(len + 1);
  memcpy(buf, s + start, len);
  buf[len] = '\0';
  return tied_str(buf);
}

static TiedVal tied_str_starts_with(TiedVal s_val, TiedVal p_val) {
  const char* s = s_val.as.str;
  const char* p = p_val.as.str;
  size_t lp = strlen(p);
  return tied_bool(strncmp(s, p, lp) == 0);
}

static TiedVal tied_str_ends_with(TiedVal s_val, TiedVal p_val) {
  const char* s = s_val.as.str;
  const char* p = p_val.as.str;
  size_t ls = strlen(s);
  size_t lp = strlen(p);
  if (lp > ls) return tied_bool(false);
  return tied_bool(strcmp(s + (ls - lp), p) == 0);
}

static TiedVal tied_str_to_upper(TiedVal s_val) {
  const char* s = s_val.as.str;
  size_t len = strlen(s);
  char* buf = (char*)tied_alloc(len + 1);
  for (size_t i = 0; i < len; i++) buf[i] = (char)toupper((unsigned char)s[i]);
  buf[len] = '\0';
  return tied_str(buf);
}

static TiedVal tied_str_to_lower(TiedVal s_val) {
  const char* s = s_val.as.str;
  size_t len = strlen(s);
  char* buf = (char*)tied_alloc(len + 1);
  for (size_t i = 0; i < len; i++) buf[i] = (char)tolower((unsigned char)s[i]);
  buf[len] = '\0';
  return tied_str(buf);
}

static TiedVal tied_str_len(TiedVal s_val) {
  const unsigned char* s = (const unsigned char*)s_val.as.str;
  double count = 0.0;
  for (size_t i = 0; s[i] != '\0'; i++) {
    if ((s[i] & 0xC0u) != 0x80u) count += 1.0;
  }
  return tied_num(count);
}

static size_t tied_utf8_byte_offset(const unsigned char* s, size_t len, int cp_idx) {
  if (cp_idx <= 0) return 0;
  int seen = 0;
  for (size_t i = 0; i < len; i++) {
    if ((s[i] & 0xC0u) != 0x80u) {
      if (seen == cp_idx) return i;
      seen++;
    }
  }
  return len;
}

static TiedVal tied_str_split(TiedVal s_val, TiedVal sep_val) {
  const char* s = s_val.as.str;
  const char* sep = sep_val.as.str;
  size_t ls = strlen(s);
  size_t lsep = strlen(sep);
  if (lsep == 0) {
    const unsigned char* us = (const unsigned char*)s;
    int count = 0;
    for (size_t i = 0; i < ls; i++) {
      if ((us[i] & 0xC0u) != 0x80u) count++;
    }
    TiedVal out = tied_arr_new(count);
    size_t i = 0;
    int idx = 0;
    while (i < ls) {
      size_t start = i++;
      while (i < ls && (us[i] & 0xC0u) == 0x80u) i++;
      size_t clen = i - start;
      char* buf = (char*)tied_alloc(clen + 1);
      memcpy(buf, s + start, clen);
      buf[clen] = '\0';
      tied_arr_init(out, idx++, tied_str(buf));
    }
    return out;
  }
  int count = 1;
  const char* p = s;
  while ((p = strstr(p, sep)) != NULL) {
    count++;
    p += lsep;
  }
  TiedVal out = tied_arr_new(count);
  int idx = 0;
  const char* cur = s;
  const char* hit = NULL;
  while ((hit = strstr(cur, sep)) != NULL) {
    size_t part_len = (size_t)(hit - cur);
    char* buf = (char*)tied_alloc(part_len + 1);
    memcpy(buf, cur, part_len);
    buf[part_len] = '\0';
    tied_arr_init(out, idx++, tied_str(buf));
    cur = hit + lsep;
  }
  size_t tail_len = strlen(cur);
  char* tail = (char*)tied_alloc(tail_len + 1);
  memcpy(tail, cur, tail_len);
  tail[tail_len] = '\0';
  tied_arr_init(out, idx, tied_str(tail));
  return out;
}

static TiedVal tied_str_index_of(TiedVal s_val, TiedVal needle_val) {
  const char* s = s_val.as.str;
  const char* needle = needle_val.as.str;
  if (needle[0] == '\0') return tied_num(0.0);
  const char* hit = strstr(s, needle);
  if (!hit) return tied_num(-1.0);
  size_t byte_idx = (size_t)(hit - s);
  const unsigned char* us = (const unsigned char*)s;
  double cp = 0.0;
  for (size_t i = 0; i < byte_idx; i++) {
    if ((us[i] & 0xC0u) != 0x80u) cp += 1.0;
  }
  return tied_num(cp);
}

static TiedVal tied_str_replace(TiedVal s_val, TiedVal target_val, TiedVal repl_val) {
  const char* s = s_val.as.str;
  const char* target = target_val.as.str;
  const char* repl = repl_val.as.str;
  size_t ls = strlen(s);
  size_t lt = strlen(target);
  size_t lr = strlen(repl);
  if (lt == 0) {
    char* buf = (char*)tied_alloc(lr + ls + 1);
    memcpy(buf, repl, lr);
    memcpy(buf + lr, s, ls);
    buf[lr + ls] = '\0';
    return tied_str(buf);
  }
  const char* hit = strstr(s, target);
  if (!hit) return s_val;
  size_t prefix = (size_t)(hit - s);
  size_t suffix = ls - prefix - lt;
  char* buf = (char*)tied_alloc(prefix + lr + suffix + 1);
  memcpy(buf, s, prefix);
  memcpy(buf + prefix, repl, lr);
  memcpy(buf + prefix + lr, hit + lt, suffix);
  buf[prefix + lr + suffix] = '\0';
  return tied_str(buf);
}

static TiedVal tied_str_slice(TiedVal s_val, TiedVal start_val, TiedVal end_val) {
  const char* s = s_val.as.str;
  const unsigned char* us = (const unsigned char*)s;
  size_t ls = strlen(s);
  int st = (int)start_val.as.num;
  int en = (int)end_val.as.num;
  if (st < 0) st = 0;
  if (en < st) en = st;
  size_t b_start = tied_utf8_byte_offset(us, ls, st);
  size_t b_end = tied_utf8_byte_offset(us, ls, en);
  size_t out_len = b_end > b_start ? b_end - b_start : 0;
  char* buf = (char*)tied_alloc(out_len + 1);
  if (out_len > 0) memcpy(buf, s + b_start, out_len);
  buf[out_len] = '\0';
  return tied_str(buf);
}

static TiedVal tied_json_quote_str(TiedVal s_val) {
  const unsigned char* s = (const unsigned char*)s_val.as.str;
  size_t len = strlen((const char*)s);
  char* buf = (char*)tied_alloc(len * 6 + 3);
  size_t pos = 0;
  buf[pos++] = '"';
  for (size_t i = 0; i < len; i++) {
    unsigned char c = s[i];
    if (c == '"') { buf[pos++] = '\\'; buf[pos++] = '"'; }
    else if (c == '\\') { buf[pos++] = '\\'; buf[pos++] = '\\'; }
    else if (c == '\n') { buf[pos++] = '\\'; buf[pos++] = 'n'; }
    else if (c == '\r') { buf[pos++] = '\\'; buf[pos++] = 'r'; }
    else if (c == '\t') { buf[pos++] = '\\'; buf[pos++] = 't'; }
    else if (c < 0x20) {
      snprintf(buf + pos, 7, "\\u%04x", c);
      pos += 6;
    } else {
      buf[pos++] = (char)c;
    }
  }
  buf[pos++] = '"';
  buf[pos] = '\0';
  return tied_str(buf);
}

static TiedVal tied_json_parse_num(TiedVal s_val, TiedVal on_ok, TiedVal on_err) {
  const char* s = s_val.as.str;
  while (isspace((unsigned char)*s)) s++;
  if (*s == '\0') {
    TiedVal e = tied_str("invalid number");
    return tied_call(on_err, 1, &e);
  }
  char* endptr = NULL;
  errno = 0;
  double val = strtod(s, &endptr);
  while (endptr && isspace((unsigned char)*endptr)) endptr++;
  if (errno != 0 || endptr == s || !endptr || *endptr != '\0' || !isfinite(val)) {
    TiedVal e = tied_str("invalid number");
    return tied_call(on_err, 1, &e);
  }
  TiedVal ok = tied_num(val);
  return tied_call(on_ok, 1, &ok);
}

static TiedVal tied_arr_append(TiedVal arr_val, TiedVal item) {
  TiedArr* src = arr_val.as.arr;
  TiedVal out = tied_arr_new(src->len + 1);
  for (int i = 0; i < src->len; i++) {
    tied_arr_init(out, i, tied_clone(src->items[i]));
  }
  tied_arr_init(out, src->len, tied_clone(item));
  return out;
}

static TiedVal tied_arr_slice(TiedVal arr_val, TiedVal start_val, TiedVal end_val) {
  TiedArr* src = arr_val.as.arr;
  int s = (int)start_val.as.num;
  int e = (int)end_val.as.num;
  if (s < 0) s = 0;
  if (s > src->len) s = src->len;
  if (e < s) e = s;
  if (e > src->len) e = src->len;
  int n = e - s;
  TiedVal out = tied_arr_new(n);
  for (int i = 0; i < n; i++) {
    tied_arr_init(out, i, tied_clone(src->items[s + i]));
  }
  return out;
}

static TiedVal tied_arr_map(TiedVal arr_val, TiedVal fn_val) {
  TiedArr* src = arr_val.as.arr;
  TiedVal out = tied_arr_new(src->len);
  for (int i = 0; i < src->len; i++) {
    TiedVal arg = tied_clone(src->items[i]);
    tied_arr_init(out, i, tied_call(fn_val, 1, &arg));
  }
  return out;
}

static TiedVal tied_arr_filter(TiedVal arr_val, TiedVal pred_val) {
  TiedArr* src = arr_val.as.arr;
  TiedVal* tmp = src->len > 0 ? (TiedVal*)tied_alloc(sizeof(TiedVal) * (size_t)src->len) : NULL;
  int n = 0;
  for (int i = 0; i < src->len; i++) {
    TiedVal arg = tied_clone(src->items[i]);
    TiedVal keep = tied_call(pred_val, 1, &arg);
    if (tied_as_bool(keep)) {
      tmp[n++] = tied_clone(src->items[i]);
    }
  }
  TiedVal out = tied_arr_new(n);
  for (int i = 0; i < n; i++) tied_arr_init(out, i, tmp[i]);
  return out;
}

static TiedVal tied_remove_file(TiedVal path_val, TiedVal on_ok, TiedVal on_err) {
  if (remove(path_val.as.str) != 0) {
    TiedVal arg = tied_str(strerror(errno));
    return tied_call(on_err, 1, &arg);
  }
  TiedVal ok = tied_bool(true);
  return tied_call(on_ok, 1, &ok);
}

static TiedVal tied_promise_all(TiedVal tasks_val) {
  tied_event_loop_drain();
  TiedArr* src = tasks_val.as.arr;
  TiedVal out = tied_arr_new(src->len);
  for (int i = 0; i < src->len; i++) {
    tied_arr_init(out, i, tied_await(src->items[i]));
  }
  return tied_promise_resolve(out);
}

static TiedVal tied_promise_race(TiedVal tasks_val) {
  tied_event_loop_drain();
  TiedArr* src = tasks_val.as.arr;
  if (src->len == 0) {
    tied_panic(tied_str("std/async.race requires at least one promise"));
  }
  return tied_promise_resolve(tied_await(src->items[0]));
}
"#;
