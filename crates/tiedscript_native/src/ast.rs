use crate::diagnostics::Span;
use serde::Serialize;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Program {
    pub kind: &'static str,
    pub imports: Vec<ImportDecl>,
    pub decls: Vec<Decl>,
    pub span: Span,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportName {
    pub kind: &'static str,
    pub name: String,
    pub name_span: Span,
    pub alias: Option<String>,
    pub alias_span: Option<Span>,
    pub span: Span,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportDecl {
    pub kind: &'static str,
    pub names: Vec<ImportName>,
    pub source: String,
    pub source_span: Span,
    pub span: Span,
}

#[derive(Clone, Debug, Serialize)]
#[serde(untagged)]
pub enum Decl {
    Function(FunctionDecl),
    Extern(ExternFunctionDecl),
    TypeAlias(TypeAliasDecl),
    Refinement(RefinementDecl),
    Enum(EnumDecl),
}

impl Decl {
    pub fn name(&self) -> &str {
        match self {
            Decl::Function(d) => &d.name,
            Decl::Extern(d) => &d.name,
            Decl::TypeAlias(d) => &d.name,
            Decl::Enum(d) => &d.name,
            Decl::Refinement(d) => &d.name,
        }
    }

    pub fn name_span(&self) -> Span {
        match self {
            Decl::Function(d) => d.name_span,
            Decl::Extern(d) => d.name_span,
            Decl::TypeAlias(d) => d.name_span,
            Decl::Enum(d) => d.name_span,
            Decl::Refinement(d) => d.name_span,
        }
    }

    pub fn span(&self) -> Span {
        match self {
            Decl::Function(d) => d.span,
            Decl::Extern(d) => d.span,
            Decl::TypeAlias(d) => d.span,
            Decl::Refinement(d) => d.span,
            Decl::Enum(d) => d.span,
        }
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExternFunctionDecl {
    pub kind: &'static str,
    pub exported: bool,
    pub name: String,
    pub name_span: Span,
    pub js_name: String,
    pub params: Vec<Param>,
    pub return_type: TypeExpr,
    pub span: Span,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TypeParam {
    pub kind: &'static str,
    pub name: String,
    pub name_span: Span,
    pub span: Span,
}

impl TypeParam {
    pub fn new(name: String, span: Span) -> Self {
        TypeParam {
            kind: "typeParam",
            name,
            name_span: span,
            span,
        }
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FunctionDecl {
    pub kind: &'static str,
    pub exported: bool,
    pub is_async: bool,
    pub name: String,
    pub name_span: Span,
    pub type_params: Vec<TypeParam>,
    pub params: Vec<Param>,
    pub return_type: Option<TypeExpr>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub needs: Vec<String>,
    pub body: Block,
    pub span: Span,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Param {
    pub kind: &'static str,
    pub name: String,
    pub name_span: Span,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pattern: Option<BindingPattern>,
    #[serde(rename = "type")]
    pub ty: TypeExpr,
    pub span: Span,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TypeAliasDecl {
    pub kind: &'static str,
    pub exported: bool,
    pub name: String,
    pub name_span: Span,
    pub type_params: Vec<TypeParam>,
    pub fields: Vec<FieldDecl>,
    pub span: Span,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FieldDecl {
    pub kind: &'static str,
    pub readonly: bool,
    pub optional: bool,
    pub name: String,
    pub name_span: Span,
    #[serde(rename = "type")]
    pub ty: TypeExpr,
    pub span: Span,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EnumDecl {
    pub kind: &'static str,
    pub exported: bool,
    pub name: String,
    pub name_span: Span,
    pub type_params: Vec<TypeParam>,
    pub variants: Vec<VariantDecl>,
    pub span: Span,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VariantDecl {
    pub kind: &'static str,
    pub name: String,
    pub name_span: Span,
    pub payload: Vec<TypeExpr>,
    pub span: Span,
}

#[derive(Clone, Debug, Serialize)]
#[serde(untagged)]
pub enum TypeExpr {
    Named(NamedTypeExpr),
    Array(ArrayTypeExpr),
    Function(FunctionTypeExpr),
}

impl TypeExpr {
    pub fn span(&self) -> Span {
        match self {
            TypeExpr::Named(t) => t.span,
            TypeExpr::Array(t) => t.span,
            TypeExpr::Function(t) => t.span,
        }
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NamedTypeExpr {
    pub kind: &'static str,
    pub name: String,
    pub type_args: Vec<TypeExpr>,
    pub span: Span,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArrayTypeExpr {
    pub kind: &'static str,
    pub element: Box<TypeExpr>,
    pub span: Span,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FunctionTypeExpr {
    pub kind: &'static str,
    pub params: Vec<TypeExpr>,
    pub return_type: Box<TypeExpr>,
    pub span: Span,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Block {
    pub kind: &'static str,
    pub statements: Vec<Stmt>,
    pub span: Span,
}

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum DeclKind {
    Let,
    Const,
}

impl DeclKind {
    pub fn text(self) -> &'static str {
        match self {
            DeclKind::Let => "let",
            DeclKind::Const => "const",
        }
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(untagged)]
pub enum Stmt {
    Var(VarDeclStmt),
    Return(ReturnStmt),
    If(IfStmt),
    While(WhileStmt),
    For(ForStmt),
    ForOf(ForOfStmt),
    Break(BreakStmt),
    Continue(ContinueStmt),
    Block(BlockStmt),
    Expr(ExprStmt),
    Defer(DeferStmt),
}

impl Stmt {
    pub fn span(&self) -> Span {
        match self {
            Stmt::Var(s) => s.span,
            Stmt::Return(s) => s.span,
            Stmt::If(s) => s.span,
            Stmt::While(s) => s.span,
            Stmt::For(s) => s.span,
            Stmt::ForOf(s) => s.span,
            Stmt::Break(s) => s.span,
            Stmt::Continue(s) => s.span,
            Stmt::Block(s) => s.span,
            Stmt::Expr(s) => s.span,
            Stmt::Defer(s) => s.span,
        }
    }

    #[allow(dead_code)]
    pub fn kind_name(&self) -> &'static str {
        match self {
            Stmt::Var(_) => "var",
            Stmt::Return(_) => "return",
            Stmt::If(_) => "if",
            Stmt::While(_) => "while",
            Stmt::For(_) => "for",
            Stmt::ForOf(_) => "forOf",
            Stmt::Break(_) => "break",
            Stmt::Continue(_) => "continue",
            Stmt::Block(_) => "blockStmt",
            Stmt::Expr(_) => "exprStmt",
            Stmt::Defer(_) => "defer",
        }
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(untagged)]
pub enum BindingPattern {
    Identifier(IdentifierBinding),
    Object(ObjectBindingPattern),
    Array(ArrayBindingPattern),
}

impl BindingPattern {
    pub fn span(&self) -> Span {
        match self {
            BindingPattern::Identifier(b) => b.span,
            BindingPattern::Object(b) => b.span,
            BindingPattern::Array(b) => b.span,
        }
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IdentifierBinding {
    pub kind: &'static str,
    pub name: String,
    pub span: Span,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ObjectBindingField {
    pub kind: &'static str,
    pub name: String,
    pub name_span: Span,
    pub pattern: BindingPattern,
    pub span: Span,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ObjectBindingPattern {
    pub kind: &'static str,
    pub fields: Vec<ObjectBindingField>,
    pub span: Span,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArrayBindingPattern {
    pub kind: &'static str,
    pub elements: Vec<BindingPattern>,
    pub span: Span,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VarDeclStmt {
    pub kind: &'static str,
    pub decl_kind: DeclKind,
    pub name: String,
    pub name_span: Span,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pattern: Option<BindingPattern>,
    pub type_annotation: Option<TypeExpr>,
    pub init: Expr,
    pub span: Span,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReturnStmt {
    pub kind: &'static str,
    pub value: Option<Expr>,
    pub span: Span,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IfStmt {
    pub kind: &'static str,
    pub condition: Expr,
    pub then_branch: Block,
    pub else_branch: Option<Box<ElseBranch>>,
    pub span: Span,
}

#[derive(Clone, Debug, Serialize)]
#[serde(untagged)]
pub enum ElseBranch {
    Block(Block),
    If(IfStmt),
}

impl ElseBranch {
    pub fn span(&self) -> Span {
        match self {
            ElseBranch::Block(block) => block.span,
            ElseBranch::If(if_stmt) => if_stmt.span,
        }
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WhileStmt {
    pub kind: &'static str,
    pub condition: Expr,
    pub body: Block,
    pub span: Span,
}

#[derive(Clone, Debug, Serialize)]
#[serde(untagged)]
pub enum ForInit {
    Var(VarDeclStmt),
    Expr(Expr),
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ForStmt {
    pub kind: &'static str,
    pub init: Option<Box<ForInit>>,
    pub condition: Option<Expr>,
    pub update: Option<Expr>,
    pub body: Block,
    pub span: Span,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ForOfStmt {
    pub kind: &'static str,
    pub decl_kind: DeclKind,
    pub name: String,
    pub name_span: Span,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pattern: Option<BindingPattern>,
    pub iterable: Expr,
    pub body: Block,
    pub span: Span,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BreakStmt {
    pub kind: &'static str,
    pub span: Span,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ContinueStmt {
    pub kind: &'static str,
    pub span: Span,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BlockStmt {
    pub kind: &'static str,
    pub block: Block,
    pub span: Span,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExprStmt {
    pub kind: &'static str,
    pub expr: Expr,
    pub span: Span,
}

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
pub enum UnaryOperator {
    #[serde(rename = "-")]
    Minus,
    #[serde(rename = "!")]
    Bang,
}

impl UnaryOperator {
    pub fn text(self) -> &'static str {
        match self {
            UnaryOperator::Minus => "-",
            UnaryOperator::Bang => "!",
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
pub enum UpdateOperator {
    #[serde(rename = "++")]
    PlusPlus,
    #[serde(rename = "--")]
    MinusMinus,
}

impl UpdateOperator {
    pub fn text(self) -> &'static str {
        match self {
            UpdateOperator::PlusPlus => "++",
            UpdateOperator::MinusMinus => "--",
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
pub enum BinaryOperator {
    #[serde(rename = "+")]
    Plus,
    #[serde(rename = "-")]
    Minus,
    #[serde(rename = "*")]
    Star,
    #[serde(rename = "/")]
    Slash,
    #[serde(rename = "%")]
    Percent,
    #[serde(rename = "===")]
    StrictEqual,
    #[serde(rename = "!==")]
    StrictNotEqual,
    #[serde(rename = "<")]
    Less,
    #[serde(rename = "<=")]
    LessEqual,
    #[serde(rename = ">")]
    Greater,
    #[serde(rename = ">=")]
    GreaterEqual,
    #[serde(rename = "&&")]
    And,
    #[serde(rename = "||")]
    Or,
    #[serde(rename = "??")]
    Coalesce,
}

impl BinaryOperator {
    pub fn text(self) -> &'static str {
        match self {
            BinaryOperator::Plus => "+",
            BinaryOperator::Minus => "-",
            BinaryOperator::Star => "*",
            BinaryOperator::Slash => "/",
            BinaryOperator::Percent => "%",
            BinaryOperator::StrictEqual => "===",
            BinaryOperator::StrictNotEqual => "!==",
            BinaryOperator::Less => "<",
            BinaryOperator::LessEqual => "<=",
            BinaryOperator::Greater => ">",
            BinaryOperator::GreaterEqual => ">=",
            BinaryOperator::And => "&&",
            BinaryOperator::Or => "||",
            BinaryOperator::Coalesce => "??",
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
pub enum AssignOperator {
    #[serde(rename = "=")]
    Equal,
    #[serde(rename = "+=")]
    PlusEqual,
    #[serde(rename = "-=")]
    MinusEqual,
    #[serde(rename = "*=")]
    StarEqual,
    #[serde(rename = "/=")]
    SlashEqual,
    #[serde(rename = "%=")]
    PercentEqual,
}

impl AssignOperator {
    pub fn text(self) -> &'static str {
        match self {
            AssignOperator::Equal => "=",
            AssignOperator::PlusEqual => "+=",
            AssignOperator::MinusEqual => "-=",
            AssignOperator::StarEqual => "*=",
            AssignOperator::SlashEqual => "/=",
            AssignOperator::PercentEqual => "%=",
        }
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(untagged)]
pub enum Expr {
    Number(NumberLiteral),
    String(StringLiteral),
    Boolean(BooleanLiteral),
    Identifier(IdentifierExpr),
    Array(ArrayLiteral),
    Object(ObjectLiteral),
    Unary(UnaryExpr),
    Update(UpdateExpr),
    Binary(BinaryExpr),
    Conditional(ConditionalExpr),
    Assign(AssignExpr),
    Call(CallExpr),
    Field(FieldAccessExpr),
    Index(IndexExpr),
    Match(MatchExpr),
    Arrow(ArrowExpr),
    Template(TemplateLiteral),
    Await(AwaitExpr),
    Try(TryExpr),
    Move(MoveExpr),
}

impl Expr {
    pub fn id(&self) -> usize {
        match self {
            Expr::Number(e) => e.id,
            Expr::String(e) => e.id,
            Expr::Boolean(e) => e.id,
            Expr::Identifier(e) => e.id,
            Expr::Array(e) => e.id,
            Expr::Object(e) => e.id,
            Expr::Unary(e) => e.id,
            Expr::Update(e) => e.id,
            Expr::Binary(e) => e.id,
            Expr::Conditional(e) => e.id,
            Expr::Assign(e) => e.id,
            Expr::Call(e) => e.id,
            Expr::Field(e) => e.id,
            Expr::Index(e) => e.id,
            Expr::Match(e) => e.id,
            Expr::Arrow(e) => e.id,
            Expr::Template(e) => e.id,
            Expr::Await(e) => e.id,
            Expr::Try(e) => e.id,
            Expr::Move(e) => e.id,
        }
    }

    pub fn span(&self) -> Span {
        match self {
            Expr::Number(e) => e.span,
            Expr::String(e) => e.span,
            Expr::Boolean(e) => e.span,
            Expr::Identifier(e) => e.span,
            Expr::Array(e) => e.span,
            Expr::Object(e) => e.span,
            Expr::Unary(e) => e.span,
            Expr::Update(e) => e.span,
            Expr::Binary(e) => e.span,
            Expr::Conditional(e) => e.span,
            Expr::Assign(e) => e.span,
            Expr::Call(e) => e.span,
            Expr::Field(e) => e.span,
            Expr::Index(e) => e.span,
            Expr::Match(e) => e.span,
            Expr::Arrow(e) => e.span,
            Expr::Template(e) => e.span,
            Expr::Await(e) => e.span,
            Expr::Try(e) => e.span,
            Expr::Move(e) => e.span,
        }
    }

    pub fn kind_name(&self) -> &'static str {
        match self {
            Expr::Number(_) => "number",
            Expr::String(_) => "string",
            Expr::Boolean(_) => "boolean",
            Expr::Identifier(_) => "identifier",
            Expr::Array(_) => "array",
            Expr::Object(_) => "object",
            Expr::Unary(_) => "unary",
            Expr::Update(_) => "update",
            Expr::Binary(_) => "binary",
            Expr::Conditional(_) => "conditional",
            Expr::Assign(_) => "assign",
            Expr::Call(_) => "call",
            Expr::Field(_) => "field",
            Expr::Index(_) => "index",
            Expr::Match(_) => "match",
            Expr::Arrow(_) => "arrow",
            Expr::Template(_) => "templateLiteral",
            Expr::Await(_) => "await",
            Expr::Try(_) => "try",
            Expr::Move(_) => "move",
        }
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AwaitExpr {
    #[serde(skip)]
    pub id: usize,
    pub kind: &'static str,
    pub expr: Box<Expr>,
    pub span: Span,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TemplateLiteral {
    #[serde(skip)]
    pub id: usize,
    pub kind: &'static str,
    pub quasis: Vec<String>,
    pub expressions: Vec<Expr>,
    pub span: Span,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NumberLiteral {
    #[serde(skip)]
    pub id: usize,
    pub kind: &'static str,
    pub value: f64,
    pub span: Span,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StringLiteral {
    #[serde(skip)]
    pub id: usize,
    pub kind: &'static str,
    pub value: String,
    pub span: Span,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BooleanLiteral {
    #[serde(skip)]
    pub id: usize,
    pub kind: &'static str,
    pub value: bool,
    pub span: Span,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IdentifierExpr {
    #[serde(skip)]
    pub id: usize,
    pub kind: &'static str,
    pub name: String,
    pub span: Span,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArrayLiteral {
    #[serde(skip)]
    pub id: usize,
    pub kind: &'static str,
    pub elements: Vec<Expr>,
    pub span: Span,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ObjectLiteralField {
    pub kind: &'static str,
    pub name: String,
    pub name_span: Span,
    pub value: Expr,
    pub span: Span,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ObjectLiteral {
    #[serde(skip)]
    pub id: usize,
    pub kind: &'static str,
    pub fields: Vec<ObjectLiteralField>,
    pub span: Span,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UnaryExpr {
    #[serde(skip)]
    pub id: usize,
    pub kind: &'static str,
    pub op: UnaryOperator,
    pub operand: Box<Expr>,
    pub op_span: Span,
    pub span: Span,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateExpr {
    #[serde(skip)]
    pub id: usize,
    pub kind: &'static str,
    pub op: UpdateOperator,
    pub prefix: bool,
    pub operand: Box<Expr>,
    pub op_span: Span,
    pub span: Span,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BinaryExpr {
    #[serde(skip)]
    pub id: usize,
    pub kind: &'static str,
    pub op: BinaryOperator,
    pub left: Box<Expr>,
    pub right: Box<Expr>,
    pub op_span: Span,
    pub span: Span,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConditionalExpr {
    #[serde(skip)]
    pub id: usize,
    pub kind: &'static str,
    pub condition: Box<Expr>,
    pub consequent: Box<Expr>,
    pub alternate: Box<Expr>,
    pub span: Span,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AssignExpr {
    #[serde(skip)]
    pub id: usize,
    pub kind: &'static str,
    pub op: AssignOperator,
    pub target: Box<Expr>,
    pub value: Box<Expr>,
    pub op_span: Span,
    pub span: Span,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CallExpr {
    #[serde(skip)]
    pub id: usize,
    pub kind: &'static str,
    pub callee: Box<Expr>,
    pub type_args: Vec<TypeExpr>,
    pub args: Vec<Expr>,
    pub span: Span,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FieldAccessExpr {
    #[serde(skip)]
    pub id: usize,
    pub kind: &'static str,
    pub object: Box<Expr>,
    pub field: String,
    pub field_span: Span,
    pub span: Span,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IndexExpr {
    #[serde(skip)]
    pub id: usize,
    pub kind: &'static str,
    pub object: Box<Expr>,
    pub index: Box<Expr>,
    pub span: Span,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MatchArm {
    pub kind: &'static str,
    pub pattern: Pattern,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub guard: Option<Expr>,
    pub body: Expr,
    pub span: Span,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MatchExpr {
    #[serde(skip)]
    pub id: usize,
    pub kind: &'static str,
    pub scrutinee: Box<Expr>,
    pub arms: Vec<MatchArm>,
    pub span: Span,
}

#[derive(Clone, Debug, Serialize)]
#[serde(untagged)]
pub enum Pattern {
    Wildcard(WildcardPattern),
    Binding(BindingPatternNode),
    Variant(VariantPattern),
    Object(ObjectPattern),
    Array(ArrayPattern),
    Boolean(BooleanPattern),
    Number(NumberPattern),
    String(StringPattern),
}

impl Pattern {
    pub fn span(&self) -> Span {
        match self {
            Pattern::Wildcard(p) => p.span,
            Pattern::Binding(p) => p.span,
            Pattern::Variant(p) => p.span,
            Pattern::Object(p) => p.span,
            Pattern::Array(p) => p.span,
            Pattern::Boolean(p) => p.span,
            Pattern::Number(p) => p.span,
            Pattern::String(p) => p.span,
        }
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BindingPatternNode {
    pub kind: &'static str,
    pub name: String,
    pub span: Span,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ObjectPatternField {
    pub kind: &'static str,
    pub name: String,
    pub name_span: Span,
    pub pattern: Pattern,
    pub span: Span,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ObjectPattern {
    pub kind: &'static str,
    pub fields: Vec<ObjectPatternField>,
    pub span: Span,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArrayPattern {
    pub kind: &'static str,
    pub elements: Vec<Pattern>,
    pub span: Span,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BooleanPattern {
    pub kind: &'static str,
    pub value: bool,
    pub span: Span,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NumberPattern {
    pub kind: &'static str,
    pub value: f64,
    pub span: Span,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StringPattern {
    pub kind: &'static str,
    pub value: String,
    pub span: Span,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WildcardPattern {
    pub kind: &'static str,
    pub span: Span,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PatternBinding {
    pub name: String,
    pub span: Span,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VariantPattern {
    pub kind: &'static str,
    pub enum_name: String,
    pub enum_name_span: Span,
    pub variant_name: String,
    pub variant_span: Span,
    pub bindings: Vec<PatternBinding>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub patterns: Option<Vec<Pattern>>,
    pub span: Span,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArrowExpr {
    #[serde(skip)]
    pub id: usize,
    pub kind: &'static str,
    pub params: Vec<Param>,
    pub return_type: TypeExpr,
    /// Expression bodies are desugared to a block containing one `return`.
    pub body: Block,
    pub expression_body: bool,
    pub span: Span,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TryExpr {
    #[serde(skip)]
    pub id: usize,
    pub kind: &'static str,
    pub expr: Box<Expr>,
    pub span: Span,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MoveExpr {
    #[serde(skip)]
    pub id: usize,
    pub kind: &'static str,
    pub expr: Box<Expr>,
    pub span: Span,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeferStmt {
    pub kind: &'static str,
    pub body: Block,
    pub span: Span,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RefinementDecl {
    pub kind: &'static str,
    pub name: String,
    pub name_span: Span,
    pub base_type: TypeExpr,
    pub predicate: Expr,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub exported: bool,
    pub span: Span,
}
