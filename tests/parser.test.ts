import { describe, expect, it } from 'vitest';
import type {
  AssignExpr,
  BinaryExpr,
  Block,
  CallExpr,
  ConditionalExpr,
  FieldAccessExpr,
  ForOfStmt,
  ForStmt,
  FunctionDecl,
  IfStmt,
  MatchExpr,
  ObjectLiteral,
  Program,
  TypeAliasDecl,
  TypeExpr,
  UpdateExpr,
  VarDeclStmt,
  WhileStmt,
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

function functionNamed(program: Program, name: string): FunctionDecl {
  const found = program.decls.find(
    (decl): decl is FunctionDecl => decl.kind === 'function' && decl.name === name,
  );
  if (found === undefined) {
    throw new Error(`Expected a function named ${name}.`);
  }
  return found;
}

function mainBlock(program: Program): Block {
  return functionNamed(program, 'main').body;
}

function varDecl(stmt: Block['statements'][number] | undefined): VarDeclStmt {
  if (stmt === undefined || stmt.kind !== 'var') {
    throw new Error('Expected a variable declaration.');
  }
  return stmt;
}

describe('parser: declarations and types', () => {
  it('parses JavaScript-style functions, type aliases, and enums', () => {
    const program = parseOk(`
      type Point = { x: number, y: number, };
      enum Color { Red, Rgb(number, number, number), }
      function add(a: number, b: number): number { return a + b; }
      function greet(name: string) { console.log(name); }
      function labels(): string[] { return []; }
      function points(p: Point): Point[] { return [p]; }
    `);

    const alias = program.decls[0] as TypeAliasDecl;
    expect(alias.kind).toBe('typeAlias');
    expect(alias.name).toBe('Point');
    expect(alias.fields.map((field) => field.name)).toEqual(['x', 'y']);
    expect(alias.fields[0]?.type).toMatchObject({ kind: 'namedType', name: 'number' });

    const enumDecl = program.decls[1];
    expect(enumDecl?.kind).toBe('enum');
    if (enumDecl?.kind === 'enum') {
      expect(enumDecl.name).toBe('Color');
      expect(enumDecl.variants.map((variant) => variant.name)).toEqual(['Red', 'Rgb']);
      expect(enumDecl.variants[0]?.payload).toEqual([]);
      expect(enumDecl.variants[1]?.payload).toHaveLength(3);
    }

    const add = functionNamed(program, 'add');
    expect(add.params.map((param) => [param.name, param.type])).toEqual([
      ['a', { kind: 'namedType', name: 'number', typeArgs: [], span: add.params[0]!.type.span }],
      ['b', { kind: 'namedType', name: 'number', typeArgs: [], span: add.params[1]!.type.span }],
    ]);
    expect(add.returnType).toMatchObject({ kind: 'namedType', name: 'number' });
    expect(add.body.statements[0]?.kind).toBe('return');

    const greet = functionNamed(program, 'greet');
    expect(greet.returnType).toBeNull();

    const labels = functionNamed(program, 'labels');
    expect(labels.returnType).toMatchObject({
      kind: 'arrayType',
      element: { kind: 'namedType', name: 'string' },
    });
    const points = functionNamed(program, 'points');
    const returnType = points.returnType as TypeExpr | null;
    expect(returnType?.kind).toBe('arrayType');
    if (returnType?.kind === 'arrayType') {
      expect(returnType.element).toMatchObject({ kind: 'namedType', name: 'Point' });
    }
  });

  it('rejects Rust-style declarations', () => {
    expect(parseError('fn main() {}').message).toMatch(/top-level declaration/);
    expect(parseError('struct Point { x: number }').message).toMatch(/top-level declaration/);
    expect(parseError('function main(): void { let mut x = 1; }').message).toMatch(/expected `=`/);
  });

  it('parses generic declarations, nested type arguments, and explicit call type arguments', () => {
    const program = parseOk(`
      type Pair<A, B> = { first: A, second: B };
      enum Option<T> { Some(T), None }
      function identity<T>(value: T): T { return value; }
      function wrap<T>(value: T): Option<T> {
        return Option.Some<T>(value);
      }
      function empty(): Option<number> {
        return Option.None;
      }
      function main(): void {
        const pair: Pair<Option<number>, string[]> = {
          first: Option.Some(1),
          second: ["a"],
        };
        const same = identity<number>(pair.first);
        console.log(same);
      }
    `);

    const pair = program.decls[0] as TypeAliasDecl;
    expect(pair.kind).toBe('typeAlias');
    expect(pair.typeParams.map((param) => param.name)).toEqual(['A', 'B']);
    expect(pair.fields[0]?.type).toMatchObject({ kind: 'namedType', name: 'A', typeArgs: [] });

    const option = program.decls[1];
    expect(option?.kind).toBe('enum');
    if (option?.kind === 'enum') {
      expect(option.typeParams.map((param) => param.name)).toEqual(['T']);
      expect(option.variants[0]?.payload[0]).toMatchObject({ kind: 'namedType', name: 'T' });
    }

    const identity = functionNamed(program, 'identity');
    expect(identity.typeParams.map((param) => param.name)).toEqual(['T']);

    const wrap = functionNamed(program, 'wrap');
    const wrapReturn = wrap.returnType as TypeExpr | null;
    expect(wrapReturn).toMatchObject({
      kind: 'namedType',
      name: 'Option',
      typeArgs: [{ kind: 'namedType', name: 'T' }],
    });
    const wrapReturnStmt = wrap.body.statements[0];
    if (wrapReturnStmt?.kind !== 'return' || wrapReturnStmt.value?.kind !== 'call') {
      throw new Error('Expected explicit call type arguments.');
    }
    expect(wrapReturnStmt.value.typeArgs).toMatchObject([
      { kind: 'namedType', name: 'T', typeArgs: [] },
    ]);

    const empty = functionNamed(program, 'empty');
    expect(empty.returnType).toMatchObject({
      kind: 'namedType',
      name: 'Option',
      typeArgs: [{ kind: 'namedType', name: 'number' }],
    });

    const main = mainBlock(program);
    const pairInit = varDecl(main.statements[0]);
    expect(pairInit.typeAnnotation).toMatchObject({
      kind: 'namedType',
      name: 'Pair',
      typeArgs: [
        {
          kind: 'namedType',
          name: 'Option',
          typeArgs: [{ kind: 'namedType', name: 'number', typeArgs: [] }],
        },
        { kind: 'arrayType', element: { kind: 'namedType', name: 'string' } },
      ],
    });
    const same = varDecl(main.statements[1]).init as CallExpr;
    expect(same).toMatchObject({
      kind: 'call',
      typeArgs: [{ kind: 'namedType', name: 'number', typeArgs: [] }],
    });
  });

  it('rejects empty generic parameter and argument lists', () => {
    expect(parseError('function f<>(): void {}').message).toMatch(/type parameter list cannot be empty/);
    expect(parseError('type Box<> = { value: number };').message).toMatch(
      /type parameter list cannot be empty/,
    );
    expect(parseError('enum Empty<> { A }').message).toMatch(/type parameter list cannot be empty/);
    expect(parseError('function main(): void { identity<>(1); }').message).toMatch(
      /type argument list cannot be empty/,
    );
  });
});

describe('parser: statements and JavaScript control flow', () => {
  it('parses let, const, C-style for, for-of, for-ever, while, blocks, and else-if', () => {
    const program = parseOk(`
      function main(): void {
        let i = 0;
        const limit: number = 3;
        for (let j = 0; j < limit; j++) {
          i += j;
        }
        for (const item of [1, 2]) {
          console.log(item);
        }
        for (let item of [1, 2]) {
          console.log(item);
        }
        for (;;) {
          break;
        }
        while (i > 0) {
          i--;
          if (i === 1) {
            continue;
          }
        }
        {
          const x = 1;
          console.log(x);
        }
        if (i > 0) {
          return;
        } else if (i < 0) {
          return;
        } else {
          return;
        }
      }
    `);

    const statements = mainBlock(program).statements;
    expect(statements.map((stmt) => stmt.kind)).toEqual([
      'var',
      'var',
      'for',
      'forOf',
      'forOf',
      'for',
      'while',
      'blockStmt',
      'if',
    ]);

    const first = varDecl(statements[0]);
    expect(first).toMatchObject({ declKind: 'let', name: 'i', typeAnnotation: null });
    expect(first.init).toMatchObject({ kind: 'number', value: 0 });
    const second = varDecl(statements[1]);
    expect(second).toMatchObject({ declKind: 'const', name: 'limit' });
    expect(second.typeAnnotation).toMatchObject({ kind: 'namedType', name: 'number' });

    const forStmt = statements[2] as ForStmt;
    expect(forStmt.kind).toBe('for');
    expect(forStmt.init?.kind).toBe('var');
    if (forStmt.init?.kind === 'var') {
      expect(forStmt.init).toMatchObject({ declKind: 'let', name: 'j', typeAnnotation: null });
    }
    expect(forStmt.condition).toMatchObject({ kind: 'binary', op: '<' });
    expect(forStmt.update).toMatchObject({ kind: 'update', op: '++', prefix: false });
    expect(forStmt.body.statements[0]?.kind).toBe('exprStmt');

    const forOfConst = statements[3] as ForOfStmt;
    expect(forOfConst).toMatchObject({ kind: 'forOf', declKind: 'const', name: 'item' });
    expect(forOfConst.iterable).toMatchObject({ kind: 'array' });
    const forOfLet = statements[4] as ForOfStmt;
    expect(forOfLet).toMatchObject({ kind: 'forOf', declKind: 'let', name: 'item' });

    const ever = statements[5] as ForStmt;
    expect(ever).toMatchObject({ kind: 'for', init: null, condition: null, update: null });
    expect(ever.body.statements[0]?.kind).toBe('break');

    const whileStmt = statements[6] as WhileStmt;
    expect(whileStmt.kind).toBe('while');
    expect(whileStmt.condition).toMatchObject({ kind: 'binary', op: '>' });
    expect(whileStmt.body.statements.map((stmt) => stmt.kind)).toEqual(['exprStmt', 'if']);

    expect(statements[7]?.kind).toBe('blockStmt');
    const ifStmt = statements[8] as IfStmt;
    expect(ifStmt.kind).toBe('if');
    expect(ifStmt.condition).toMatchObject({ kind: 'binary', op: '>' });
    expect(ifStmt.elseBranch?.kind).toBe('if');
    const elseIf = ifStmt.elseBranch;
    if (elseIf?.kind === 'if') {
      expect(elseIf.elseBranch?.kind).toBe('block');
    }
  });

  it('parses expression statements, prefix and postfix updates, and assignments', () => {
    const program = parseOk(`
      function main(): void {
        let i = 0;
        ++i;
        i++;
        --i;
        i--;
        i = i + 1;
        i += 2;
        console.log(i);
      }
    `);
    const statements = mainBlock(program).statements;
    expect(statements).toHaveLength(8);
    const prefix = statements[1];
    if (prefix?.kind !== 'exprStmt') throw new Error('unreachable');
    expect(prefix.expr).toMatchObject({ kind: 'update', op: '++', prefix: true });
    const postfix = statements[2];
    if (postfix?.kind !== 'exprStmt') throw new Error('unreachable');
    const update = postfix.expr as UpdateExpr;
    expect(update).toMatchObject({ kind: 'update', op: '++', prefix: false });
    expect(update.operand).toMatchObject({ kind: 'identifier', name: 'i' });
  });

  it('gives postfix and unary operators the expected precedence', () => {
    const program = parseOk(`
      function main(): void {
        let x = --1;
        let y = get(1, 2).field[0].other;
        let z = -a + !b;
        let w = a * -b;
      }
    `);
    const statements = mainBlock(program).statements;
    const first = varDecl(statements[0]);
    expect(first.init).toMatchObject({
      kind: 'update',
      op: '--',
      prefix: true,
      operand: { kind: 'number', value: 1 },
    });

    const second = varDecl(statements[1]);
    const field = second.init as FieldAccessExpr;
    expect(field.kind).toBe('field');
    expect(field.field).toBe('other');
    expect(field.object.kind).toBe('index');
    const innerField = field.object.kind === 'index' ? field.object.object : undefined;
    expect(innerField?.kind).toBe('field');
    if (innerField?.kind === 'field') {
      expect(innerField.object).toMatchObject({ kind: 'call' });
    }

    const third = varDecl(statements[2]);
    expect(third.init).toMatchObject({ kind: 'binary', op: '+' });
    const fourth = varDecl(statements[3]);
    expect(fourth.init).toMatchObject({
      kind: 'binary',
      op: '*',
      right: { kind: 'unary', op: '-' },
    });
  });
});

describe('parser: expressions', () => {
  it('parses operator precedence, equality, assignment associativity, and ternaries', () => {
    const program = parseOk(`
      function main(): void {
        const a = 1 + 2 * 3;
        const b = (1 + 2) * 3;
        const c = 1 + 2 < 3 && 4 === 4 || false;
        const d = a === b !== c;
        const e = flag ? 1 : other ? 2 : 3;
        const f = a = b = 2;
      }
    `);
    const statements = mainBlock(program).statements;

    const a = varDecl(statements[0]).init as BinaryExpr;
    expect(a.op).toBe('+');
    expect(a.left).toMatchObject({ kind: 'number', value: 1 });
    expect(a.right).toMatchObject({ kind: 'binary', op: '*', right: { kind: 'number', value: 3 } });

    const b = varDecl(statements[1]).init as BinaryExpr;
    expect(b.op).toBe('*');
    expect(b.left).toMatchObject({ kind: 'binary', op: '+' });
    expect(b.right).toMatchObject({ kind: 'number', value: 3 });

    const c = varDecl(statements[2]).init as BinaryExpr;
    expect(c.op).toBe('||');
    expect(c.right).toMatchObject({ kind: 'boolean', value: false });
    const and = c.left as BinaryExpr;
    expect(and.op).toBe('&&');
    const less = and.left as BinaryExpr;
    expect(less.op).toBe('<');
    expect(less.left).toMatchObject({ kind: 'binary', op: '+' });
    expect(and.right).toMatchObject({ kind: 'binary', op: '===' });

    const d = varDecl(statements[3]).init as BinaryExpr;
    expect(d.op).toBe('!==');
    expect(d.left).toMatchObject({ kind: 'binary', op: '===' });

    const e = varDecl(statements[4]).init as ConditionalExpr;
    expect(e.kind).toBe('conditional');
    expect(e.condition).toMatchObject({ kind: 'identifier', name: 'flag' });
    expect(e.consequent).toMatchObject({ kind: 'number', value: 1 });
    expect(e.alternate).toMatchObject({
      kind: 'conditional',
      consequent: { kind: 'number', value: 2 },
      alternate: { kind: 'number', value: 3 },
    });

    const f = varDecl(statements[5]).init as AssignExpr;
    expect(f.kind).toBe('assign');
    expect(f.target).toMatchObject({ kind: 'identifier', name: 'a' });
    expect(f.value).toMatchObject({
      kind: 'assign',
      target: { kind: 'identifier', name: 'b' },
    });
  });

  it('parses object and array literals, trailing commas, calls, and indexing', () => {
    const program = parseOk(`
      type Point = { x: number, y: number };
      function main(): void {
        const p: Point = { x: 1, y: 2, };
        const empty: number[] = [];
        const nested = { inner: { value: 1, }, items: [1, 2,], };
        const call = make(1, 2,);
        console.log(p.x,);
        console.log(nested.items[0]);
      }
    `);
    const statements = mainBlock(program).statements;
    const p = varDecl(statements[0]).init as ObjectLiteral;
    expect(p.kind).toBe('object');
    expect(p.fields.map((field) => field.name)).toEqual(['x', 'y']);
    expect(varDecl(statements[1]).init).toMatchObject({ kind: 'array', elements: [] });

    const nested = varDecl(statements[2]).init as ObjectLiteral;
    expect(nested.fields.map((field) => field.name)).toEqual(['inner', 'items']);
    expect(nested.fields[0]?.value).toMatchObject({ kind: 'object' });
    expect(nested.fields[1]?.value).toMatchObject({ kind: 'array' });

    const callStmt = statements[3];
    if (callStmt?.kind !== 'var') throw new Error('unreachable');
    const call = callStmt.init as CallExpr;
    expect(call.kind).toBe('call');
    expect(call.callee).toMatchObject({ kind: 'identifier', name: 'make' });
    expect(call.args).toHaveLength(2);

    const printIndex = statements[5];
    if (printIndex?.kind !== 'exprStmt') throw new Error('unreachable');
    expect(printIndex.expr).toMatchObject({
      kind: 'call',
      args: [{ kind: 'index', object: { kind: 'field', field: 'items' } }],
    });
  });

  it('parses match as an expression with parenthesized scrutinee and Enum.Variant patterns', () => {
    const program = parseOk(`
      enum Token { Number(number), Word(string), Plus }
      function describe(t: Token): string {
        return match (t) {
          Token.Number(value) => "n",
          Token.Word(_) => "w",
          Token.Plus => "+",
          _ => "?",
        };
      }
      function fallback(t: Token): number {
        return match (t) { _ => 0, };
      }
      function nested(t: Token): string {
        return match (t) {
          Token.Number(value) => value > 0 ? "positive" : "other",
          _ => "other",
        };
      }
    `);

    const describe = functionNamed(program, 'describe');
    const ret = describe.body.statements[0];
    if (ret?.kind !== 'return' || ret.value?.kind !== 'match') throw new Error('unreachable');
    const match = ret.value as MatchExpr;
    expect(match.scrutinee).toMatchObject({ kind: 'identifier', name: 't' });
    expect(match.arms).toHaveLength(4);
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
    expect(match.arms[3]?.pattern.kind).toBe('wildcardPattern');

    const fallback = functionNamed(program, 'fallback');
    const fallbackRet = fallback.body.statements[0];
    if (fallbackRet?.kind !== 'return' || fallbackRet.value?.kind !== 'match') {
      throw new Error('unreachable');
    }
    expect(fallbackRet.value.arms[0]?.pattern.kind).toBe('wildcardPattern');

    const nested = functionNamed(program, 'nested');
    const nestedRet = nested.body.statements[0];
    if (nestedRet?.kind !== 'return' || nestedRet.value?.kind !== 'match') {
      throw new Error('unreachable');
    }
    expect(nestedRet.value.arms[0]?.body.kind).toBe('conditional');
  });
});

describe('parser: errors and reserved names', () => {
  it('rejects loose equality and asks for strict equality', () => {
    const equals = parseError('function main(): void { const x = 1 == 1; }');
    expect(equals.code).toBe('E0100');
    expect(equals.message).toMatch(/loose equality `==` is not allowed; use `===` instead/);

    const notEquals = parseError('function main(): void { const x = 1 != 2; }');
    expect(notEquals.code).toBe('E0100');
    expect(notEquals.message).toMatch(/loose equality `!=` is not allowed; use `!==` instead/);
  });

  it.each([
    ['reserved JavaScript word', 'function main(): void { const class = 1; }', 'E0101'],
    ['console binding', 'function main(): void { const console = 1; }', 'E0101'],
    ['globalThis binding', 'function main(): void { let globalThis = 1; }', 'E0101'],
    ['compiler-prefixed name', 'function main(): void { const __tied_0 = 1; }', 'E0101'],
    ['prototype-polluting field name', 'type A = { __proto__: number };', 'E0101'],
    ['reserved type name', 'type default = { x: number };', 'E0101'],
    ['reserved function name', 'function delete(): void {}', 'E0101'],
  ])('rejects %s with E0101', (_label, source, code) => {
    expect(parseError(source).code).toBe(code);
  });

  it('allows underscore as a regular identifier and inside patterns', () => {
    const program = parseOk(`
      function main(): void {
        const _ = 1;
        console.log(_);
      }
    `);
    expect(varDecl(mainBlock(program).statements[0]).name).toBe('_');
  });

  it.each([
    ['top-level variable', 'let x = 1;', /top-level declaration/],
    ['top-level statement', 'console.log("hi");', /top-level declaration/],
    ['missing semicolon on const', 'function main(): void { const x = 1 }', /expected `;`/],
    ['missing initializer', 'function main(): void { const x = ; }', /expected an expression/],
    ['if without parentheses', 'function main(): void { if true { } }', /expected `\(`/],
    ['while without parentheses', 'function main(): void { while true { } }', /expected `\(`/],
    ['for-of missing iterable', 'function main(): void { for (const x of) { } }', /expected an expression/],
    ['for loop missing paren', 'function main(): void { for (let i = 0; i < 3; i++ { } }', /expected `\)`/],
    ['empty match', 'function main(): void { const x = match (1) {}; }', /at least one arm/],
    ['unit variant with parens in declaration', 'enum E { A(), B }', /unit variants are written without/],
    ['empty pattern', 'function f(e: E): void { const x = match (e) { E.A() => 1, _ => 2 }; }', /matched without/],
    ['missing comma between match arms', 'function f(t: T): void { const x = match (t) { T.A => 1 T.B => 2 }; }', /expected `,` or `}`/],
    ['if expression is not part of the language', 'function main(): void { const x = if (true) { 1 } else { 2 }; }', /expected an expression/],
    ['implicit tail return is not allowed', 'function f(): number { 1 }', /expected `;`/],
    ['type alias must be an object shape', 'type X = number;', /expected `\{`/],
    ['object literal needs a comma or closing brace after a shorthand property', 'function main(): void { const p = { x 1 }; }', /expected `\}`/],
    ['object literal keyword key needs a colon', 'function main(): void { const p = { type "x" }; }', /expected `:`/],
    ['function declaration needs a body', 'function f(): number;', /expected `\{`/],
    ['block comment is not a statement terminator', 'function main(): void { const x = 1 /* hi */ }', /expected `;`/],
  ])('reports syntax errors: %s', (_label, source, pattern) => {
    const diagnostic = parseError(source);
    expect(diagnostic.code).toBe('E0100');
    expect(diagnostic.message).toMatch(pattern);
  });

  it('parses an empty program (semantic checking reports the missing main)', () => {
    const program = parseOk('');
    expect(program.decls).toEqual([]);
    expect(program.span).toEqual({ start: 0, end: 0 });
  });

  it('round-trips lone surrogate string values across the native boundary', () => {
    const program = parseOk(String.raw`function main(): void { console.log("\u{D800}"); }`);
    const stmt = mainBlock(program).statements[0];
    expect(stmt?.kind).toBe('exprStmt');
    if (stmt?.kind !== 'exprStmt' || stmt.expr.kind !== 'call') {
      throw new Error('expected call expression statement');
    }
    const arg = stmt.expr.args[0];
    expect(arg?.kind).toBe('string');
    if (arg?.kind === 'string') {
      expect(arg.value).toBe(String.fromCharCode(0xd800));
    }
  });
});
