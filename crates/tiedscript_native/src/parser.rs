use crate::ast::*;
use crate::diagnostics::{make_error, make_error_notes, Diagnostic, Span};
use crate::lexer::{Token, TokenKind, TokenValue};

const RESERVED_NAMES: &[&str] = &[
    "arguments", "await", "break", "case", "catch", "class", "console", "const", "continue",
    "debugger", "default", "delete", "do", "else", "enum", "eval", "export", "extends", "false",
    "finally", "for", "function", "globalThis", "if", "implements", "import", "in", "Infinity",
    "instanceof", "interface", "let", "NaN", "new", "null", "package", "private", "protected",
    "public", "return", "static", "super", "switch", "this", "throw", "true", "try", "typeof",
    "undefined", "var", "void", "while", "with", "yield",
];

fn token_span(token: &Token) -> Span {
    Span {
        start: token.start,
        end: token.end,
    }
}

fn describe_token(token: &Token) -> String {
    match token.kind {
        TokenKind::Eof => "end of file".to_string(),
        TokenKind::Identifier => format!("identifier `{}`", token.text),
        TokenKind::Number => format!("number `{}`", token.text),
        TokenKind::String => "string literal".to_string(),
        _ => format!("`{}`", token.kind.text()),
    }
}


pub struct Parser {
    tokens: Vec<Token>,
    pos: usize,
    next_expr_id: usize,
    allow_internal_names: bool,
}

impl Parser {
    pub fn new(tokens: Vec<Token>) -> Self {
        Parser {
            tokens,
            pos: 0,
            next_expr_id: 1,
            allow_internal_names: false,
        }
    }

    pub fn new_internal(tokens: Vec<Token>) -> Self {
        Parser {
            tokens,
            pos: 0,
            next_expr_id: 1,
            allow_internal_names: true,
        }
    }

    fn fresh_id(&mut self) -> usize {
        let id = self.next_expr_id;
        self.next_expr_id += 1;
        id
    }

    pub fn parse_program(&mut self) -> Result<Program, Diagnostic> {
        let mut decls = Vec::new();
        let mut imports = Vec::new();
        while !self.check(TokenKind::Eof) {
            if self.is_contextual("import") {
                imports.push(self.parse_import()?);
                continue;
            }
            decls.push(self.parse_decl()?);
        }
        let eof = self.peek();
        Ok(Program {
            kind: "program",
            imports,
            decls,
            span: Span {
                start: 0,
                end: eof.end,
            },
        })
    }

    fn is_top_level_sync(token: &Token) -> bool {
        matches!(
            token.kind,
            TokenKind::Function
                | TokenKind::Type
                | TokenKind::Enum
                | TokenKind::Eof
        ) || (token.kind == TokenKind::Identifier
            && matches!(token.text.as_str(), "async" | "extern" | "import" | "export"))
    }

    fn synchronize_top_level(&mut self) {
        if !self.check(TokenKind::Eof) {
            self.advance();
        }
        let mut brace_depth = 0usize;
        while !self.check(TokenKind::Eof) {
            let tok = self.peek();
            match tok.kind {
                TokenKind::LBrace => {
                    brace_depth += 1;
                    self.advance();
                }
                TokenKind::RBrace => {
                    if brace_depth > 0 {
                        brace_depth -= 1;
                    }
                    self.advance();
                }
                _ => {
                    if brace_depth == 0 && Self::is_top_level_sync(&tok) {
                        break;
                    }
                    self.advance();
                }
            }
        }
    }

    fn parse_program_recovering(&mut self) -> (Program, Vec<Diagnostic>) {
        let mut imports = Vec::new();
        let mut decls = Vec::new();
        let mut diagnostics = Vec::new();
        while !self.check(TokenKind::Eof) {
            if self.check(TokenKind::Identifier) && self.peek().text == "import" {
                match self.parse_import() {
                    Ok(imp) => imports.push(imp),
                    Err(diag) => {
                        diagnostics.push(diag);
                        self.synchronize_top_level();
                    }
                }
                continue;
            }
            match self.parse_decl() {
                Ok(decl) => decls.push(decl),
                Err(diag) => {
                    diagnostics.push(diag);
                    self.synchronize_top_level();
                }
            }
        }
        let eof = self.peek();
        (
            Program {
                kind: "program",
                imports,
                decls,
                span: Span {
                    start: 0,
                    end: eof.end,
                },
            },
            diagnostics,
        )
    }

    fn peek(&self) -> Token {
        self.peek_at(0)
    }

    fn peek_at(&self, offset: usize) -> Token {
        let index = (self.pos + offset).min(self.tokens.len() - 1);
        self.tokens[index].clone()
    }

    fn previous(&self) -> Token {
        self.tokens[self.pos.saturating_sub(1)].clone()
    }

    fn check(&self, kind: TokenKind) -> bool {
        self.peek().kind == kind
    }

    fn advance(&mut self) -> Token {
        let token = self.peek();
        if self.pos < self.tokens.len() - 1 {
            self.pos += 1;
        }
        token
    }

    fn match_kind(&mut self, kind: TokenKind) -> Option<Token> {
        if self.check(kind) {
            Some(self.advance())
        } else {
            None
        }
    }

    fn expect(&mut self, kind: TokenKind, description: Option<&str>) -> Result<Token, Diagnostic> {
        let token = self.peek();
        if token.kind == kind {
            return Ok(self.advance());
        }
        let expected = description
            .map(|text| text.to_string())
            .unwrap_or_else(|| format!("`{}`", kind.text()));
        Err(make_error(
            "E0100",
            format!("expected {}, found {}", expected, describe_token(&token)),
            token_span(&token),
        ))
    }

    fn fail<T>(
        &self,
        token: &Token,
        message: impl Into<String>,
        notes: Option<Vec<String>>,
    ) -> Result<T, Diagnostic> {
        Err(self.make_fail(token, "E0100", message.into(), notes))
    }

    fn fail_with_code<T>(
        &self,
        token: &Token,
        code: &str,
        message: impl Into<String>,
        notes: Option<Vec<String>>,
    ) -> Result<T, Diagnostic> {
        Err(self.make_fail(token, code, message.into(), notes))
    }

    fn make_fail(&self, token: &Token, code: &str, message: String, notes: Option<Vec<String>>) -> Diagnostic {
        match notes {
            Some(notes) if !notes.is_empty() => make_error_notes(code, message, token_span(token), notes),
            _ => make_error(code, message, token_span(token)),
        }
    }

    fn validate_name(&self, token: &Token, what: &str) -> Result<(), Diagnostic> {
        if !self.allow_internal_names && token.text.starts_with("__tied") {
            return self.fail_with_code(
                token,
                "E0101",
                format!("identifier `{}` is reserved", token.text),
                Some(vec!["names starting with `__tied` are reserved for the compiler".to_string()]),
            );
        }
        if token.text == "__proto__" {
            return self.fail_with_code(
                token,
                "E0101",
                "`__proto__` is reserved and cannot be used as a name",
                None,
            );
        }
        if RESERVED_NAMES.contains(&token.text.as_str()) {
            return self.fail_with_code(
                token,
                "E0101",
                format!("`{}` is reserved and cannot be used as {}", token.text, what),
                None,
            );
        }
        Ok(())
    }

    fn parse_name(&mut self, what: &str) -> Result<Token, Diagnostic> {
        let token = self.peek();
        if token.kind != TokenKind::Identifier {
            return self.fail(
                &token,
                format!("expected {}, found {}", what, describe_token(&token)),
                None,
            );
        }
        self.validate_name(&token, what)?;
        self.advance();
        Ok(token)
    }

    fn is_property_name_token(kind: TokenKind) -> bool {
        matches!(
            kind,
            TokenKind::Identifier
                | TokenKind::Function
                | TokenKind::Let
                | TokenKind::Const
                | TokenKind::Return
                | TokenKind::If
                | TokenKind::Else
                | TokenKind::While
                | TokenKind::For
                | TokenKind::Break
                | TokenKind::Continue
                | TokenKind::Match
                | TokenKind::Type
                | TokenKind::Enum
                | TokenKind::True
                | TokenKind::False
        )
    }

    fn parse_property_name(&mut self, what: &str) -> Result<Token, Diagnostic> {
        let token = self.peek();
        if !Self::is_property_name_token(token.kind) {
            return self.fail(
                &token,
                format!("expected {}, found {}", what, describe_token(&token)),
                None,
            );
        }
        if token.text == "__proto__" {
            return self.fail_with_code(
                &token,
                "E0101",
                "`__proto__` is reserved and cannot be used as a property name",
                None,
            );
        }
        self.advance();
        Ok(token)
    }

    fn is_contextual(&self, word: &str) -> bool {
        let token = self.peek();
        token.kind == TokenKind::Identifier && token.text == word
    }

    fn parse_import(&mut self) -> Result<ImportDecl, Diagnostic> {
        let import_token = self.advance();
        self.expect(TokenKind::LBrace, Some("`{`"))?;
        let mut names = Vec::new();
        while !self.check(TokenKind::RBrace) {
            if self.check(TokenKind::Eof) {
                let token = self.peek();
                return self.fail(&token, "expected `}`, found end of file", None);
            }
            let name = self.parse_name("imported name")?;
            let mut alias = None;
            let mut alias_span = None;
            let mut end = name.end;
            if self.is_contextual("as") {
                self.advance();
                let alias_token = self.parse_name("import alias")?;
                end = alias_token.end;
                alias_span = Some(token_span(&alias_token));
                alias = Some(alias_token.text.clone());
            }
            names.push(ImportName {
                kind: "importName",
                name: name.text.clone(),
                name_span: token_span(&name),
                alias,
                alias_span,
                span: Span {
                    start: name.start,
                    end,
                },
            });
            if self.match_kind(TokenKind::Comma).is_some() {
                continue;
            }
            break;
        }
        self.expect(TokenKind::RBrace, Some("`}`"))?;
        if names.is_empty() {
            return self.fail(
                &import_token,
                "an import must name at least one item",
                Some(vec!["write `import { name } from \"./module.tied\";`".to_string()]),
            );
        }
        if !self.is_contextual("from") {
            let token = self.peek();
            return self.fail(
                &token,
                format!("expected `from`, found {}", describe_token(&token)),
                None,
            );
        }
        self.advance();
        let source_token = self.peek();
        let source = match (&source_token.kind, &source_token.value) {
            (TokenKind::String, Some(TokenValue::String(value))) => value.clone(),
            _ => {
                return self.fail(
                    &source_token,
                    format!(
                        "expected a module path string, found {}",
                        describe_token(&source_token)
                    ),
                    None,
                )
            }
        };
        self.advance();
        let semi = self.expect(TokenKind::Semicolon, None)?;
        Ok(ImportDecl {
            kind: "import",
            names,
            source,
            source_span: token_span(&source_token),
            span: Span {
                start: import_token.start,
                end: semi.end,
            },
        })
    }

    fn parse_decl(&mut self) -> Result<Decl, Diagnostic> {
        if self.is_contextual("export") {
            let export_token = self.advance();
            let mut decl = self.parse_decl()?;
            match &mut decl {
                Decl::Function(d) => {
                    d.exported = true;
                    d.span.start = export_token.start;
                }
                Decl::Extern(d) => {
                    d.exported = true;
                    d.span.start = export_token.start;
                }
                Decl::Refinement(d) => {
                    d.exported = true;
                    d.span.start = export_token.start;
                }
                Decl::TypeAlias(d) => {
                    d.exported = true;
                    d.span.start = export_token.start;
                }
                Decl::Enum(d) => {
                    d.exported = true;
                    d.span.start = export_token.start;
                }
            }
            return Ok(decl);
        }
        if self.is_contextual("extern") {
            return Ok(Decl::Extern(self.parse_extern_function_decl()?));
        }
        if self.is_contextual("async") {
            let async_token = self.advance();
            let mut decl = self.parse_function_decl(true)?;
            decl.span.start = async_token.start;
            return Ok(Decl::Function(decl));
        }
        let token = self.peek();
        match token.kind {
            TokenKind::Function => Ok(Decl::Function(self.parse_function_decl(false)?)),
            TokenKind::Type => self.parse_type_decl(),
            TokenKind::Enum => Ok(Decl::Enum(self.parse_enum_decl()?)),
            _ => self.fail(
                &token,
                format!(
                    "expected a top-level declaration (`function`, `type`, or `enum`), found {}",
                    describe_token(&token)
                ),
                None,
            ),
        }
    }

    fn parse_extern_function_decl(&mut self) -> Result<ExternFunctionDecl, Diagnostic> {
        let extern_token = self.advance();
        self.expect(TokenKind::Function, Some("`function`"))?;
        let name_token = self.parse_name("extern function name")?;
        self.expect(TokenKind::LParen, Some("`(`"))?;
        let mut params = Vec::new();
        while !self.check(TokenKind::RParen) {
            if self.check(TokenKind::Eof) {
                let token = self.peek();
                return self.fail(&token, "expected `)`, found end of file", None);
            }
            params.push(self.parse_param()?);
            if self.match_kind(TokenKind::Comma).is_some() {
                continue;
            }
            break;
        }
        self.expect(TokenKind::RParen, Some("`)`"))?;
        self.expect(TokenKind::Colon, Some("`:`"))?;
        let return_type = self.parse_type()?;
        let js_name = if self.match_kind(TokenKind::Equal).is_some() {
            let str_tok = self.expect(TokenKind::String, Some("JavaScript target string"))?;
            match str_tok.value {
                Some(TokenValue::String(s)) => s,
                _ => name_token.text.clone(),
            }
        } else {
            name_token.text.clone()
        };
        let semi = self.expect(TokenKind::Semicolon, None)?;
        Ok(ExternFunctionDecl {
            kind: "externFunction",
            exported: false,
            name: name_token.text.clone(),
            name_span: token_span(&name_token),
            js_name,
            params,
            return_type,
            span: Span {
                start: extern_token.start,
                end: semi.end,
            },
        })
    }

    fn parse_function_decl(&mut self, is_async: bool) -> Result<FunctionDecl, Diagnostic> {
        let function_token = self.expect(TokenKind::Function, None)?;
        let name_token = self.parse_name("function name")?;
        let type_params = self.parse_type_params()?;
        self.expect(TokenKind::LParen, Some("`(`"))?;
        let mut params = Vec::new();
        while !self.check(TokenKind::RParen) {
            if self.check(TokenKind::Eof) {
                let token = self.peek();
                return self.fail(&token, "expected `)`, found end of file", None);
            }
            params.push(self.parse_param()?);
            if self.match_kind(TokenKind::Comma).is_some() {
                continue;
            }
            break;
        }
        self.expect(TokenKind::RParen, Some("`)`"))?;
        let mut return_type = None;
        if self.match_kind(TokenKind::Colon).is_some() {
            return_type = Some(self.parse_type()?);
        }
        let mut needs = Vec::new();
        if self.is_contextual("needs") {
            self.advance();
            self.expect(TokenKind::LBrace, Some("`{`"))?;
            while !self.check(TokenKind::RBrace) && !self.check(TokenKind::Eof) {
                let eff = self.expect(TokenKind::Identifier, Some("capability name"))?;
                needs.push(eff.text);
                if self.match_kind(TokenKind::Comma).is_none() {
                    break;
                }
            }
            self.expect(TokenKind::RBrace, Some("`}`"))?;
        }
        let body = self.parse_block()?;
        Ok(FunctionDecl {
            kind: "function",
            exported: false,
            is_async,
            name: name_token.text.clone(),
            name_span: token_span(&name_token),
            type_params,
            params,
            return_type,
            needs,
            span: Span {
                start: function_token.start,
                end: body.span.end,
            },
            body,
        })
    }

    fn parse_param(&mut self) -> Result<Param, Diagnostic> {
        let (name, name_span, pattern, start) = if self.check(TokenKind::LBrace) || self.check(TokenKind::LBracket) {
            let pat = self.parse_binding_pattern("parameter")?;
            let span = pat.span();
            (String::new(), span, Some(pat), span.start)
        } else {
            let param_name = self.parse_name("parameter name")?;
            let span = token_span(&param_name);
            (param_name.text.clone(), span, None, param_name.start)
        };
        self.expect(TokenKind::Colon, Some("`:`"))?;
        let ty = self.parse_type()?;
        Ok(Param {
            kind: "param",
            name,
            name_span,
            pattern,
            span: Span {
                start,
                end: ty.span().end,
            },
            ty,
        })
    }

    fn parse_type_decl(&mut self) -> Result<Decl, Diagnostic> {
        let saved = self.pos;
        let type_token = self.expect(TokenKind::Type, None)?;
        let name_token = self.parse_name("type name")?;
        if !self.check(TokenKind::Less) && self.check(TokenKind::Equal) {
            self.advance();
            if !self.check(TokenKind::LBrace) {
                let base_type = self.parse_type()?;
                if self.is_contextual("where") {
                    self.advance();
                    let predicate = self.parse_expression()?;
                    let semi = self.expect(TokenKind::Semicolon, Some("`;`"))?;
                    return Ok(Decl::Refinement(RefinementDecl {
                        kind: "refinement",
                        name: name_token.text.clone(),
                        name_span: token_span(&name_token),
                        base_type,
                        predicate,
                        exported: false,
                        span: Span {
                            start: type_token.start,
                            end: semi.end,
                        },
                    }));
                }
            }
        }
        self.pos = saved;
        Ok(Decl::TypeAlias(self.parse_type_alias_decl()?))
    }

    fn parse_type_alias_decl(&mut self) -> Result<TypeAliasDecl, Diagnostic> {
        let type_token = self.expect(TokenKind::Type, None)?;
        let name_token = self.parse_name("type name")?;
        let type_params = self.parse_type_params()?;
        self.expect(TokenKind::Equal, Some("`=`"))?;
        self.expect(TokenKind::LBrace, Some("`{`"))?;
        let mut fields = Vec::new();
        while !self.check(TokenKind::RBrace) {
            if self.check(TokenKind::Eof) {
                let token = self.peek();
                return self.fail(&token, "expected `}`, found end of file", None);
            }
            let readonly = if self.is_contextual("readonly") {
                self.advance();
                true
            } else {
                false
            };
            let field_name = self.parse_property_name("field name")?;
            let optional = self.match_kind(TokenKind::Question).is_some();
            self.expect(TokenKind::Colon, Some("`:`"))?;
            let ty = self.parse_type()?;
            fields.push(FieldDecl {
                kind: "field",
                readonly,
                optional,
                name: field_name.text.clone(),
                name_span: token_span(&field_name),
                span: Span {
                    start: field_name.start,
                    end: ty.span().end,
                },
                ty,
            });
            if self.match_kind(TokenKind::Comma).is_some() {
                continue;
            }
            break;
        }
        self.expect(TokenKind::RBrace, Some("`}`"))?;
        let semi = self.expect(TokenKind::Semicolon, None)?;
        Ok(TypeAliasDecl {
            kind: "typeAlias",
            exported: false,
            name: name_token.text.clone(),
            name_span: token_span(&name_token),
            type_params,
            fields,
            span: Span {
                start: type_token.start,
                end: semi.end,
            },
        })
    }

    fn parse_enum_decl(&mut self) -> Result<EnumDecl, Diagnostic> {
        let enum_token = self.expect(TokenKind::Enum, None)?;
        let name_token = self.parse_name("enum name")?;
        let type_params = self.parse_type_params()?;
        self.expect(TokenKind::LBrace, Some("`{`"))?;
        let mut variants = Vec::new();
        while !self.check(TokenKind::RBrace) {
            if self.check(TokenKind::Eof) {
                let token = self.peek();
                return self.fail(&token, "expected `}`, found end of file", None);
            }
            let variant_name = self.parse_name("variant name")?;
            let mut payload = Vec::new();
            let mut end = variant_name.end;
            if self.match_kind(TokenKind::LParen).is_some() {
                if self.check(TokenKind::RParen) {
                    let token = self.peek();
                    return self.fail(
                        &token,
                        "unit variants are written without `()`; payload variants require at least one type",
                        None,
                    );
                }
                while !self.check(TokenKind::RParen) {
                    if self.check(TokenKind::Eof) {
                        let token = self.peek();
                        return self.fail(&token, "expected `)`, found end of file", None);
                    }
                    payload.push(self.parse_type()?);
                    if self.match_kind(TokenKind::Comma).is_some() {
                        continue;
                    }
                    break;
                }
                end = self.expect(TokenKind::RParen, Some("`)`"))?.end;
            }
            variants.push(VariantDecl {
                kind: "variant",
                name: variant_name.text.clone(),
                name_span: token_span(&variant_name),
                payload,
                span: Span {
                    start: variant_name.start,
                    end,
                },
            });
            if self.match_kind(TokenKind::Comma).is_some() {
                continue;
            }
            break;
        }
        let close = self.expect(TokenKind::RBrace, Some("`}`"))?;
        Ok(EnumDecl {
            kind: "enum",
            exported: false,
            name: name_token.text.clone(),
            name_span: token_span(&name_token),
            type_params,
            variants,
            span: Span {
                start: enum_token.start,
                end: close.end,
            },
        })
    }

    fn parse_type_params(&mut self) -> Result<Vec<TypeParam>, Diagnostic> {
        if !self.check(TokenKind::Less) {
            return Ok(Vec::new());
        }
        self.advance();
        if self.check(TokenKind::Greater) {
            let token = self.peek();
            return self.fail(&token, "type parameter list cannot be empty", None);
        }
        let mut params = Vec::new();
        while !self.check(TokenKind::Greater) {
            if self.check(TokenKind::Eof) {
                let token = self.peek();
                return self.fail(&token, "expected `>`, found end of file", None);
            }
            let name_token = self.parse_name("type parameter")?;
            let span = token_span(&name_token);
            params.push(TypeParam::new(name_token.text, span));
            if self.match_kind(TokenKind::Comma).is_some() {
                continue;
            }
            break;
        }
        self.expect(TokenKind::Greater, Some("`>`"))?;
        Ok(params)
    }

    fn parse_type_arguments(&mut self) -> Result<Vec<TypeExpr>, Diagnostic> {
        self.expect(TokenKind::Less, Some("`<`"))?;
        if self.check(TokenKind::Greater) {
            let token = self.peek();
            return self.fail(&token, "type argument list cannot be empty", None);
        }
        let mut args = Vec::new();
        while !self.check(TokenKind::Greater) {
            if self.check(TokenKind::Eof) {
                let token = self.peek();
                return self.fail(&token, "expected `>`, found end of file", None);
            }
            args.push(self.parse_type()?);
            if self.match_kind(TokenKind::Comma).is_some() {
                continue;
            }
            break;
        }
        self.expect(TokenKind::Greater, Some("`>`"))?;
        Ok(args)
    }

    fn parse_function_type(&mut self) -> Result<TypeExpr, Diagnostic> {
        let open = self.expect(TokenKind::LParen, Some("`(`"))?;
        let mut params = Vec::new();
        while !self.check(TokenKind::RParen) {
            if self.check(TokenKind::Eof) {
                let token = self.peek();
                return self.fail(&token, "expected `)`, found end of file", None);
            }
            params.push(self.parse_type()?);
            if self.match_kind(TokenKind::Comma).is_some() {
                continue;
            }
            break;
        }
        self.expect(TokenKind::RParen, Some("`)`"))?;
        self.expect(TokenKind::Arrow, Some("`=>`"))?;
        let return_type = self.parse_type()?;
        let end = return_type.span().end;
        Ok(TypeExpr::Function(FunctionTypeExpr {
            kind: "functionType",
            params,
            return_type: Box::new(return_type),
            span: Span {
                start: open.start,
                end,
            },
        }))
    }

    /// At a `(` in type position: true when the matching `)` is followed by `=>`,
    /// meaning a function type rather than a parenthesised type.
    fn paren_starts_function_type(&self) -> bool {
        let mut depth = 0usize;
        let mut offset = 0usize;
        loop {
            let token = self.peek_at(offset);
            match token.kind {
                TokenKind::LParen => depth += 1,
                TokenKind::RParen => {
                    depth -= 1;
                    if depth == 0 {
                        return self.peek_at(offset + 1).kind == TokenKind::Arrow;
                    }
                }
                TokenKind::Eof => return false,
                _ => {}
            }
            offset += 1;
        }
    }

    fn parse_type(&mut self) -> Result<TypeExpr, Diagnostic> {
        if self.check(TokenKind::LParen) {
            if self.paren_starts_function_type() {
                return self.parse_function_type();
            }
            let open = self.advance();
            let mut ty = self.parse_type()?;
            self.expect(TokenKind::RParen, Some("`)`"))?;
            if !self.check(TokenKind::LBracket) {
                return Ok(ty);
            }
            while self.check(TokenKind::LBracket) {
                self.advance();
                let close = self.expect(TokenKind::RBracket, Some("`]`"))?;
                ty = TypeExpr::Array(ArrayTypeExpr {
                    kind: "arrayType",
                    span: Span {
                        start: open.start,
                        end: close.end,
                    },
                    element: Box::new(ty),
                });
            }
            return Ok(ty);
        }
        let token = self.peek();
        if token.kind != TokenKind::Identifier {
            return self.fail(
                &token,
                format!("expected a type, found {}", describe_token(&token)),
                None,
            );
        }
        if token.text.starts_with("__tied") {
            return self.fail_with_code(
                &token,
                "E0101",
                format!("identifier `{}` is reserved", token.text),
                Some(vec!["names starting with `__tied` are reserved for the compiler".to_string()]),
            );
        }
        self.advance();
        let mut type_args = Vec::new();
        let mut end = token.end;
        if self.check(TokenKind::Less) {
            type_args = self.parse_type_arguments()?;
            end = self.previous().end;
        }
        let mut ty = TypeExpr::Named(NamedTypeExpr {
            kind: "namedType",
            name: token.text.clone(),
            type_args,
            span: Span {
                start: token.start,
                end,
            },
        });
        while self.check(TokenKind::LBracket) {
            self.advance();
            let close = self.expect(TokenKind::RBracket, Some("`]`"))?;
            ty = TypeExpr::Array(ArrayTypeExpr {
                kind: "arrayType",
                span: Span {
                    start: token.start,
                    end: close.end,
                },
                element: Box::new(ty),
            });
        }
        Ok(ty)
    }

    fn parse_block(&mut self) -> Result<Block, Diagnostic> {
        let open = self.expect(TokenKind::LBrace, Some("`{`"))?;
        let mut statements = Vec::new();

        while !self.check(TokenKind::RBrace) && !self.check(TokenKind::Eof) {
            if self.match_kind(TokenKind::Semicolon).is_some() {
                continue;
            }
            if self.is_contextual("defer") && self.peek_at(1).kind == TokenKind::LBrace {
                let kw = self.advance();
                let body = self.parse_block()?;
                let span = Span { start: kw.start, end: body.span.end };
                statements.push(Stmt::Defer(DeferStmt { kind: "defer", body, span }));
                continue;
            }
            match self.peek().kind {
                TokenKind::Let | TokenKind::Const => {
                    statements.push(Stmt::Var(self.parse_var_decl(true)?));
                    continue;
                }
                TokenKind::Return => {
                    statements.push(Stmt::Return(self.parse_return_stmt()?));
                    continue;
                }
                TokenKind::If => {
                    statements.push(Stmt::If(self.parse_if_stmt()?));
                    continue;
                }
                TokenKind::While => {
                    statements.push(Stmt::While(self.parse_while_stmt()?));
                    continue;
                }
                TokenKind::For => {
                    let parsed = self.parse_for_stmt()?;
                    statements.push(parsed);
                    continue;
                }
                TokenKind::Break => {
                    let token = self.advance();
                    let semi = self.expect(TokenKind::Semicolon, None)?;
                    statements.push(Stmt::Break(BreakStmt {
                        kind: "break",
                        span: Span {
                            start: token.start,
                            end: semi.end,
                        },
                    }));
                    continue;
                }
                TokenKind::Continue => {
                    let token = self.advance();
                    let semi = self.expect(TokenKind::Semicolon, None)?;
                    statements.push(Stmt::Continue(ContinueStmt {
                        kind: "continue",
                        span: Span {
                            start: token.start,
                            end: semi.end,
                        },
                    }));
                    continue;
                }
                TokenKind::LBrace => {
                    let block = self.parse_block()?;
                    let span = block.span;
                    statements.push(Stmt::Block(BlockStmt {
                        kind: "blockStmt",
                        block,
                        span,
                    }));
                    continue;
                }
                _ => {
                    let expr = self.parse_expression()?;
                    let semi = self.expect(TokenKind::Semicolon, None)?;
                    let span = Span {
                        start: expr.span().start,
                        end: semi.end,
                    };
                    statements.push(Stmt::Expr(ExprStmt {
                        kind: "exprStmt",
                        expr,
                        span,
                    }));
                }
            }
        }

        let close = self.expect(TokenKind::RBrace, Some("`}`"))?;
        Ok(Block {
            kind: "block",
            statements,
            span: Span {
                start: open.start,
                end: close.end,
            },
        })
    }

    fn parse_binding_pattern(&mut self, what: &str) -> Result<BindingPattern, Diagnostic> {
        let token = self.peek();
        if token.kind == TokenKind::LBrace {
            let open = self.advance();
            let mut fields = Vec::new();
            while !self.check(TokenKind::RBrace) {
                if self.check(TokenKind::Eof) {
                    let tok = self.peek();
                    return self.fail(&tok, "expected `}`, found end of file", None);
                }
                let prop = self.parse_property_name("field name")?;
                let (pattern, end) = if self.match_kind(TokenKind::Colon).is_some() {
                    let pat = self.parse_binding_pattern("binding")?;
                    let end = pat.span().end;
                    (pat, end)
                } else {
                    self.validate_name(&prop, "a binding")?;
                    let pat = BindingPattern::Identifier(IdentifierBinding {
                        kind: "identifierBinding",
                        name: prop.text.clone(),
                        span: token_span(&prop),
                    });
                    (pat, prop.end)
                };
                fields.push(ObjectBindingField {
                    kind: "objectBindingField",
                    name: prop.text.clone(),
                    name_span: token_span(&prop),
                    pattern,
                    span: Span {
                        start: prop.start,
                        end,
                    },
                });
                if self.match_kind(TokenKind::Comma).is_some() {
                    continue;
                }
                break;
            }
            let close = self.expect(TokenKind::RBrace, Some("`}`"))?;
            return Ok(BindingPattern::Object(ObjectBindingPattern {
                kind: "objectBindingPattern",
                fields,
                span: Span {
                    start: open.start,
                    end: close.end,
                },
            }));
        }
        if token.kind == TokenKind::LBracket {
            let open = self.advance();
            let mut elements = Vec::new();
            while !self.check(TokenKind::RBracket) {
                if self.check(TokenKind::Eof) {
                    let tok = self.peek();
                    return self.fail(&tok, "expected `]`, found end of file", None);
                }
                elements.push(self.parse_binding_pattern("binding")?);
                if self.match_kind(TokenKind::Comma).is_some() {
                    continue;
                }
                break;
            }
            let close = self.expect(TokenKind::RBracket, Some("`]`"))?;
            return Ok(BindingPattern::Array(ArrayBindingPattern {
                kind: "arrayBindingPattern",
                elements,
                span: Span {
                    start: open.start,
                    end: close.end,
                },
            }));
        }
        let name_token = self.parse_name(what)?;
        Ok(BindingPattern::Identifier(IdentifierBinding {
            kind: "identifierBinding",
            name: name_token.text.clone(),
            span: token_span(&name_token),
        }))
    }

    fn parse_var_decl(&mut self, require_semicolon: bool) -> Result<VarDeclStmt, Diagnostic> {
        let kind_token = self.peek();
        if kind_token.kind != TokenKind::Let && kind_token.kind != TokenKind::Const {
            return self.fail(
                &kind_token,
                format!("expected `let` or `const`, found {}", describe_token(&kind_token)),
                None,
            );
        }
        self.advance();
        let decl_kind = if kind_token.kind == TokenKind::Let {
            DeclKind::Let
        } else {
            DeclKind::Const
        };
        let (name, name_span, pattern) = if self.check(TokenKind::LBrace) || self.check(TokenKind::LBracket) {
            let pat = self.parse_binding_pattern("variable binding")?;
            let span = pat.span();
            (String::new(), span, Some(pat))
        } else {
            let name_token = self.parse_name("variable name")?;
            (name_token.text.clone(), token_span(&name_token), None)
        };
        let mut type_annotation = None;
        if self.match_kind(TokenKind::Colon).is_some() {
            type_annotation = Some(self.parse_type()?);
        }
        self.expect(TokenKind::Equal, Some("`=`"))?;
        let init = self.parse_expression()?;
        let mut end = init.span().end;
        if require_semicolon {
            end = self.expect(TokenKind::Semicolon, None)?.end;
        }
        Ok(VarDeclStmt {
            kind: "var",
            decl_kind,
            name,
            name_span,
            pattern,
            type_annotation,
            init,
            span: Span {
                start: kind_token.start,
                end,
            },
        })
    }

    fn parse_return_stmt(&mut self) -> Result<ReturnStmt, Diagnostic> {
        let return_token = self.expect(TokenKind::Return, None)?;
        let mut value = None;
        if !self.check(TokenKind::Semicolon) {
            value = Some(self.parse_expression()?);
        }
        let semi = self.expect(TokenKind::Semicolon, None)?;
        Ok(ReturnStmt {
            kind: "return",
            value,
            span: Span {
                start: return_token.start,
                end: semi.end,
            },
        })
    }

    fn parse_if_stmt(&mut self) -> Result<IfStmt, Diagnostic> {
        let if_token = self.expect(TokenKind::If, None)?;
        self.expect(TokenKind::LParen, Some("`(`"))?;
        let condition = self.parse_expression()?;
        self.expect(TokenKind::RParen, Some("`)`"))?;
        let then_branch = self.parse_block()?;
        let mut else_branch: Option<Box<ElseBranch>> = None;
        if self.match_kind(TokenKind::Else).is_some() {
            if self.check(TokenKind::If) {
                else_branch = Some(Box::new(ElseBranch::If(self.parse_if_stmt()?)));
            } else {
                else_branch = Some(Box::new(ElseBranch::Block(self.parse_block()?)));
            }
        }
        let end = match &else_branch {
            Some(branch) => branch.span().end,
            None => then_branch.span.end,
        };
        Ok(IfStmt {
            kind: "if",
            condition,
            then_branch,
            else_branch,
            span: Span {
                start: if_token.start,
                end,
            },
        })
    }

    fn parse_while_stmt(&mut self) -> Result<WhileStmt, Diagnostic> {
        let while_token = self.expect(TokenKind::While, None)?;
        self.expect(TokenKind::LParen, Some("`(`"))?;
        let condition = self.parse_expression()?;
        self.expect(TokenKind::RParen, Some("`)`"))?;
        let body = self.parse_block()?;
        let span = Span {
            start: while_token.start,
            end: body.span.end,
        };
        Ok(WhileStmt {
            kind: "while",
            condition,
            body,
            span,
        })
    }

    fn is_for_of_ahead(&self) -> bool {
        if !self.check(TokenKind::Let) && !self.check(TokenKind::Const) {
            return false;
        }
        let first = self.peek_at(1);
        if first.kind == TokenKind::Identifier {
            let second = self.peek_at(2);
            return second.kind == TokenKind::Identifier && second.text == "of";
        }
        if first.kind == TokenKind::LBrace || first.kind == TokenKind::LBracket {
            let mut offset = 1usize;
            let mut depth = 0usize;
            while self.pos + offset < self.tokens.len() {
                let tok = self.peek_at(offset);
                match tok.kind {
                    TokenKind::LBrace | TokenKind::LBracket => depth += 1,
                    TokenKind::RBrace | TokenKind::RBracket => {
                        depth = depth.saturating_sub(1);
                        if depth == 0 {
                            let after = self.peek_at(offset + 1);
                            return after.kind == TokenKind::Identifier && after.text == "of";
                        }
                    }
                    TokenKind::Eof => return false,
                    _ => {}
                }
                offset += 1;
            }
        }
        false
    }

    fn parse_for_stmt(&mut self) -> Result<Stmt, Diagnostic> {
        let for_token = self.expect(TokenKind::For, None)?;
        self.expect(TokenKind::LParen, Some("`(`"))?;

        if self.is_for_of_ahead() {
            let decl_kind = if self.peek().kind == TokenKind::Let {
                DeclKind::Let
            } else {
                DeclKind::Const
            };
            self.advance();
            let (name, name_span, pattern) = if self.check(TokenKind::LBrace) || self.check(TokenKind::LBracket) {
                let pat = self.parse_binding_pattern("loop variable")?;
                let span = pat.span();
                (String::new(), span, Some(pat))
            } else {
                let binding_token = self.parse_name("loop variable")?;
                (binding_token.text.clone(), token_span(&binding_token), None)
            };
            self.advance(); // consume `of`
            let iterable = self.parse_expression()?;
            self.expect(TokenKind::RParen, Some("`)`"))?;
            let body = self.parse_block()?;
            let span = Span {
                start: for_token.start,
                end: body.span.end,
            };
            return Ok(Stmt::ForOf(ForOfStmt {
                kind: "forOf",
                decl_kind,
                name,
                name_span,
                pattern,
                iterable,
                body,
                span,
            }));
        }

        let mut init: Option<Box<ForInit>> = None;
        if self.check(TokenKind::Let) || self.check(TokenKind::Const) {
            init = Some(Box::new(ForInit::Var(self.parse_var_decl(false)?)));
        } else if !self.check(TokenKind::Semicolon) {
            init = Some(Box::new(ForInit::Expr(self.parse_expression()?)));
        }
        self.expect(TokenKind::Semicolon, Some("`;`"))?;

        let mut condition = None;
        if !self.check(TokenKind::Semicolon) {
            condition = Some(self.parse_expression()?);
        }
        self.expect(TokenKind::Semicolon, Some("`;`"))?;

        let mut update = None;
        if !self.check(TokenKind::RParen) {
            update = Some(self.parse_expression()?);
        }
        self.expect(TokenKind::RParen, Some("`)`"))?;
        let body = self.parse_block()?;
        let span = Span {
            start: for_token.start,
            end: body.span.end,
        };
        Ok(Stmt::For(ForStmt {
            kind: "for",
            init,
            condition,
            update,
            body,
            span,
        }))
    }

    fn parse_expression(&mut self) -> Result<Expr, Diagnostic> {
        self.parse_assignment()
    }

    fn parse_assignment(&mut self) -> Result<Expr, Diagnostic> {
        let left = self.parse_conditional()?;
        let op = match self.peek().kind {
            TokenKind::Equal => Some(AssignOperator::Equal),
            TokenKind::PlusEqual => Some(AssignOperator::PlusEqual),
            TokenKind::MinusEqual => Some(AssignOperator::MinusEqual),
            TokenKind::StarEqual => Some(AssignOperator::StarEqual),
            TokenKind::SlashEqual => Some(AssignOperator::SlashEqual),
            TokenKind::PercentEqual => Some(AssignOperator::PercentEqual),
            _ => None,
        };
        if let Some(op) = op {
            let op_token = self.advance();
            let right = self.parse_assignment()?;
            let span = Span {
                start: left.span().start,
                end: right.span().end,
            };
            return Ok(Expr::Assign(AssignExpr {
                id: self.fresh_id(),
                kind: "assign",
                op,
                target: Box::new(left),
                value: Box::new(right),
                op_span: token_span(&op_token),
                span,
            }));
        }
        Ok(left)
    }

    fn parse_conditional(&mut self) -> Result<Expr, Diagnostic> {
        let condition = self.parse_pipe()?;
        if self.match_kind(TokenKind::Question).is_some() {
            let consequent = self.parse_assignment()?;
            self.expect(TokenKind::Colon, Some("`:`"))?;
            let alternate = self.parse_assignment()?;
            let span = Span {
                start: condition.span().start,
                end: alternate.span().end,
            };
            return Ok(Expr::Conditional(ConditionalExpr {
                id: self.fresh_id(),
                kind: "conditional",
                condition: Box::new(condition),
                consequent: Box::new(consequent),
                alternate: Box::new(alternate),
                span,
            }));
        }
        Ok(condition)
    }

    fn parse_binary_level(
        &mut self,
        operators: &[TokenKind],
        next: fn(&mut Self) -> Result<Expr, Diagnostic>,
    ) -> Result<Expr, Diagnostic> {
        let mut left = next(self)?;
        while operators.contains(&self.peek().kind) {
            let op_token = self.advance();
            let op = match op_token.kind {
                TokenKind::QuestionQuestion => BinaryOperator::Coalesce,
                TokenKind::OrOr => BinaryOperator::Or,
                TokenKind::AndAnd => BinaryOperator::And,
                TokenKind::EqualEqualEqual => BinaryOperator::StrictEqual,
                TokenKind::BangEqualEqual => BinaryOperator::StrictNotEqual,
                TokenKind::Less => BinaryOperator::Less,
                TokenKind::LessEqual => BinaryOperator::LessEqual,
                TokenKind::Greater => BinaryOperator::Greater,
                TokenKind::GreaterEqual => BinaryOperator::GreaterEqual,
                TokenKind::Plus => BinaryOperator::Plus,
                TokenKind::Minus => BinaryOperator::Minus,
                TokenKind::Star => BinaryOperator::Star,
                TokenKind::Slash => BinaryOperator::Slash,
                TokenKind::Percent => BinaryOperator::Percent,
                _ => unreachable!(),
            };
            let right = next(self)?;
            let span = Span {
                start: left.span().start,
                end: right.span().end,
            };
            left = Expr::Binary(BinaryExpr {
                id: self.fresh_id(),
                kind: "binary",
                op,
                left: Box::new(left),
                right: Box::new(right),
                op_span: token_span(&op_token),
                span,
            });
        }
        Ok(left)
    }

    fn parse_pipe(&mut self) -> Result<Expr, Diagnostic> {
        let mut expr = self.parse_coalesce()?;
        while self.match_kind(TokenKind::PipeGreater).is_some() {
            let rhs = self.parse_coalesce()?;
            let span = Span {
                start: expr.span().start,
                end: rhs.span().end,
            };
            expr = match rhs {
                Expr::Call(mut call) => {
                    call.args.insert(0, expr);
                    call.span = span;
                    Expr::Call(call)
                }
                callee => Expr::Call(CallExpr {
                    id: self.fresh_id(),
                    kind: "call",
                    callee: Box::new(callee),
                    type_args: Vec::new(),
                    args: vec![expr],
                    span,
                }),
            };
        }
        Ok(expr)
    }

    fn parse_coalesce(&mut self) -> Result<Expr, Diagnostic> {
        self.parse_binary_level(&[TokenKind::QuestionQuestion], Self::parse_or)
    }

    fn parse_or(&mut self) -> Result<Expr, Diagnostic> {
        self.parse_binary_level(&[TokenKind::OrOr], Self::parse_and)
    }

    fn parse_and(&mut self) -> Result<Expr, Diagnostic> {
        self.parse_binary_level(&[TokenKind::AndAnd], Self::parse_equality)
    }

    fn parse_equality(&mut self) -> Result<Expr, Diagnostic> {
        let mut left = self.parse_comparison()?;
        loop {
            let kind = self.peek().kind;
            if kind == TokenKind::EqualEqual || kind == TokenKind::BangEqual {
                let token = self.peek();
                let suggestion = if kind == TokenKind::EqualEqual { "===" } else { "!==" };
                return self.fail(
                    &token,
                    format!(
                        "loose equality `{}` is not allowed; use `{}` instead",
                        kind.text(),
                        suggestion
                    ),
                    Some(vec!["TiedScript has no implicit type coercion".to_string()]),
                );
            }
            if kind != TokenKind::EqualEqualEqual && kind != TokenKind::BangEqualEqual {
                break;
            }
            let op_token = self.advance();
            let right = self.parse_comparison()?;
            let op = if kind == TokenKind::EqualEqualEqual {
                BinaryOperator::StrictEqual
            } else {
                BinaryOperator::StrictNotEqual
            };
            let span = Span {
                start: left.span().start,
                end: right.span().end,
            };
            left = Expr::Binary(BinaryExpr {
                id: self.fresh_id(),
                kind: "binary",
                op,
                left: Box::new(left),
                right: Box::new(right),
                op_span: token_span(&op_token),
                span,
            });
        }
        Ok(left)
    }

    fn parse_comparison(&mut self) -> Result<Expr, Diagnostic> {
        self.parse_binary_level(
            &[
                TokenKind::Less,
                TokenKind::LessEqual,
                TokenKind::Greater,
                TokenKind::GreaterEqual,
            ],
            Self::parse_term,
        )
    }

    fn parse_term(&mut self) -> Result<Expr, Diagnostic> {
        self.parse_binary_level(&[TokenKind::Plus, TokenKind::Minus], Self::parse_factor)
    }

    fn parse_factor(&mut self) -> Result<Expr, Diagnostic> {
        self.parse_binary_level(
            &[TokenKind::Star, TokenKind::Slash, TokenKind::Percent],
            Self::parse_unary,
        )
    }

    fn parse_unary(&mut self) -> Result<Expr, Diagnostic> {
        if self.is_contextual("move") && self.peek_at(1).kind == TokenKind::Identifier {
            let kw = self.advance();
            let inner = self.parse_postfix()?;
            let span = Span { start: kw.start, end: inner.span().end };
            return Ok(Expr::Move(MoveExpr {
                id: self.fresh_id(),
                kind: "move",
                expr: Box::new(inner),
                span,
            }));
        }
        if self.is_contextual("await") {
            let await_tok = self.advance();
            let inner = self.parse_unary()?;
            let span = Span {
                start: await_tok.start,
                end: inner.span().end,
            };
            return Ok(Expr::Await(AwaitExpr {
                id: self.fresh_id(),
                kind: "await",
                expr: Box::new(inner),
                span,
            }));
        }
        let token = self.peek();
        if matches!(
            token.kind,
            TokenKind::Minus
                | TokenKind::Bang
                | TokenKind::PlusPlus
                | TokenKind::MinusMinus
        ) {
            self.advance();
            let operand = self.parse_unary()?;
            if token.kind == TokenKind::PlusPlus || token.kind == TokenKind::MinusMinus {
                let op = if token.kind == TokenKind::PlusPlus {
                    UpdateOperator::PlusPlus
                } else {
                    UpdateOperator::MinusMinus
                };
                let span = Span {
                    start: token.start,
                    end: operand.span().end,
                };
                return Ok(Expr::Update(UpdateExpr {
                    id: self.fresh_id(),
                    kind: "update",
                    op,
                    prefix: true,
                    operand: Box::new(operand),
                    op_span: token_span(&token),
                    span,
                }));
            }
            let op = if token.kind == TokenKind::Minus {
                UnaryOperator::Minus
            } else {
                UnaryOperator::Bang
            };
            let span = Span {
                start: token.start,
                end: operand.span().end,
            };
            return Ok(Expr::Unary(UnaryExpr {
                id: self.fresh_id(),
                kind: "unary",
                op,
                operand: Box::new(operand),
                op_span: token_span(&token),
                span,
            }));
        }
        self.parse_postfix()
    }

    fn is_postfix_try_follower(kind: TokenKind) -> bool {
        matches!(
            kind,
            TokenKind::Semicolon
                | TokenKind::RParen
                | TokenKind::RBracket
                | TokenKind::RBrace
                | TokenKind::Comma
                | TokenKind::Dot
                | TokenKind::Colon
                | TokenKind::Plus
                | TokenKind::Star
                | TokenKind::Slash
                | TokenKind::Percent
                | TokenKind::Less
                | TokenKind::LessEqual
                | TokenKind::Greater
                | TokenKind::GreaterEqual
                | TokenKind::EqualEqual
                | TokenKind::BangEqual
                | TokenKind::EqualEqualEqual
                | TokenKind::BangEqualEqual
                | TokenKind::AndAnd
                | TokenKind::OrOr
                | TokenKind::QuestionQuestion
                | TokenKind::Question
                | TokenKind::Eof
        )
    }

    fn parse_postfix(&mut self) -> Result<Expr, Diagnostic> {
        let mut expr = self.parse_primary()?;
        loop {
            let token = self.peek();
            if token.kind == TokenKind::Less {
                if self.peek_at(1).kind == TokenKind::Greater {
                    self.parse_type_arguments()?;
                }
                let saved = self.pos;
                let type_args = self.parse_type_arguments().ok();
                if let Some(type_args) = type_args {
                    if self.check(TokenKind::LParen) {
                        let args = self.parse_arguments()?;
                        let close = self.previous();
                        let span = Span {
                            start: expr.span().start,
                            end: close.end,
                        };
                        expr = Expr::Call(CallExpr {
                            id: self.fresh_id(),
                            kind: "call",
                            callee: Box::new(expr),
                            type_args,
                            args,
                            span,
                        });
                        continue;
                    }
                }
                self.pos = saved;
                break;
            }
            if token.kind == TokenKind::Question && Self::is_postfix_try_follower(self.peek_at(1).kind) {
                let q = self.advance();
                let span = Span {
                    start: expr.span().start,
                    end: q.end,
                };
                expr = Expr::Try(TryExpr {
                    id: self.fresh_id(),
                    kind: "try",
                    expr: Box::new(expr),
                    span,
                });
                continue;
            }
            if token.kind == TokenKind::LParen {
                let args = self.parse_arguments()?;
                let close = self.previous();
                let span = Span {
                    start: expr.span().start,
                    end: close.end,
                };
                expr = Expr::Call(CallExpr {
                    id: self.fresh_id(),
                    kind: "call",
                    callee: Box::new(expr),
                    type_args: Vec::new(),
                    args,
                    span,
                });
                continue;
            }
            if token.kind == TokenKind::Dot {
                self.advance();
                let field_token = self.parse_property_name("field name")?;
                let span = Span {
                    start: expr.span().start,
                    end: field_token.end,
                };
                expr = Expr::Field(FieldAccessExpr {
                    id: self.fresh_id(),
                    kind: "field",
                    object: Box::new(expr),
                    field: field_token.text.clone(),
                    field_span: token_span(&field_token),
                    span,
                });
                continue;
            }
            if token.kind == TokenKind::LBracket {
                self.advance();
                let index = self.parse_expression()?;
                let close = self.expect(TokenKind::RBracket, Some("`]`"))?;
                let span = Span {
                    start: expr.span().start,
                    end: close.end,
                };
                expr = Expr::Index(IndexExpr {
                    id: self.fresh_id(),
                    kind: "index",
                    object: Box::new(expr),
                    index: Box::new(index),
                    span,
                });
                continue;
            }
            if token.kind == TokenKind::PlusPlus || token.kind == TokenKind::MinusMinus {
                let op_token = self.advance();
                let op = if op_token.kind == TokenKind::PlusPlus {
                    UpdateOperator::PlusPlus
                } else {
                    UpdateOperator::MinusMinus
                };
                let span = Span {
                    start: expr.span().start,
                    end: op_token.end,
                };
                expr = Expr::Update(UpdateExpr {
                    id: self.fresh_id(),
                    kind: "update",
                    op,
                    prefix: false,
                    operand: Box::new(expr),
                    op_span: token_span(&op_token),
                    span,
                });
                break;
            }
            break;
        }
        Ok(expr)
    }

    fn parse_arguments(&mut self) -> Result<Vec<Expr>, Diagnostic> {
        self.expect(TokenKind::LParen, Some("`(`"))?;
        let mut args = Vec::new();
        while !self.check(TokenKind::RParen) {
            if self.check(TokenKind::Eof) {
                let token = self.peek();
                return self.fail(&token, "expected `)`, found end of file", None);
            }
            args.push(self.parse_expression()?);
            if self.match_kind(TokenKind::Comma).is_some() {
                continue;
            }
            break;
        }
        self.expect(TokenKind::RParen, Some("`)`"))?;
        Ok(args)
    }

    fn parse_arrow(&mut self) -> Result<Expr, Diagnostic> {
        let open = self.expect(TokenKind::LParen, Some("`(`"))?;
        let mut params = Vec::new();
        while !self.check(TokenKind::RParen) {
            if self.check(TokenKind::Eof) {
                let token = self.peek();
                return self.fail(&token, "expected `)`, found end of file", None);
            }
            params.push(self.parse_param()?);
            if self.match_kind(TokenKind::Comma).is_some() {
                continue;
            }
            break;
        }
        self.expect(TokenKind::RParen, Some("`)`"))?;
        if !self.check(TokenKind::Colon) {
            let token = self.peek();
            return self.fail(
                &token,
                format!(
                    "expected `:` and a return type for the arrow function, found {}",
                    describe_token(&token)
                ),
                Some(vec![
                    "arrow functions must annotate their return type: `(x: number): number => x`"
                        .to_string(),
                ]),
            );
        }
        self.advance();
        let return_type = self.parse_type()?;
        self.expect(TokenKind::Arrow, Some("`=>`"))?;
        let (body, expression_body, end) = if self.check(TokenKind::LBrace) {
            let block = self.parse_block()?;
            let end = block.span.end;
            (block, false, end)
        } else {
            let value = self.parse_expression()?;
            let span = value.span();
            let block = Block {
                kind: "block",
                statements: vec![Stmt::Return(ReturnStmt {
                    kind: "return",
                    value: Some(value),
                    span,
                })],
                span,
            };
            (block, true, span.end)
        };
        Ok(Expr::Arrow(ArrowExpr {
            id: self.fresh_id(),
            kind: "arrow",
            params,
            return_type,
            body,
            expression_body,
            span: Span {
                start: open.start,
                end,
            },
        }))
    }

    fn paren_starts_arrow(&self) -> bool {
        if !self.check(TokenKind::LParen) {
            return false;
        }
        let first = self.peek_at(1);
        if first.kind == TokenKind::RParen {
            return true;
        }
        if first.kind == TokenKind::Identifier && self.peek_at(2).kind == TokenKind::Colon {
            return true;
        }
        if first.kind == TokenKind::LBrace || first.kind == TokenKind::LBracket {
            let mut offset = 1usize;
            let mut depth = 1usize;
            while self.pos + offset < self.tokens.len() {
                match self.peek_at(offset).kind {
                    TokenKind::LParen => depth += 1,
                    TokenKind::RParen => {
                        depth -= 1;
                        if depth == 0 {
                            return self.peek_at(offset + 1).kind == TokenKind::Colon;
                        }
                    }
                    TokenKind::Eof => return false,
                    _ => {}
                }
                offset += 1;
            }
        }
        false
    }

    fn parse_primary(&mut self) -> Result<Expr, Diagnostic> {
        let token = self.peek();
        match token.kind {
            TokenKind::Number => {
                self.advance();
                let value = match token.value {
                    Some(TokenValue::Number(value)) => value,
                    _ => 0.0,
                };
                Ok(Expr::Number(NumberLiteral {
                    id: self.fresh_id(),
                    kind: "number",
                    value,
                    span: token_span(&token),
                }))
            }
            TokenKind::String => {
                self.advance();
                let value = match &token.value {
                    Some(TokenValue::String(value)) => value.clone(),
                    _ => String::new(),
                };
                Ok(Expr::String(StringLiteral {
                    id: self.fresh_id(),
                    kind: "string",
                    value,
                    span: token_span(&token),
                }))
            }
            TokenKind::NoSubstitutionTemplate => {
                self.advance();
                let value = match &token.value {
                    Some(TokenValue::String(value)) => value.clone(),
                    _ => String::new(),
                };
                Ok(Expr::Template(TemplateLiteral {
                    id: self.fresh_id(),
                    kind: "templateLiteral",
                    quasis: vec![value],
                    expressions: Vec::new(),
                    span: token_span(&token),
                }))
            }
            TokenKind::TemplateHead => {
                self.advance();
                let head = match &token.value {
                    Some(TokenValue::String(value)) => value.clone(),
                    _ => String::new(),
                };
                let mut quasis = vec![head];
                let mut expressions = Vec::new();
                loop {
                    expressions.push(self.parse_expression()?);
                    let next = self.peek();
                    match next.kind {
                        TokenKind::TemplateMiddle => {
                            self.advance();
                            let chunk = match &next.value {
                                Some(TokenValue::String(value)) => value.clone(),
                                _ => String::new(),
                            };
                            quasis.push(chunk);
                        }
                        TokenKind::TemplateTail => {
                            self.advance();
                            let chunk = match &next.value {
                                Some(TokenValue::String(value)) => value.clone(),
                                _ => String::new(),
                            };
                            quasis.push(chunk);
                            return Ok(Expr::Template(TemplateLiteral {
                                id: self.fresh_id(),
                                kind: "templateLiteral",
                                quasis,
                                expressions,
                                span: Span {
                                    start: token.start,
                                    end: next.end,
                                },
                            }));
                        }
                        _ => {
                            return self.fail(
                                &next,
                                format!("expected template continuation, found {}", describe_token(&next)),
                                None,
                            );
                        }
                    }
                }
            }
            TokenKind::True | TokenKind::False => {
                self.advance();
                Ok(Expr::Boolean(BooleanLiteral {
                    id: self.fresh_id(),
                    kind: "boolean",
                    value: token.kind == TokenKind::True,
                    span: token_span(&token),
                }))
            }
            TokenKind::Identifier => {
                self.advance();
                Ok(Expr::Identifier(IdentifierExpr {
                    id: self.fresh_id(),
                    kind: "identifier",
                    name: token.text.clone(),
                    span: token_span(&token),
                }))
            }
            TokenKind::LParen if self.paren_starts_arrow() => {
                self.parse_arrow()
            }
            TokenKind::LParen => {
                self.advance();
                let expr = self.parse_expression()?;
                self.expect(TokenKind::RParen, Some("`)`"))?;
                Ok(expr)
            }
            TokenKind::LBracket => {
                let open = self.advance();
                let mut elements = Vec::new();
                while !self.check(TokenKind::RBracket) {
                    if self.check(TokenKind::Eof) {
                        let token = self.peek();
                        return self.fail(&token, "expected `]`, found end of file", None);
                    }
                    elements.push(self.parse_expression()?);
                    if self.match_kind(TokenKind::Comma).is_some() {
                        continue;
                    }
                    break;
                }
                let close = self.expect(TokenKind::RBracket, Some("`]`"))?;
                Ok(Expr::Array(ArrayLiteral {
                    id: self.fresh_id(),
                    kind: "array",
                    elements,
                    span: Span {
                        start: open.start,
                        end: close.end,
                    },
                }))
            }
            TokenKind::LBrace => {
                let open = self.advance();
                let mut fields = Vec::new();
                while !self.check(TokenKind::RBrace) {
                    if self.check(TokenKind::Eof) {
                        let token = self.peek();
                        return self.fail(&token, "expected `}`, found end of file", None);
                    }
                    let field_token = self.parse_property_name("field name")?;
                    let value = if self.match_kind(TokenKind::Colon).is_some() {
                        self.parse_expression()?
                    } else if field_token.kind == TokenKind::Identifier {
                        self.validate_name(&field_token, "a shorthand property")?;
                        Expr::Identifier(IdentifierExpr {
                            id: self.fresh_id(),
                            kind: "identifier",
                            name: field_token.text.clone(),
                            span: token_span(&field_token),
                        })
                    } else {
                        let next = self.peek();
                        return self.fail(
                            &next,
                            format!(
                                "expected `:` after property `{}`, found {}",
                                field_token.text,
                                describe_token(&next)
                            ),
                            None,
                        );
                    };
                    let value_end = value.span().end;
                    fields.push(ObjectLiteralField {
                        kind: "field",
                        name: field_token.text.clone(),
                        name_span: token_span(&field_token),
                        value,
                        span: Span {
                            start: field_token.start,
                            end: value_end,
                        },
                    });
                    if self.match_kind(TokenKind::Comma).is_some() {
                        continue;
                    }
                    break;
                }
                let close = self.expect(TokenKind::RBrace, Some("`}`"))?;
                Ok(Expr::Object(ObjectLiteral {
                    id: self.fresh_id(),
                    kind: "object",
                    fields,
                    span: Span {
                        start: open.start,
                        end: close.end,
                    },
                }))
            }
            TokenKind::Match => Ok(Expr::Match(self.parse_match_expression()?)),
            _ => self.fail(
                &token,
                format!("expected an expression, found {}", describe_token(&token)),
                None,
            ),
        }
    }

    fn parse_match_expression(&mut self) -> Result<MatchExpr, Diagnostic> {
        let match_token = self.expect(TokenKind::Match, None)?;
        self.expect(TokenKind::LParen, Some("`(`"))?;
        let scrutinee = self.parse_expression()?;
        self.expect(TokenKind::RParen, Some("`)`"))?;
        self.expect(TokenKind::LBrace, Some("`{`"))?;
        if self.check(TokenKind::RBrace) {
            let token = self.peek();
            return self.fail(&token, "match expression must have at least one arm", None);
        }
        let mut arms = Vec::new();
        while !self.check(TokenKind::RBrace) {
            if self.check(TokenKind::Eof) {
                let token = self.peek();
                return self.fail(&token, "expected `}`, found end of file", None);
            }
            let pattern = self.parse_pattern()?;
            let guard = if self.is_contextual("when") {
                self.advance();
                Some(self.parse_expression()?)
            } else {
                None
            };
            self.expect(TokenKind::Arrow, Some("`=>`"))?;
            let body = self.parse_expression()?;
            let arm_span = Span {
                start: pattern.span().start,
                end: body.span().end,
            };
            arms.push(MatchArm {
                kind: "matchArm",
                pattern,
                guard,
                body,
                span: arm_span,
            });
            if self.match_kind(TokenKind::Comma).is_some() {
                continue;
            }
            if self.check(TokenKind::RBrace) {
                break;
            }
            let next = self.peek();
            return self.fail(
                &next,
                format!(
                    "expected `,` or `}}` after match arm, found {}",
                    describe_token(&next)
                ),
                None,
            );
        }
        let close = self.expect(TokenKind::RBrace, Some("`}`"))?;
        Ok(MatchExpr {
            id: self.fresh_id(),
            kind: "match",
            scrutinee: Box::new(scrutinee),
            arms,
            span: Span {
                start: match_token.start,
                end: close.end,
            },
        })
    }

    fn parse_pattern(&mut self) -> Result<Pattern, Diagnostic> {
        let token = self.peek();
        match token.kind {
            TokenKind::True | TokenKind::False => {
                self.advance();
                return Ok(Pattern::Boolean(BooleanPattern {
                    kind: "booleanPattern",
                    value: token.kind == TokenKind::True,
                    span: token_span(&token),
                }));
            }
            TokenKind::Minus if self.peek_at(1).kind == TokenKind::Number => {
                let minus = self.advance();
                let num = self.advance();
                let value = match num.value {
                    Some(TokenValue::Number(v)) => -v,
                    _ => 0.0,
                };
                return Ok(Pattern::Number(NumberPattern {
                    kind: "numberPattern",
                    value,
                    span: Span {
                        start: minus.start,
                        end: num.end,
                    },
                }));
            }
            TokenKind::Number => {
                self.advance();
                let value = match token.value {
                    Some(TokenValue::Number(v)) => v,
                    _ => 0.0,
                };
                return Ok(Pattern::Number(NumberPattern {
                    kind: "numberPattern",
                    value,
                    span: token_span(&token),
                }));
            }
            TokenKind::String => {
                self.advance();
                let value = match &token.value {
                    Some(TokenValue::String(v)) => v.clone(),
                    _ => String::new(),
                };
                return Ok(Pattern::String(StringPattern {
                    kind: "stringPattern",
                    value,
                    span: token_span(&token),
                }));
            }
            TokenKind::LBrace => {
                let open = self.advance();
                let mut fields = Vec::new();
                while !self.check(TokenKind::RBrace) {
                    if self.check(TokenKind::Eof) {
                        let tok = self.peek();
                        return self.fail(&tok, "expected `}`, found end of file", None);
                    }
                    let prop = self.parse_property_name("field name")?;
                    let (pattern, end) = if self.match_kind(TokenKind::Colon).is_some() {
                        let pat = self.parse_pattern()?;
                        let end = pat.span().end;
                        (pat, end)
                    } else {
                        self.validate_name(&prop, "a pattern binding")?;
                        let pat = Pattern::Binding(BindingPatternNode {
                            kind: "bindingPattern",
                            name: prop.text.clone(),
                            span: token_span(&prop),
                        });
                        (pat, prop.end)
                    };
                    fields.push(ObjectPatternField {
                        kind: "objectPatternField",
                        name: prop.text.clone(),
                        name_span: token_span(&prop),
                        pattern,
                        span: Span {
                            start: prop.start,
                            end,
                        },
                    });
                    if self.match_kind(TokenKind::Comma).is_some() {
                        continue;
                    }
                    break;
                }
                let close = self.expect(TokenKind::RBrace, Some("`}`"))?;
                return Ok(Pattern::Object(ObjectPattern {
                    kind: "objectPattern",
                    fields,
                    span: Span {
                        start: open.start,
                        end: close.end,
                    },
                }));
            }
            TokenKind::LBracket => {
                let open = self.advance();
                let mut elements = Vec::new();
                while !self.check(TokenKind::RBracket) {
                    if self.check(TokenKind::Eof) {
                        let tok = self.peek();
                        return self.fail(&tok, "expected `]`, found end of file", None);
                    }
                    elements.push(self.parse_pattern()?);
                    if self.match_kind(TokenKind::Comma).is_some() {
                        continue;
                    }
                    break;
                }
                let close = self.expect(TokenKind::RBracket, Some("`]`"))?;
                return Ok(Pattern::Array(ArrayPattern {
                    kind: "arrayPattern",
                    elements,
                    span: Span {
                        start: open.start,
                        end: close.end,
                    },
                }));
            }
            _ => {}
        }
        if token.kind != TokenKind::Identifier {
            return self.fail(
                &token,
                format!(
                    "expected a pattern (`_`, binding, literal, or `Enum.Variant`), found {}",
                    describe_token(&token)
                ),
                None,
            );
        }
        let enum_token = self.advance();
        self.validate_name(&enum_token, "a pattern")?;

        if !self.check(TokenKind::Dot) {
            if enum_token.text == "_" {
                return Ok(Pattern::Wildcard(WildcardPattern {
                    kind: "wildcardPattern",
                    span: token_span(&enum_token),
                }));
            }
            return Ok(Pattern::Binding(BindingPatternNode {
                kind: "bindingPattern",
                name: enum_token.text.clone(),
                span: token_span(&enum_token),
            }));
        }

        self.advance();
        let variant_token = self.parse_name("variant name")?;
        let mut bindings = Vec::new();
        let mut nested_patterns = Vec::new();
        let mut has_nested = false;
        let mut end = variant_token.end;
        if self.match_kind(TokenKind::LParen).is_some() {
            if self.check(TokenKind::RParen) {
                let token = self.peek();
                return self.fail(
                    &token,
                    "unit variants are matched without `()`; payload variants require at least one binding",
                    None,
                );
            }
            while !self.check(TokenKind::RParen) {
                if self.check(TokenKind::Eof) {
                    let token = self.peek();
                    return self.fail(&token, "expected `)`, found end of file", None);
                }
                let pat = self.parse_pattern()?;
                match &pat {
                    Pattern::Wildcard(w) => {
                        bindings.push(PatternBinding {
                            name: "_".to_string(),
                            span: w.span,
                        });
                    }
                    Pattern::Binding(b) => {
                        bindings.push(PatternBinding {
                            name: b.name.clone(),
                            span: b.span,
                        });
                    }
                    other => {
                        has_nested = true;
                        bindings.push(PatternBinding {
                            name: "_".to_string(),
                            span: other.span(),
                        });
                    }
                }
                nested_patterns.push(pat);
                if self.match_kind(TokenKind::Comma).is_some() {
                    continue;
                }
                break;
            }
            end = self.expect(TokenKind::RParen, Some("`)`"))?.end;
        }
        Ok(Pattern::Variant(VariantPattern {
            kind: "variantPattern",
            enum_name: enum_token.text.clone(),
            enum_name_span: token_span(&enum_token),
            variant_name: variant_token.text.clone(),
            variant_span: token_span(&variant_token),
            bindings,
            patterns: if has_nested { Some(nested_patterns) } else { None },
            span: Span {
                start: enum_token.start,
                end,
            },
        }))
    }
}

pub fn parse(tokens: Vec<Token>) -> Result<Program, Diagnostic> {
    Parser::new(tokens).parse_program()
}

pub fn parse_recovering(tokens: Vec<Token>) -> (Program, Vec<Diagnostic>) {
    Parser::new(tokens).parse_program_recovering()
}

pub fn parse_with_next_id(
    tokens: Vec<Token>,
    internal: bool,
    next_expr_id: &mut usize,
) -> Result<Program, Diagnostic> {
    let mut parser = if internal {
        Parser::new_internal(tokens)
    } else {
        Parser::new(tokens)
    };
    parser.next_expr_id = *next_expr_id;
    let res = parser.parse_program();
    *next_expr_id = parser.next_expr_id;
    res
}
