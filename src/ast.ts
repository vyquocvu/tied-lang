import type { Span } from './diagnostics.js';

export interface Node {
  readonly span: Span;
}

export interface Program extends Node {
  readonly kind: 'program';
  readonly imports: readonly ImportDecl[];
  readonly decls: readonly Decl[];
}

export interface ImportName extends Node {
  readonly kind: 'importName';
  readonly name: string;
  readonly nameSpan: Span;
  readonly alias: string | null;
  readonly aliasSpan: Span | null;
}

export interface ImportDecl extends Node {
  readonly kind: 'import';
  readonly names: readonly ImportName[];
  readonly source: string;
  readonly sourceSpan: Span;
}

export type Decl = FunctionDecl | TypeAliasDecl | EnumDecl;

export interface TypeParam extends Node {
  readonly kind: 'typeParam';
  readonly name: string;
  readonly nameSpan: Span;
}

export interface FunctionDecl extends Node {
  readonly kind: 'function';
  readonly isAsync?: boolean;
  readonly name: string;
  readonly nameSpan: Span;
  readonly typeParams: readonly TypeParam[];
  readonly params: readonly Param[];
  readonly returnType: TypeExpr | null;
  readonly body: Block;
}

export interface Param extends Node {
  readonly kind: 'param';
  readonly name: string;
  readonly nameSpan: Span;
  readonly type: TypeExpr;
}

export interface TypeAliasDecl extends Node {
  readonly kind: 'typeAlias';
  readonly name: string;
  readonly nameSpan: Span;
  readonly typeParams: readonly TypeParam[];
  readonly fields: readonly FieldDecl[];
}

export interface FieldDecl extends Node {
  readonly kind: 'field';
  readonly name: string;
  readonly nameSpan: Span;
  readonly type: TypeExpr;
}

export interface EnumDecl extends Node {
  readonly kind: 'enum';
  readonly name: string;
  readonly nameSpan: Span;
  readonly typeParams: readonly TypeParam[];
  readonly variants: readonly VariantDecl[];
}

export interface VariantDecl extends Node {
  readonly kind: 'variant';
  readonly name: string;
  readonly nameSpan: Span;
  readonly payload: readonly TypeExpr[];
}

export type TypeExpr = NamedTypeExpr | ArrayTypeExpr | FunctionTypeExpr;

export interface NamedTypeExpr extends Node {
  readonly kind: 'namedType';
  readonly name: string;
  readonly typeArgs: readonly TypeExpr[];
}

export interface ArrayTypeExpr extends Node {
  readonly kind: 'arrayType';
  readonly element: TypeExpr;
}

export interface FunctionTypeExpr extends Node {
  readonly kind: 'functionType';
  readonly params: readonly TypeExpr[];
  readonly returnType: TypeExpr;
}

export interface Block extends Node {
  readonly kind: 'block';
  readonly statements: readonly Stmt[];
}

export type DeclKind = 'let' | 'const';

export type Stmt =
  | VarDeclStmt
  | ReturnStmt
  | IfStmt
  | WhileStmt
  | ForStmt
  | ForOfStmt
  | BreakStmt
  | ContinueStmt
  | BlockStmt
  | ExprStmt
  | DeferStmt;

export interface VarDeclStmt extends Node {
  readonly kind: 'var';
  readonly declKind: DeclKind;
  readonly name: string;
  readonly nameSpan: Span;
  readonly typeAnnotation: TypeExpr | null;
  readonly init: Expr;
}

export interface ReturnStmt extends Node {
  readonly kind: 'return';
  readonly value: Expr | null;
}

export interface IfStmt extends Node {
  readonly kind: 'if';
  readonly condition: Expr;
  readonly thenBranch: Block;
  readonly elseBranch: Block | IfStmt | null;
}

export interface WhileStmt extends Node {
  readonly kind: 'while';
  readonly condition: Expr;
  readonly body: Block;
}

export interface ForStmt extends Node {
  readonly kind: 'for';
  readonly init: VarDeclStmt | Expr | null;
  readonly condition: Expr | null;
  readonly update: Expr | null;
  readonly body: Block;
}

export interface ForOfStmt extends Node {
  readonly kind: 'forOf';
  readonly declKind: DeclKind;
  readonly name: string;
  readonly nameSpan: Span;
  readonly iterable: Expr;
  readonly body: Block;
}

export interface BreakStmt extends Node {
  readonly kind: 'break';
}

export interface ContinueStmt extends Node {
  readonly kind: 'continue';
}

export interface BlockStmt extends Node {
  readonly kind: 'blockStmt';
  readonly block: Block;
}

export interface ExprStmt extends Node {
  readonly kind: 'exprStmt';
  readonly expr: Expr;
}

export type UnaryOperator = '-' | '!';
export type UpdateOperator = '++' | '--';

export type BinaryOperator =
  | '+'
  | '-'
  | '*'
  | '/'
  | '%'
  | '==='
  | '!=='
  | '<'
  | '<='
  | '>'
  | '>='
  | '&&'
  | '||'
  | '??';

export type AssignOperator = '=' | '+=' | '-=' | '*=' | '/=' | '%=';

export type Expr =
  | NumberLiteral
  | StringLiteral
  | BooleanLiteral
  | IdentifierExpr
  | ArrayLiteral
  | ObjectLiteral
  | UnaryExpr
  | UpdateExpr
  | BinaryExpr
  | ConditionalExpr
  | AssignExpr
  | CallExpr
  | FieldAccessExpr
  | IndexExpr
  | ArrowExpr
  | MatchExpr;

export interface NumberLiteral extends Node {
  readonly kind: 'number';
  readonly value: number;
}

export interface StringLiteral extends Node {
  readonly kind: 'string';
  readonly value: string;
}

export interface BooleanLiteral extends Node {
  readonly kind: 'boolean';
  readonly value: boolean;
}

export interface IdentifierExpr extends Node {
  readonly kind: 'identifier';
  readonly name: string;
}

export interface ArrayLiteral extends Node {
  readonly kind: 'array';
  readonly elements: readonly Expr[];
}

export interface ObjectLiteralField extends Node {
  readonly kind: 'field';
  readonly name: string;
  readonly nameSpan: Span;
  readonly value: Expr;
}

export interface ObjectLiteral extends Node {
  readonly kind: 'object';
  readonly fields: readonly ObjectLiteralField[];
}

export interface UnaryExpr extends Node {
  readonly kind: 'unary';
  readonly op: UnaryOperator;
  readonly operand: Expr;
  readonly opSpan: Span;
}

export interface UpdateExpr extends Node {
  readonly kind: 'update';
  readonly op: UpdateOperator;
  readonly prefix: boolean;
  readonly operand: Expr;
  readonly opSpan: Span;
}

export interface BinaryExpr extends Node {
  readonly kind: 'binary';
  readonly op: BinaryOperator;
  readonly left: Expr;
  readonly right: Expr;
  readonly opSpan: Span;
}

export interface ConditionalExpr extends Node {
  readonly kind: 'conditional';
  readonly condition: Expr;
  readonly consequent: Expr;
  readonly alternate: Expr;
}

export interface AssignExpr extends Node {
  readonly kind: 'assign';
  readonly op: AssignOperator;
  readonly target: Expr;
  readonly value: Expr;
  readonly opSpan: Span;
}

export interface CallExpr extends Node {
  readonly kind: 'call';
  readonly callee: Expr;
  readonly typeArgs: readonly TypeExpr[];
  readonly args: readonly Expr[];
}

export interface FieldAccessExpr extends Node {
  readonly kind: 'field';
  readonly object: Expr;
  readonly field: string;
  readonly fieldSpan: Span;
}

export interface ArrowExpr extends Node {
  readonly kind: 'arrow';
  readonly params: readonly Param[];
  readonly returnType: TypeExpr;
  /** Expression bodies are desugared to a block containing a single `return`. */
  readonly body: Block;
  readonly expressionBody: boolean;
}

export interface IndexExpr extends Node {
  readonly kind: 'index';
  readonly object: Expr;
  readonly index: Expr;
}

export interface MatchArm extends Node {
  readonly kind: 'matchArm';
  readonly pattern: Pattern;
  readonly body: Expr;
}

export interface MatchExpr extends Node {
  readonly kind: 'match';
  readonly scrutinee: Expr;
  readonly arms: readonly MatchArm[];
}

export type Pattern = WildcardPattern | VariantPattern;

export interface WildcardPattern extends Node {
  readonly kind: 'wildcardPattern';
}

export interface PatternBinding extends Node {
  readonly name: string;
}

export interface VariantPattern extends Node {
  readonly kind: 'variantPattern';
  readonly enumName: string;
  readonly enumNameSpan: Span;
  readonly variantName: string;
  readonly variantSpan: Span;
  readonly bindings: readonly PatternBinding[];
}

export interface TryExpr extends Node {
  readonly kind: 'try';
  readonly expr: Expr;
}

export interface MoveExpr extends Node {
  readonly kind: 'move';
  readonly expr: Expr;
}

export interface DeferStmt extends Node {
  readonly kind: 'defer';
  readonly body: Block;
}

export interface RefinementDecl extends Node {
  readonly kind: 'refinement';
  readonly name: string;
  readonly nameSpan: Span;
  readonly baseType: TypeExpr;
  readonly predicate: Expr;
  readonly exported?: boolean;
}
