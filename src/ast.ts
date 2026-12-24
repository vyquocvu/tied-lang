import type { Span } from './diagnostics.js';

export interface Node {
  readonly span: Span;
}

export interface Program extends Node {
  readonly kind: 'program';
  readonly decls: readonly Decl[];
}

export type Decl = FunctionDecl | StructDecl | EnumDecl;

export interface FunctionDecl extends Node {
  readonly kind: 'fn';
  readonly name: string;
  readonly nameSpan: Span;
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

export interface StructDecl extends Node {
  readonly kind: 'struct';
  readonly name: string;
  readonly nameSpan: Span;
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
  readonly variants: readonly VariantDecl[];
}

export interface VariantDecl extends Node {
  readonly kind: 'variant';
  readonly name: string;
  readonly nameSpan: Span;
  readonly payload: readonly TypeExpr[];
}

export type TypeExpr = NamedTypeExpr | ArrayTypeExpr;

export interface NamedTypeExpr extends Node {
  readonly kind: 'namedType';
  readonly name: string;
}

export interface ArrayTypeExpr extends Node {
  readonly kind: 'arrayType';
  readonly element: TypeExpr;
}

export interface Block extends Node {
  readonly kind: 'block';
  readonly statements: readonly Stmt[];
  readonly tail: Expr | null;
}

export type Stmt = LetStmt | ReturnStmt | BreakStmt | ContinueStmt | ExprStmt;

export interface LetStmt extends Node {
  readonly kind: 'let';
  readonly name: string;
  readonly nameSpan: Span;
  readonly mutable: boolean;
  readonly typeAnnotation: TypeExpr | null;
  readonly init: Expr;
}

export interface ReturnStmt extends Node {
  readonly kind: 'return';
  readonly value: Expr | null;
}

export interface BreakStmt extends Node {
  readonly kind: 'break';
}

export interface ContinueStmt extends Node {
  readonly kind: 'continue';
}

export interface ExprStmt extends Node {
  readonly kind: 'exprStmt';
  readonly expr: Expr;
}

export type UnaryOperator = '-' | '!';

export type BinaryOperator =
  | '+'
  | '-'
  | '*'
  | '/'
  | '%'
  | '=='
  | '!='
  | '<'
  | '<='
  | '>'
  | '>='
  | '&&'
  | '||';

export type AssignOperator = '=' | '+=' | '-=' | '*=' | '/=' | '%=';

export type Expr =
  | NumberLiteral
  | StringLiteral
  | BooleanLiteral
  | IdentifierExpr
  | ArrayLiteral
  | StructLiteral
  | EnumVariantExpr
  | UnaryExpr
  | BinaryExpr
  | AssignExpr
  | CallExpr
  | FieldAccessExpr
  | IndexExpr
  | IfExpr
  | WhileExpr
  | ForRangeExpr
  | ForEachExpr
  | MatchExpr
  | BlockExpr;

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

export interface StructLiteralField extends Node {
  readonly kind: 'field';
  readonly name: string;
  readonly nameSpan: Span;
  readonly value: Expr;
}

export interface StructLiteral extends Node {
  readonly kind: 'structLiteral';
  readonly name: string;
  readonly nameSpan: Span;
  readonly fields: readonly StructLiteralField[];
}

export interface EnumVariantExpr extends Node {
  readonly kind: 'enumVariant';
  readonly enumName: string;
  readonly enumNameSpan: Span;
  readonly variantName: string;
  readonly variantSpan: Span;
  readonly args: readonly Expr[];
  readonly hasParens: boolean;
}

export interface UnaryExpr extends Node {
  readonly kind: 'unary';
  readonly op: UnaryOperator;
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
  readonly args: readonly Expr[];
}

export interface FieldAccessExpr extends Node {
  readonly kind: 'field';
  readonly object: Expr;
  readonly field: string;
  readonly fieldSpan: Span;
}

export interface IndexExpr extends Node {
  readonly kind: 'index';
  readonly object: Expr;
  readonly index: Expr;
}

export interface IfExpr extends Node {
  readonly kind: 'if';
  readonly condition: Expr;
  readonly thenBranch: Block;
  readonly elseBranch: Block | IfExpr | null;
}

export interface WhileExpr extends Node {
  readonly kind: 'while';
  readonly condition: Expr;
  readonly body: Block;
}

export interface ForRangeExpr extends Node {
  readonly kind: 'forRange';
  readonly binding: string;
  readonly bindingSpan: Span;
  readonly start: Expr;
  readonly end: Expr;
  readonly inclusive: boolean;
  readonly body: Block;
}

export interface ForEachExpr extends Node {
  readonly kind: 'forEach';
  readonly binding: string;
  readonly bindingSpan: Span;
  readonly iterable: Expr;
  readonly body: Block;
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

export interface BlockExpr extends Node {
  readonly kind: 'block';
  readonly block: Block;
}
