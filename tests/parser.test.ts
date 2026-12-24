import { describe, expect, it } from 'vitest';
import type {
  AssignExpr,
  BinaryExpr,
  Block,
  EnumVariantExpr,
  FieldAccessExpr,
  ForEachExpr,
  ForRangeExpr,
  FunctionDecl,
  IfExpr,
  MatchExpr,
  Program,
  StructLiteral,
  TypeExpr,
} from '../src/ast.js';
import type { Diagnostic } from '../src/diagnostics.js';
import { lex } from '../src/lexer.js';
import { ParseError, parse } from '../src/parser.js';

function parseOk(source: string): Program {
  const lexed = lex(source);
  expect(lexed.diagnostics).toEqual([]);
  return parse(lexed.tokens);
}

function parseError(source: string): Diagnostic {
  const lexed = lex(source);
  expect(lexed.diagnostics).toEqual([]);
  try {
    parse(lexed.tokens);
  } catch (error) {
    if (error instanceof ParseError) {
      return error.diagnostic;
    }
    throw error;
  }
  throw new Error('Expected parsing to fail, but it succeeded.');
}

function mainBlock(program: Program): Block {
  const decl = program.decls.find((item) => item.kind === 'fn' && item.name === 'main');
  if (decl === undefined || decl.kind !== 'fn') {
    throw new Error('Expected a main function.');
  }
  return decl.body;
}

function asFunction(decl: Program['decls'][number] | undefined): FunctionDecl {
  if (decl === undefined || decl.kind !== 'fn') {
    throw new Error('Expected a function declaration.');
  }
  return decl;
}

describe('parser', () => {
  it('parses operator precedence and unary operators', () => {
    const program = parseOk(`
      fn main() {
        let a = 1 + 2 * 3;
        let b = (1 + 2) * 3;
        let c = 1 + 2 < 3 && 4 == 4 || false;
        let d = -1 + !true;
        let e = a = b = 2;
      }
    `);
    const statements = mainBlock(program).statements;
    expect(statements).toHaveLength(5);

    const first = statements[0];
    expect(first?.kind).toBe('let');
    if (first?.kind !== 'let') throw new Error('unreachable');
    expect(first.init.kind).toBe('binary');
    const a = first.init as BinaryExpr;
    expect(a.op).toBe('+');
    expect(a.left).toMatchObject({ kind: 'number', value: 1 });
    expect(a.right).toMatchObject({ kind: 'binary', op: '*', right: { kind: 'number', value: 3 } });

    const second = statements[1];
    if (second?.kind !== 'let') throw new Error('unreachable');
    const b = second.init as BinaryExpr;
    expect(b.op).toBe('*');
    expect(b.left).toMatchObject({ kind: 'binary', op: '+' });
    expect(b.right).toMatchObject({ kind: 'number', value: 3 });

    const third = statements[2];
    if (third?.kind !== 'let') throw new Error('unreachable');
    const c = third.init as BinaryExpr;
    expect(c.op).toBe('||');
    expect(c.right).toMatchObject({ kind: 'boolean', value: false });
    const and = c.left as BinaryExpr;
    expect(and.op).toBe('&&');
    const less = and.left as BinaryExpr;
    expect(less.op).toBe('<');
    expect(less.left).toMatchObject({ kind: 'binary', op: '+' });
    expect(and.right).toMatchObject({ kind: 'binary', op: '==' });

    const fourth = statements[3];
    if (fourth?.kind !== 'let') throw new Error('unreachable');
    const d = fourth.init as BinaryExpr;
    expect(d.op).toBe('+');
    expect(d.left).toMatchObject({ kind: 'unary', op: '-' });
    expect(d.right).toMatchObject({ kind: 'unary', op: '!' });

    const fifth = statements[4];
    if (fifth?.kind !== 'let') throw new Error('unreachable');
    const e = fifth.init as AssignExpr;
    expect(e.kind).toBe('assign');
    expect(e.op).toBe('=');
    expect(e.target).toMatchObject({ kind: 'identifier', name: 'a' });
    const nested = e.value as AssignExpr;
    expect(nested.kind).toBe('assign');
    expect(nested.target).toMatchObject({ kind: 'identifier', name: 'b' });
  });

  it('parses unary chains and postfix chains', () => {
    const program = parseOk(`
      fn main() {
        let x = --1;
        let y = get(1, 2).field[0].other;
      }
    `);
    const statements = mainBlock(program).statements;
    const first = statements[0];
    if (first?.kind !== 'let') throw new Error('unreachable');
    expect(first.init).toMatchObject({
      kind: 'unary',
      op: '-',
      operand: { kind: 'unary', op: '-' },
    });
    const second = statements[1];
    if (second?.kind !== 'let') throw new Error('unreachable');
    const field = second.init as FieldAccessExpr;
    expect(field.kind).toBe('field');
    expect(field.field).toBe('other');
    const index = field.object;
    expect(index.kind).toBe('index');
    const innerField = index.kind === 'index' ? index.object : undefined;
    expect(innerField?.kind).toBe('field');
    expect(innerField?.kind === 'field' ? innerField.field : undefined).toBe('field');
  });

  it('handles struct literals and the condition ambiguity', () => {
    const program = parseOk(`
      struct Point { x: number, y: number }
      fn main() {
        let flag = true;
        if flag {
          let p = Point { x: 1, y: 2 };
          print(p.x);
        }
        if (Point { x: 1, y: 2 }.x > 0) {
          print("ok");
        }
        let empty = Point { x: 1, y: 2, };
        while flag {
          break;
        }
      }
    `);
    const statements = mainBlock(program).statements;
    expect(statements).toHaveLength(4);

    const ifStmt = statements[1];
    if (ifStmt?.kind !== 'exprStmt' || ifStmt.expr.kind !== 'if') throw new Error('unreachable');
    const ifExpr: IfExpr = ifStmt.expr;
    expect(ifExpr.condition).toMatchObject({ kind: 'identifier', name: 'flag' });
    expect(ifExpr.elseBranch).toBeNull();
    const innerLet = ifExpr.thenBranch.statements[0];
    if (innerLet?.kind !== 'let') throw new Error('unreachable');
    expect(innerLet.init.kind).toBe('structLiteral');
    const literal = innerLet.init as StructLiteral;
    expect(literal.name).toBe('Point');
    expect(literal.fields.map((field) => field.name)).toEqual(['x', 'y']);

    const parenthesized = statements[2];
    if (parenthesized?.kind !== 'exprStmt' || parenthesized.expr.kind !== 'if') {
      throw new Error('unreachable');
    }
    const condition = parenthesized.expr.condition as BinaryExpr;
    expect(condition.op).toBe('>');
    const accessed = condition.left as FieldAccessExpr;
    expect(accessed.kind).toBe('field');
    expect(accessed.field).toBe('x');
    expect(accessed.object.kind).toBe('structLiteral');
    expect((accessed.object as StructLiteral).fields).toHaveLength(2);

    const trailing = statements[3];
    if (trailing?.kind !== 'let') throw new Error('unreachable');
    expect(trailing.init.kind).toBe('structLiteral');
  });

  it('parses if / else-if / else chains with blocks', () => {
    const program = parseOk(`
      fn main() {
        if a {
          print(1);
        } else if b {
          print(2);
        } else {
          print(3);
        }
        print("done");
      }
    `);
    const stmt = mainBlock(program).statements[0];
    if (stmt?.kind !== 'exprStmt' || stmt.expr.kind !== 'if') throw new Error('unreachable');
    const outer: IfExpr = stmt.expr;
    expect(outer.condition).toMatchObject({ kind: 'identifier', name: 'a' });
    const middle = outer.elseBranch;
    if (middle?.kind !== 'if') throw new Error('unreachable');
    expect(middle.condition).toMatchObject({ kind: 'identifier', name: 'b' });
    expect(middle.elseBranch?.kind).toBe('block');
  });

  it('parses both numeric ranges and array for-each loops', () => {
    const program = parseOk(`
      fn main() {
        for i in 0..3 { }
        for i in 0..=3 { }
        for x in items { }
        for x in (if flag { left } else { right }) { }
        print("done");
      }
    `);
    const statements = mainBlock(program).statements;
    expect(statements.map((statement) => statement.kind)).toEqual([
      'exprStmt',
      'exprStmt',
      'exprStmt',
      'exprStmt',
      'exprStmt',
    ]);

    const range = statements[0];
    if (range?.kind !== 'exprStmt' || range.expr.kind !== 'forRange') throw new Error('unreachable');
    const exclusive: ForRangeExpr = range.expr;
    expect(exclusive.inclusive).toBe(false);
    expect(exclusive.start).toMatchObject({ kind: 'number', value: 0 });
    expect(exclusive.end).toMatchObject({ kind: 'number', value: 3 });

    const inclusiveStmt = statements[1];
    if (inclusiveStmt?.kind !== 'exprStmt' || inclusiveStmt.expr.kind !== 'forRange') {
      throw new Error('unreachable');
    }
    expect(inclusiveStmt.expr.inclusive).toBe(true);

    const each = statements[2];
    if (each?.kind !== 'exprStmt' || each.expr.kind !== 'forEach') throw new Error('unreachable');
    const eachExpr: ForEachExpr = each.expr;
    expect(eachExpr.binding).toBe('x');
    expect(eachExpr.iterable).toMatchObject({ kind: 'identifier', name: 'items' });

    const computed = statements[3];
    if (computed?.kind !== 'exprStmt' || computed.expr.kind !== 'forEach') {
      throw new Error('unreachable');
    }
    expect(computed.expr.iterable.kind).toBe('if');
  });

  it('parses match expressions, payload bindings, wildcards, and optional commas after block arms', () => {
    const program = parseOk(`
      enum Token { Number(number), Word(string), Plus }
      fn describe(t: Token) -> string {
        match t {
          Token::Number(value) => "n",
          Token::Word(_) => { return "w"; }
          Token::Plus => "+",
        }
      }
      fn fallback(t: Token) -> number {
        match t {
          Token::Plus => 1,
          _ => 0,
        }
      }
    `);
    const describe = asFunction(program.decls[1]);
    const body = describe.body;
    expect(body.tail?.kind).toBe('match');
    const match = body.tail as MatchExpr;
    expect(match.scrutinee).toMatchObject({ kind: 'identifier', name: 't' });
    expect(match.arms).toHaveLength(3);
    expect(match.arms[0]?.pattern).toMatchObject({
      kind: 'variantPattern',
      enumName: 'Token',
      variantName: 'Number',
      bindings: [{ name: 'value' }],
    });
    expect(match.arms[1]?.pattern).toMatchObject({
      kind: 'variantPattern',
      variantName: 'Word',
      bindings: [{ name: '_' }],
    });
    expect(match.arms[1]?.body.kind).toBe('block');
    expect(match.arms[2]?.pattern).toMatchObject({ kind: 'variantPattern', variantName: 'Plus' });

    const fallback = asFunction(program.decls[2]);
    const fallbackMatch = fallback.body.tail as MatchExpr;
    expect(fallbackMatch.arms[1]?.pattern.kind).toBe('wildcardPattern');
  });

  it('parses enum constructions with and without payloads, and accepts empty argument parens for later checking', () => {
    const program = parseOk(`
      enum Color { Red, Rgb(number, number, number) }
      fn main() {
        let a = Color::Red;
        let b = Color::Rgb(1, 2, 3);
        let c = Color::Red();
        let d = Color::Rgb();
      }
    `);
    const statements = mainBlock(program).statements;
    const nodes = statements.map((statement) => {
      if (statement.kind !== 'let') throw new Error('unreachable');
      return statement.init as EnumVariantExpr;
    });
    expect(nodes[0]).toMatchObject({ kind: 'enumVariant', enumName: 'Color', variantName: 'Red', hasParens: false });
    expect(nodes[0]?.args).toEqual([]);
    expect(nodes[1]).toMatchObject({ kind: 'enumVariant', variantName: 'Rgb', hasParens: true });
    expect(nodes[1]?.args).toHaveLength(3);
    expect(nodes[2]?.hasParens).toBe(true);
    expect(nodes[3]?.args).toEqual([]);
  });

  it('parses array types and nested array types', () => {
    const program = parseOk(`
      struct Grid { cells: number[][], }
      fn make() -> string[] { return []; }
      fn main() {
        let xs: number[] = [];
      }
    `);
    const struct = program.decls[0];
    if (struct?.kind !== 'struct') throw new Error('unreachable');
    const cells = struct.fields[0]?.type as TypeExpr;
    expect(cells.kind).toBe('arrayType');
    if (cells.kind !== 'arrayType') throw new Error('unreachable');
    expect(cells.element.kind).toBe('arrayType');
    if (cells.element.kind === 'arrayType') {
      expect(cells.element.element).toMatchObject({ kind: 'namedType', name: 'number' });
    }

    const make = asFunction(program.decls[1]);
    expect(make.returnType).toMatchObject({
      kind: 'arrayType',
      element: { kind: 'namedType', name: 'string' },
    });
  });

  it('allows trailing commas in parameter, field, variant, argument, element, and literal lists', () => {
    const program = parseOk(`
      enum E { A(number,), B, }
      struct S { x: number, y: number, }
      fn f(a: number, b: number,) -> number { return a + b; }
      fn main() {
        let e: E = E::A(1,);
        let s = S { x: f(1, 2,), y: 3, };
        let arr = [1, 2, 3,];
        print(arr[0],);
      }
    `);
    expect(program.decls).toHaveLength(4);
  });

  it('distinguishes tail expressions from statements and allows semicolon-free block-like statements', () => {
    const program = parseOk(`
      fn value() -> number { 1 }
      fn sideEffect() {
        if true { 1 } else { 2 }
        print("done");
      }
      fn emptyBlock() {}
    `);
    const value = asFunction(program.decls[0]);
    expect(value.body.statements).toEqual([]);
    expect(value.body.tail).toMatchObject({ kind: 'number', value: 1 });

    const sideEffect = asFunction(program.decls[1]);
    expect(sideEffect.body.statements).toHaveLength(2);
    expect(sideEffect.body.tail).toBeNull();

    const empty = asFunction(program.decls[2]);
    expect(empty.body.statements).toEqual([]);
    expect(empty.body.tail).toBeNull();
  });

  it('allows a block-like expression as a tail value or a discarded statement', () => {
    const program = parseOk(`
      fn a() -> number { if true { 1 } else { 2 } }
      fn b() -> number { { let x = 1; x + 1 } }
      fn c() { { 1; } print("x"); }
    `);
    expect(asFunction(program.decls[0]).body.tail?.kind).toBe('if');
    expect(asFunction(program.decls[1]).body.tail?.kind).toBe('block');
    const c = asFunction(program.decls[2]);
    expect(c.body.tail).toBeNull();
    expect(c.body.statements).toHaveLength(2);
    const exprStmt = c.body.statements[0];
    expect(exprStmt?.kind).toBe('exprStmt');
    if (exprStmt?.kind === 'exprStmt') {
      expect(exprStmt.expr.kind).toBe('block');
    }
  });

  it.each([
    ['reserved JavaScript word', 'fn main() { let class = 1; }', 'E0101'],
    ['console binding', 'fn main() { let console = 1; }', 'E0101'],
    ['globalThis binding', 'fn main() { let globalThis = 1; }', 'E0101'],
    ['compiler-prefixed name', 'fn main() { let __tied_0 = 1; }', 'E0101'],
    ['prototype-polluting field name', 'struct A { __proto__: number }', 'E0101'],
    ['reserved type name', 'struct default { x: number }', 'E0101'],
    ['reserved function name', 'fn delete() {}', 'E0101'],
  ])('rejects %s with E0101', (_label, source, code) => {
    expect(parseError(source).code).toBe(code);
  });

  it.each([
    ['bare underscore binding', 'fn main() { let _ = 1; }', /cannot be used as variable name/],
    ['wildcard used as expression', 'fn main() { let x = _; }', /wildcard pattern/],
    ['missing semicolon', 'fn main() { let x = 1 }', /expected `;`/],
    ['missing initializer', 'fn main() { let x = ; }', /expected an expression/],
    ['top-level statement', 'let x = 1;', /top-level declaration/],
    ['empty match', 'fn main() { match 1 {} }', /at least one arm/],
    ['unit variant with parens in declaration', 'enum E { A(), B }', /unit variants are written without/],
    ['empty payload in pattern', 'fn f(e: E) { match e { E::A() => 1 } }', /matched without/],
    ['empty argument after a comma', 'fn main() { f(,); }', /expected an expression/],
    ['missing comma between match arms', 'fn f(t: T) { match t { T::A => 1 T::B => 2 } }', /expected `,` or `}`/],
    ['for loop missing body', 'fn main() { for i in 0..3 }', /expected `\{`/],
    ['double comma in argument list', 'fn main() { f(1,,); }', /expected an expression/],
  ])('reports syntax errors: %s', (_label, source, pattern) => {
    const diagnostic = parseError(source);
    expect(diagnostic.code).toBe('E0100');
    expect(diagnostic.message).toMatch(pattern);
  });

  it('accepts a zero-argument call and a trailing comma in a call', () => {
    const program = parseOk('fn main() { f(); g(1, 2,); }');
    const statements = mainBlock(program).statements;
    expect(statements).toHaveLength(2);
    const first = statements[0];
    if (first?.kind !== 'exprStmt') throw new Error('unreachable');
    const call = first.expr;
    expect(call.kind).toBe('call');
    if (call.kind === 'call') {
      expect(call.args).toEqual([]);
    }
  });

  it('parses an empty program (semantic checking reports the missing main)', () => {
    const program = parseOk('');
    expect(program.decls).toEqual([]);
    expect(program.span).toEqual({ start: 0, end: 0 });
  });
});
