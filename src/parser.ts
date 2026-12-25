import type {
  ArrayLiteral,
  ArrayTypeExpr,
  AssignExpr,
  AssignOperator,
  BinaryExpr,
  BinaryOperator,
  Block,
  BlockStmt,
  BreakStmt,
  CallExpr,
  ConditionalExpr,
  ContinueStmt,
  Decl,
  DeclKind,
  EnumDecl,
  Expr,
  ExprStmt,
  FieldAccessExpr,
  FieldDecl,
  ForOfStmt,
  ForStmt,
  FunctionDecl,
  IdentifierExpr,
  IfStmt,
  IndexExpr,
  MatchArm,
  MatchExpr,
  NamedTypeExpr,
  NumberLiteral,
  ObjectLiteral,
  ObjectLiteralField,
  Param,
  Pattern,
  PatternBinding,
  Program,
  ReturnStmt,
  Stmt,
  StringLiteral,
  TypeAliasDecl,
  TypeExpr,
  TypeParam,
  UnaryExpr,
  UnaryOperator,
  UpdateExpr,
  UpdateOperator,
  VarDeclStmt,
  VariantDecl,
  VariantPattern,
  WhileStmt,
} from './ast.js';
import { makeError, type Diagnostic, type Span } from './diagnostics.js';
import type { Token, TokenKind } from './lexer.js';

const RESERVED_NAMES: ReadonlySet<string> = new Set([
  'arguments',
  'await',
  'break',
  'case',
  'catch',
  'class',
  'console',
  'const',
  'continue',
  'debugger',
  'default',
  'delete',
  'do',
  'else',
  'enum',
  'eval',
  'export',
  'extends',
  'false',
  'finally',
  'for',
  'function',
  'globalThis',
  'if',
  'implements',
  'import',
  'in',
  'Infinity',
  'instanceof',
  'interface',
  'let',
  'NaN',
  'new',
  'null',
  'package',
  'private',
  'protected',
  'public',
  'return',
  'static',
  'super',
  'switch',
  'this',
  'throw',
  'true',
  'try',
  'typeof',
  'undefined',
  'var',
  'void',
  'while',
  'with',
  'yield',
]);

const ASSIGN_OPERATORS: ReadonlySet<TokenKind> = new Set<TokenKind>([
  '=',
  '+=',
  '-=',
  '*=',
  '/=',
  '%=',
]);

export class ParseError extends Error {
  readonly diagnostic: Diagnostic;

  constructor(diagnostic: Diagnostic) {
    super(diagnostic.message);
    this.name = 'ParseError';
    this.diagnostic = diagnostic;
  }
}

function tokenSpan(token: Token): Span {
  return { start: token.start, end: token.end };
}

function describeToken(token: Token): string {
  switch (token.kind) {
    case 'eof':
      return 'end of file';
    case 'identifier':
      return `identifier \`${token.text}\``;
    case 'number':
      return `number \`${token.text}\``;
    case 'string':
      return 'string literal';
    default:
      return `\`${token.kind}\``;
  }
}

export class Parser {
  private readonly tokens: readonly Token[];
  private pos = 0;

  constructor(tokens: readonly Token[]) {
    this.tokens = tokens;
  }

  parseProgram(): Program {
    const decls: Decl[] = [];
    while (!this.check('eof')) {
      decls.push(this.parseDecl());
    }
    const eof = this.peek();
    return {
      kind: 'program',
      decls,
      span: { start: 0, end: eof.end },
    };
  }

  private peek(offset = 0): Token {
    const index = Math.min(this.pos + offset, this.tokens.length - 1);
    return this.tokens[index]!;
  }

  private previous(): Token {
    return this.tokens[Math.max(0, this.pos - 1)]!;
  }

  private check(kind: TokenKind): boolean {
    return this.peek().kind === kind;
  }

  private advance(): Token {
    const token = this.peek();
    if (this.pos < this.tokens.length - 1) {
      this.pos += 1;
    }
    return token;
  }

  private match(kind: TokenKind): Token | null {
    if (this.check(kind)) {
      return this.advance();
    }
    return null;
  }

  private expect(kind: TokenKind, description?: string): Token {
    const token = this.peek();
    if (token.kind === kind) {
      return this.advance();
    }
    this.fail(
      token,
      `expected ${description ?? `\`${kind}\``}, found ${describeToken(token)}`,
    );
  }

  private fail(token: Token, message: string, notes?: readonly string[]): never {
    this.failWithCode(token, 'E0100', message, notes);
  }

  private failWithCode(
    token: Token,
    code: string,
    message: string,
    notes?: readonly string[],
  ): never {
    throw new ParseError(makeError(code, message, tokenSpan(token), notes));
  }

  private validateName(token: Token, what: string): void {
    if (token.text.startsWith('__tied')) {
      this.failWithCode(
        token,
        'E0101',
        `identifier \`${token.text}\` is reserved`,
        ['names starting with `__tied` are reserved for the compiler'],
      );
    }
    if (token.text === '__proto__') {
      this.failWithCode(token, 'E0101', '`__proto__` is reserved and cannot be used as a name');
    }
    if (RESERVED_NAMES.has(token.text)) {
      this.failWithCode(
        token,
        'E0101',
        `\`${token.text}\` is reserved and cannot be used as ${what}`,
      );
    }
  }

  private parseName(what: string): Token {
    const token = this.peek();
    if (token.kind !== 'identifier') {
      this.fail(token, `expected ${what}, found ${describeToken(token)}`);
    }
    this.validateName(token, what);
    this.advance();
    return token;
  }

  private isPropertyNameToken(token: Token): boolean {
    switch (token.kind) {
      case 'identifier':
      case 'function':
      case 'let':
      case 'const':
      case 'return':
      case 'if':
      case 'else':
      case 'while':
      case 'for':
      case 'break':
      case 'continue':
      case 'match':
      case 'type':
      case 'enum':
      case 'true':
      case 'false':
        return true;
      default:
        return false;
    }
  }

  private parsePropertyName(what: string): Token {
    const token = this.peek();
    if (!this.isPropertyNameToken(token)) {
      this.fail(token, `expected ${what}, found ${describeToken(token)}`);
    }
    if (token.text === '__proto__') {
      this.failWithCode(token, 'E0101', '`__proto__` is reserved and cannot be used as a property name');
    }
    this.advance();
    return token;
  }

  private parseDecl(): Decl {
    const token = this.peek();
    switch (token.kind) {
      case 'function':
        return this.parseFunctionDecl();
      case 'type':
        return this.parseTypeAliasDecl();
      case 'enum':
        return this.parseEnumDecl();
      default:
        this.fail(
          token,
          `expected a top-level declaration (\`function\`, \`type\`, or \`enum\`), found ${describeToken(token)}`,
        );
    }
  }

  private parseFunctionDecl(): FunctionDecl {
    const functionToken = this.expect('function');
    const nameToken = this.parseName('function name');
    const typeParams = this.parseTypeParams();
    this.expect('(', '`(`');
    const params: Param[] = [];
    while (!this.check(')')) {
      if (this.check('eof')) {
        this.fail(this.peek(), 'expected `)`, found end of file');
      }
      const paramName = this.parseName('parameter name');
      this.expect(':', '`:`');
      const type = this.parseType();
      params.push({
        kind: 'param',
        name: paramName.text,
        nameSpan: tokenSpan(paramName),
        type,
        span: { start: paramName.start, end: type.span.end },
      });
      if (this.match(',')) {
        continue;
      }
      break;
    }
    this.expect(')', '`)`');
    let returnType: TypeExpr | null = null;
    if (this.match(':')) {
      returnType = this.parseType();
    }
    const body = this.parseBlock();
    return {
      kind: 'function',
      name: nameToken.text,
      nameSpan: tokenSpan(nameToken),
      typeParams,
      params,
      returnType,
      body,
      span: { start: functionToken.start, end: body.span.end },
    };
  }

  private parseTypeAliasDecl(): TypeAliasDecl {
    const typeToken = this.expect('type');
    const nameToken = this.parseName('type name');
    const typeParams = this.parseTypeParams();
    this.expect('=', '`=`');
    this.expect('{', '`{`');
    const fields: FieldDecl[] = [];
    while (!this.check('}')) {
      if (this.check('eof')) {
        this.fail(this.peek(), 'expected `}`, found end of file');
      }
      const fieldName = this.parsePropertyName('field name');
      this.expect(':', '`:`');
      const type = this.parseType();
      fields.push({
        kind: 'field',
        name: fieldName.text,
        nameSpan: tokenSpan(fieldName),
        type,
        span: { start: fieldName.start, end: type.span.end },
      });
      if (this.match(',')) {
        continue;
      }
      break;
    }
    this.expect('}', '`}`');
    const semi = this.expect(';');
    return {
      kind: 'typeAlias',
      name: nameToken.text,
      nameSpan: tokenSpan(nameToken),
      typeParams,
      fields,
      span: { start: typeToken.start, end: semi.end },
    };
  }

  private parseEnumDecl(): EnumDecl {
    const enumToken = this.expect('enum');
    const nameToken = this.parseName('enum name');
    const typeParams = this.parseTypeParams();
    this.expect('{', '`{`');
    const variants: VariantDecl[] = [];
    while (!this.check('}')) {
      if (this.check('eof')) {
        this.fail(this.peek(), 'expected `}`, found end of file');
      }
      const variantName = this.parseName('variant name');
      const payload: TypeExpr[] = [];
      let end = variantName.end;
      if (this.match('(')) {
        if (this.check(')')) {
          this.fail(
            this.peek(),
            'unit variants are written without `()`; payload variants require at least one type',
          );
        }
        while (!this.check(')')) {
          if (this.check('eof')) {
            this.fail(this.peek(), 'expected `)`, found end of file');
          }
          payload.push(this.parseType());
          if (this.match(',')) {
            continue;
          }
          break;
        }
        end = this.expect(')', '`)`').end;
      }
      variants.push({
        kind: 'variant',
        name: variantName.text,
        nameSpan: tokenSpan(variantName),
        payload,
        span: { start: variantName.start, end },
      });
      if (this.match(',')) {
        continue;
      }
      break;
    }
    const close = this.expect('}', '`}`');
    return {
      kind: 'enum',
      name: nameToken.text,
      nameSpan: tokenSpan(nameToken),
      typeParams,
      variants,
      span: { start: enumToken.start, end: close.end },
    };
  }

  private parseTypeParams(): readonly TypeParam[] {
    if (!this.check('<')) {
      return [];
    }
    this.advance();
    if (this.check('>')) {
      this.fail(this.peek(), 'type parameter list cannot be empty');
    }
    const params: TypeParam[] = [];
    while (!this.check('>')) {
      if (this.check('eof')) {
        this.fail(this.peek(), 'expected `>`, found end of file');
      }
      const nameToken = this.parseName('type parameter');
      params.push({
        kind: 'typeParam',
        name: nameToken.text,
        nameSpan: tokenSpan(nameToken),
        span: tokenSpan(nameToken),
      });
      if (this.match(',')) {
        continue;
      }
      break;
    }
    this.expect('>', '`>`');
    return params;
  }

  private parseTypeArguments(): readonly TypeExpr[] {
    this.expect('<', '`<`');
    if (this.check('>')) {
      this.fail(this.peek(), 'type argument list cannot be empty');
    }
    const args: TypeExpr[] = [];
    while (!this.check('>')) {
      if (this.check('eof')) {
        this.fail(this.peek(), 'expected `>`, found end of file');
      }
      args.push(this.parseType());
      if (this.match(',')) {
        continue;
      }
      break;
    }
    this.expect('>', '`>`');
    return args;
  }

  private parseType(): TypeExpr {
    const token = this.peek();
    if (token.kind !== 'identifier') {
      this.fail(token, `expected a type, found ${describeToken(token)}`);
    }
    if (token.text.startsWith('__tied')) {
      this.failWithCode(
        token,
        'E0101',
        `identifier \`${token.text}\` is reserved`,
        ['names starting with `__tied` are reserved for the compiler'],
      );
    }
    this.advance();
    let typeArgs: readonly TypeExpr[] = [];
    let end = token.end;
    if (this.check('<')) {
      typeArgs = this.parseTypeArguments();
      end = this.previous().end;
    }
    let type: TypeExpr = {
      kind: 'namedType',
      name: token.text,
      typeArgs,
      span: { start: token.start, end },
    } satisfies NamedTypeExpr;
    while (this.check('[')) {
      this.advance();
      const close = this.expect(']', '`]`');
      type = {
        kind: 'arrayType',
        element: type,
        span: { start: token.start, end: close.end },
      } satisfies ArrayTypeExpr;
    }
    return type;
  }

  private parseBlock(): Block {
    const open = this.expect('{', '`{`');
    const statements: Stmt[] = [];

    while (!this.check('}') && !this.check('eof')) {
      if (this.match(';')) {
        continue;
      }
      switch (this.peek().kind) {
        case 'let':
        case 'const':
          statements.push(this.parseVarDecl(true));
          continue;
        case 'return':
          statements.push(this.parseReturnStmt());
          continue;
        case 'if':
          statements.push(this.parseIfStmt());
          continue;
        case 'while':
          statements.push(this.parseWhileStmt());
          continue;
        case 'for':
          statements.push(this.parseForStmt());
          continue;
        case 'break': {
          const token = this.advance();
          const semi = this.expect(';');
          statements.push({
            kind: 'break',
            span: { start: token.start, end: semi.end },
          } satisfies BreakStmt);
          continue;
        }
        case 'continue': {
          const token = this.advance();
          const semi = this.expect(';');
          statements.push({
            kind: 'continue',
            span: { start: token.start, end: semi.end },
          } satisfies ContinueStmt);
          continue;
        }
        case '{': {
          const block = this.parseBlock();
          statements.push({ kind: 'blockStmt', block, span: block.span } satisfies BlockStmt);
          continue;
        }
        default: {
          const expr = this.parseExpression();
          const semi = this.expect(';');
          statements.push({
            kind: 'exprStmt',
            expr,
            span: { start: expr.span.start, end: semi.end },
          } satisfies ExprStmt);
        }
      }
    }

    const close = this.expect('}', '`}`');
    return {
      kind: 'block',
      statements,
      span: { start: open.start, end: close.end },
    };
  }

  private parseVarDecl(requireSemicolon: boolean): VarDeclStmt {
    const kindToken = this.peek();
    if (kindToken.kind !== 'let' && kindToken.kind !== 'const') {
      this.fail(kindToken, `expected \`let\` or \`const\`, found ${describeToken(kindToken)}`);
    }
    this.advance();
    const declKind: DeclKind = kindToken.kind;
    const nameToken = this.parseName('variable name');
    let typeAnnotation: TypeExpr | null = null;
    if (this.match(':')) {
      typeAnnotation = this.parseType();
    }
    this.expect('=', '`=`');
    const init = this.parseExpression();
    let end = init.span.end;
    if (requireSemicolon) {
      end = this.expect(';').end;
    }
    return {
      kind: 'var',
      declKind,
      name: nameToken.text,
      nameSpan: tokenSpan(nameToken),
      typeAnnotation,
      init,
      span: { start: kindToken.start, end },
    };
  }

  private parseReturnStmt(): ReturnStmt {
    const returnToken = this.expect('return');
    let value: Expr | null = null;
    if (!this.check(';')) {
      value = this.parseExpression();
    }
    const semi = this.expect(';');
    return {
      kind: 'return',
      value,
      span: { start: returnToken.start, end: semi.end },
    };
  }

  private parseIfStmt(): IfStmt {
    const ifToken = this.expect('if');
    this.expect('(', '`(`');
    const condition = this.parseExpression();
    this.expect(')', '`)`');
    const thenBranch = this.parseBlock();
    let elseBranch: Block | IfStmt | null = null;
    if (this.match('else')) {
      if (this.check('if')) {
        elseBranch = this.parseIfStmt();
      } else {
        elseBranch = this.parseBlock();
      }
    }
    return {
      kind: 'if',
      condition,
      thenBranch,
      elseBranch,
      span: {
        start: ifToken.start,
        end: elseBranch === null ? thenBranch.span.end : elseBranch.span.end,
      },
    };
  }

  private parseWhileStmt(): WhileStmt {
    const whileToken = this.expect('while');
    this.expect('(', '`(`');
    const condition = this.parseExpression();
    this.expect(')', '`)`');
    const body = this.parseBlock();
    return {
      kind: 'while',
      condition,
      body,
      span: { start: whileToken.start, end: body.span.end },
    };
  }

  private parseForStmt(): ForStmt | ForOfStmt {
    const forToken = this.expect('for');
    this.expect('(', '`(`');

    if (this.check('let') || this.check('const')) {
      const declKind = this.peek().kind as DeclKind;
      const nameCandidate = this.peek(1);
      const ofCandidate = this.peek(2);
      if (
        nameCandidate.kind === 'identifier' &&
        ofCandidate.kind === 'identifier' &&
        ofCandidate.text === 'of'
      ) {
        this.advance();
        const bindingToken = this.parseName('loop variable');
        this.advance();
        const iterable = this.parseExpression();
        this.expect(')', '`)`');
        const body = this.parseBlock();
        return {
          kind: 'forOf',
          declKind,
          name: bindingToken.text,
          nameSpan: tokenSpan(bindingToken),
          iterable,
          body,
          span: { start: forToken.start, end: body.span.end },
        } satisfies ForOfStmt;
      }
    }

    let init: VarDeclStmt | Expr | null = null;
    if (this.check('let') || this.check('const')) {
      init = this.parseVarDecl(false);
    } else if (!this.check(';')) {
      init = this.parseExpression();
    }
    this.expect(';', '`;`');

    let condition: Expr | null = null;
    if (!this.check(';')) {
      condition = this.parseExpression();
    }
    this.expect(';', '`;`');

    let update: Expr | null = null;
    if (!this.check(')')) {
      update = this.parseExpression();
    }
    this.expect(')', '`)`');
    const body = this.parseBlock();
    return {
      kind: 'for',
      init,
      condition,
      update,
      body,
      span: { start: forToken.start, end: body.span.end },
    } satisfies ForStmt;
  }

  private parseExpression(): Expr {
    return this.parseAssignment();
  }

  private parseAssignment(): Expr {
    const left = this.parseConditional();
    const kind = this.peek().kind;
    if (ASSIGN_OPERATORS.has(kind)) {
      const opToken = this.advance();
      const right = this.parseAssignment();
      return {
        kind: 'assign',
        op: opToken.kind as AssignOperator,
        target: left,
        value: right,
        opSpan: tokenSpan(opToken),
        span: { start: left.span.start, end: right.span.end },
      } satisfies AssignExpr;
    }
    return left;
  }

  private parseConditional(): Expr {
    const condition = this.parseOr();
    if (this.match('?')) {
      const consequent = this.parseAssignment();
      this.expect(':', '`:`');
      const alternate = this.parseAssignment();
      return {
        kind: 'conditional',
        condition,
        consequent,
        alternate,
        span: { start: condition.span.start, end: alternate.span.end },
      } satisfies ConditionalExpr;
    }
    return condition;
  }

  private parseBinaryLevel(
    operators: readonly TokenKind[],
    next: () => Expr,
  ): Expr {
    let left = next();
    while (operators.includes(this.peek().kind)) {
      const opToken = this.advance();
      const right = next();
      left = {
        kind: 'binary',
        op: opToken.kind as BinaryOperator,
        left,
        right,
        opSpan: tokenSpan(opToken),
        span: { start: left.span.start, end: right.span.end },
      } satisfies BinaryExpr;
    }
    return left;
  }

  private parseOr(): Expr {
    return this.parseBinaryLevel(['||'], () => this.parseAnd());
  }

  private parseAnd(): Expr {
    return this.parseBinaryLevel(['&&'], () => this.parseEquality());
  }

  private parseEquality(): Expr {
    let left = this.parseComparison();
    for (;;) {
      const kind = this.peek().kind;
      if (kind === '==' || kind === '!=') {
        this.fail(
          this.peek(),
          `loose equality \`${kind}\` is not allowed; use \`${kind === '==' ? '===' : '!=='}\` instead`,
          ['TiedScript has no implicit type coercion'],
        );
      }
      if (kind !== '===' && kind !== '!==') {
        break;
      }
      const opToken = this.advance();
      const right = this.parseComparison();
      left = {
        kind: 'binary',
        op: opToken.kind as BinaryOperator,
        left,
        right,
        opSpan: tokenSpan(opToken),
        span: { start: left.span.start, end: right.span.end },
      } satisfies BinaryExpr;
    }
    return left;
  }

  private parseComparison(): Expr {
    return this.parseBinaryLevel(['<', '<=', '>', '>='], () => this.parseTerm());
  }

  private parseTerm(): Expr {
    return this.parseBinaryLevel(['+', '-'], () => this.parseFactor());
  }

  private parseFactor(): Expr {
    return this.parseBinaryLevel(['*', '/', '%'], () => this.parseUnary());
  }

  private parseUnary(): Expr {
    const token = this.peek();
    if (
      token.kind === '-' ||
      token.kind === '!' ||
      token.kind === '++' ||
      token.kind === '--'
    ) {
      this.advance();
      const operand = this.parseUnary();
      if (token.kind === '++' || token.kind === '--') {
        return {
          kind: 'update',
          op: token.kind as UpdateOperator,
          prefix: true,
          operand,
          opSpan: tokenSpan(token),
          span: { start: token.start, end: operand.span.end },
        } satisfies UpdateExpr;
      }
      return {
        kind: 'unary',
        op: token.kind as UnaryOperator,
        operand,
        opSpan: tokenSpan(token),
        span: { start: token.start, end: operand.span.end },
      } satisfies UnaryExpr;
    }
    return this.parsePostfix();
  }

  private parsePostfix(): Expr {
    let expr = this.parsePrimary();
    for (;;) {
      const token = this.peek();
      if (token.kind === '<') {
        if (this.peek(1).kind === '>') {
          this.parseTypeArguments();
        }
        const saved = this.pos;
        let typeArgs: readonly TypeExpr[] | null = null;
        try {
          typeArgs = this.parseTypeArguments();
        } catch (error) {
          if (!(error instanceof ParseError)) {
            throw error;
          }
        }
        if (typeArgs !== null && this.check('(')) {
          const args = this.parseArguments();
          const close = this.previous();
          expr = {
            kind: 'call',
            callee: expr,
            typeArgs,
            args,
            span: { start: expr.span.start, end: close.end },
          } satisfies CallExpr;
          continue;
        }
        this.pos = saved;
        break;
      }
      if (token.kind === '(') {
        const args = this.parseArguments();
        const close = this.previous();
        expr = {
          kind: 'call',
          callee: expr,
          typeArgs: [],
          args,
          span: { start: expr.span.start, end: close.end },
        } satisfies CallExpr;
        continue;
      }
      if (token.kind === '.') {
        this.advance();
        const fieldToken = this.parsePropertyName('field name');
        expr = {
          kind: 'field',
          object: expr,
          field: fieldToken.text,
          fieldSpan: tokenSpan(fieldToken),
          span: { start: expr.span.start, end: fieldToken.end },
        } satisfies FieldAccessExpr;
        continue;
      }
      if (token.kind === '[') {
        this.advance();
        const index = this.parseExpression();
        const close = this.expect(']', '`]`');
        expr = {
          kind: 'index',
          object: expr,
          index,
          span: { start: expr.span.start, end: close.end },
        } satisfies IndexExpr;
        continue;
      }
      if (token.kind === '++' || token.kind === '--') {
        const opToken = this.advance();
        expr = {
          kind: 'update',
          op: opToken.kind as UpdateOperator,
          prefix: false,
          operand: expr,
          opSpan: tokenSpan(opToken),
          span: { start: expr.span.start, end: opToken.end },
        } satisfies UpdateExpr;
        break;
      }
      break;
    }
    return expr;
  }

  private parseArguments(): readonly Expr[] {
    this.expect('(', '`(`');
    const args: Expr[] = [];
    while (!this.check(')')) {
      if (this.check('eof')) {
        this.fail(this.peek(), 'expected `)`, found end of file');
      }
      args.push(this.parseExpression());
      if (this.match(',')) {
        continue;
      }
      break;
    }
    this.expect(')', '`)`');
    return args;
  }

  private parsePrimary(): Expr {
    const token = this.peek();
    switch (token.kind) {
      case 'number': {
        this.advance();
        const value = typeof token.value === 'number' ? token.value : 0;
        return { kind: 'number', value, span: tokenSpan(token) } satisfies NumberLiteral;
      }
      case 'string': {
        this.advance();
        const value = typeof token.value === 'string' ? token.value : '';
        return { kind: 'string', value, span: tokenSpan(token) } satisfies StringLiteral;
      }
      case 'true':
      case 'false':
        this.advance();
        return {
          kind: 'boolean',
          value: token.kind === 'true',
          span: tokenSpan(token),
        };
      case 'identifier': {
        this.advance();
        return {
          kind: 'identifier',
          name: token.text,
          span: tokenSpan(token),
        } satisfies IdentifierExpr;
      }
      case '(': {
        this.advance();
        const expr = this.parseExpression();
        this.expect(')', '`)`');
        return expr;
      }
      case '[': {
        const open = this.advance();
        const elements: Expr[] = [];
        while (!this.check(']')) {
          if (this.check('eof')) {
            this.fail(this.peek(), 'expected `]`, found end of file');
          }
          elements.push(this.parseExpression());
          if (this.match(',')) {
            continue;
          }
          break;
        }
        const close = this.expect(']', '`]`');
        return {
          kind: 'array',
          elements,
          span: { start: open.start, end: close.end },
        } satisfies ArrayLiteral;
      }
      case '{': {
        const open = this.advance();
        const fields: ObjectLiteralField[] = [];
        while (!this.check('}')) {
          if (this.check('eof')) {
            this.fail(this.peek(), 'expected `}`, found end of file');
          }
          const fieldToken = this.parsePropertyName('field name');
          let value: Expr;
          if (this.match(':')) {
            value = this.parseExpression();
          } else if (fieldToken.kind === 'identifier') {
            this.validateName(fieldToken, 'a shorthand property');
            value = {
              kind: 'identifier',
              name: fieldToken.text,
              span: tokenSpan(fieldToken),
            } satisfies IdentifierExpr;
          } else {
            this.fail(
              this.peek(),
              `expected \`:\` after property \`${fieldToken.text}\`, found ${describeToken(this.peek())}`,
            );
          }
          fields.push({
            kind: 'field',
            name: fieldToken.text,
            nameSpan: tokenSpan(fieldToken),
            value,
            span: { start: fieldToken.start, end: value.span.end },
          } satisfies ObjectLiteralField);
          if (this.match(',')) {
            continue;
          }
          break;
        }
        const close = this.expect('}', '`}`');
        return {
          kind: 'object',
          fields,
          span: { start: open.start, end: close.end },
        } satisfies ObjectLiteral;
      }
      case 'match':
        return this.parseMatchExpression();
      default:
        this.fail(token, `expected an expression, found ${describeToken(token)}`);
    }
  }

  private parseMatchExpression(): MatchExpr {
    const matchToken = this.expect('match');
    this.expect('(', '`(`');
    const scrutinee = this.parseExpression();
    this.expect(')', '`)`');
    this.expect('{', '`{`');
    if (this.check('}')) {
      this.fail(this.peek(), 'match expression must have at least one arm');
    }
    const arms: MatchArm[] = [];
    while (!this.check('}')) {
      if (this.check('eof')) {
        this.fail(this.peek(), 'expected `}`, found end of file');
      }
      const pattern = this.parsePattern();
      this.expect('=>', '`=>`');
      const body = this.parseExpression();
      arms.push({
        kind: 'matchArm',
        pattern,
        body,
        span: { start: pattern.span.start, end: body.span.end },
      } satisfies MatchArm);
      if (this.match(',')) {
        continue;
      }
      if (this.check('}')) {
        break;
      }
      this.fail(
        this.peek(),
        `expected \`,\` or \`}\` after match arm, found ${describeToken(this.peek())}`,
      );
    }
    const close = this.expect('}', '`}`');
    return {
      kind: 'match',
      scrutinee,
      arms,
      span: { start: matchToken.start, end: close.end },
    } satisfies MatchExpr;
  }

  private parsePattern(): Pattern {
    const token = this.peek();
    if (token.kind !== 'identifier') {
      this.fail(
        token,
        `expected a pattern (\`_\` or \`Enum.Variant\`), found ${describeToken(token)}`,
      );
    }
    const enumToken = this.advance();
    this.validateName(enumToken, 'an enum name');

    if (!this.check('.')) {
      if (enumToken.text === '_') {
        return { kind: 'wildcardPattern', span: tokenSpan(enumToken) };
      }
      this.fail(
        this.peek(),
        `expected \`.\` after enum name \`${enumToken.text}\` in match pattern, found ${describeToken(this.peek())}`,
      );
    }

    this.advance();
    const variantToken = this.parseName('variant name');
    const bindings: PatternBinding[] = [];
    let end = variantToken.end;
    if (this.match('(')) {
      if (this.check(')')) {
        this.fail(
          this.peek(),
          'unit variants are matched without `()`; payload variants require at least one binding',
        );
      }
      while (!this.check(')')) {
        if (this.check('eof')) {
          this.fail(this.peek(), 'expected `)`, found end of file');
        }
        const bindingToken = this.peek();
        if (bindingToken.kind === 'identifier' && bindingToken.text === '_') {
          this.advance();
          bindings.push({ name: '_', span: tokenSpan(bindingToken) });
        } else {
          const nameToken = this.parseName('pattern binding');
          bindings.push({ name: nameToken.text, span: tokenSpan(nameToken) });
        }
        if (this.match(',')) {
          continue;
        }
        break;
      }
      end = this.expect(')', '`)`').end;
    }
    return {
      kind: 'variantPattern',
      enumName: enumToken.text,
      enumNameSpan: tokenSpan(enumToken),
      variantName: variantToken.text,
      variantSpan: tokenSpan(variantToken),
      bindings,
      span: { start: enumToken.start, end },
    } satisfies VariantPattern;
  }
}

export function parse(tokens: readonly Token[]): Program {
  return new Parser(tokens).parseProgram();
}
