import type {
  ArrayLiteral,
  AssignExpr,
  BinaryExpr,
  Block,
  CallExpr,
  EnumDecl,
  EnumVariantExpr,
  Expr,
  FieldAccessExpr,
  FieldDecl,
  ForEachExpr,
  ForRangeExpr,
  FunctionDecl,
  IdentifierExpr,
  IfExpr,
  IndexExpr,
  MatchExpr,
  Param,
  Program,
  Stmt,
  StructDecl,
  StructLiteral,
  TypeExpr,
  UnaryExpr,
  VariantDecl,
  WhileExpr,
} from './ast.js';
import {
  makeError,
  makeWarning,
  type Diagnostic,
  type Span,
} from './diagnostics.js';
import {
  BOOLEAN,
  ERROR_TYPE,
  NEVER,
  NUMBER,
  STRING,
  VOID,
  arrayOf,
  enumType,
  isAssignable,
  isPrimitiveType,
  sameType,
  structType,
  typeToString,
  type Type,
} from './types.js';

interface FieldInfo {
  readonly name: string;
  readonly type: Type;
  readonly decl: FieldDecl;
}

interface StructInfo {
  readonly decl: StructDecl;
  readonly fields: Map<string, FieldInfo>;
  readonly order: FieldInfo[];
}

interface VariantInfo {
  readonly name: string;
  readonly payload: Type[];
  readonly decl: VariantDecl;
}

interface EnumInfo {
  readonly decl: EnumDecl;
  readonly variants: Map<string, VariantInfo>;
  readonly order: VariantInfo[];
}

interface ParamInfo {
  readonly decl: Param;
  readonly type: Type;
}

interface FunctionInfo {
  readonly decl: FunctionDecl;
  readonly params: ParamInfo[];
  readonly returnType: Type;
  readonly returnTypeSpan: Span;
}

type LocalKind = 'let' | 'param' | 'for' | 'match';

interface LocalInfo {
  readonly name: string;
  readonly type: Type;
  readonly mutable: boolean;
  readonly kind: LocalKind;
  readonly declaredSpan: Span;
  used: boolean;
  mutated: boolean;
}

type Scope = Map<string, LocalInfo>;

interface AssignTarget {
  readonly type: Type;
  readonly root: LocalInfo | null;
}

export interface CheckResult {
  readonly diagnostics: Diagnostic[];
  readonly types: Map<Expr, Type>;
}

const BUILTIN_NAMES: ReadonlySet<string> = new Set(['print', 'panic']);

function isBuiltinName(name: string): boolean {
  return BUILTIN_NAMES.has(name);
}

function immutableNote(kind: LocalKind): string {
  switch (kind) {
    case 'let':
      return 'declare it with `let mut` to allow assignment';
    case 'param':
      return 'function parameters are immutable';
    case 'for':
      return '`for` loop variables are immutable';
    case 'match':
      return '`match` pattern bindings are immutable';
  }
}

export class Checker {
  private readonly diagnostics: Diagnostic[] = [];
  private readonly types = new Map<Expr, Type>();
  private readonly structs = new Map<string, StructInfo>();
  private readonly enums = new Map<string, EnumInfo>();
  private readonly functions = new Map<string, FunctionInfo>();
  private scopes: Scope[] = [];
  private currentReturn: Type = VOID;
  private loopDepth = 0;

  run(program: Program): CheckResult {
    this.collectTypes(program);
    this.resolveMembers();
    this.collectFunctions(program);
    this.checkMain(program);
    for (const info of this.functions.values()) {
      this.checkFunction(info);
    }
    return { diagnostics: this.diagnostics, types: this.types };
  }

  private error(code: string, message: string, span: Span, notes?: readonly string[]): void {
    this.diagnostics.push(makeError(code, message, span, notes));
  }

  private warning(code: string, message: string, span: Span, notes?: readonly string[]): void {
    this.diagnostics.push(makeWarning(code, message, span, notes));
  }

  private collectTypes(program: Program): void {
    for (const decl of program.decls) {
      if (decl.kind === 'fn') {
        continue;
      }
      if (isBuiltinName(decl.name)) {
        this.error(
          'E0225',
          `\`${decl.name}\` is a builtin and cannot be redeclared as a type`,
          decl.nameSpan,
          ['rename this type'],
        );
        continue;
      }
      if (this.structs.has(decl.name) || this.enums.has(decl.name)) {
        this.error(
          'E0216',
          `duplicate type declaration \`${decl.name}\``,
          decl.nameSpan,
          [`a type named \`${decl.name}\` is already declared`],
        );
        continue;
      }
      if (decl.kind === 'struct') {
        if (decl.fields.length === 0) {
          this.error(
            'E0224',
            `struct \`${decl.name}\` must declare at least one field`,
            decl.nameSpan,
          );
        }
        this.structs.set(decl.name, { decl, fields: new Map(), order: [] });
      } else {
        if (decl.variants.length === 0) {
          this.error(
            'E0224',
            `enum \`${decl.name}\` must declare at least one variant`,
            decl.nameSpan,
          );
        }
        this.enums.set(decl.name, { decl, variants: new Map(), order: [] });
      }
    }
  }

  private resolveMembers(): void {
    for (const info of this.structs.values()) {
      for (const field of info.decl.fields) {
        if (info.fields.has(field.name)) {
          this.error(
            'E0216',
            `duplicate field \`${field.name}\` in struct \`${info.decl.name}\``,
            field.nameSpan,
            ['each field in a struct must have a unique name'],
          );
          continue;
        }
        const type = this.resolveTypeExpr(field.type, 'value');
        const fieldInfo: FieldInfo = { name: field.name, type, decl: field };
        info.fields.set(field.name, fieldInfo);
        info.order.push(fieldInfo);
      }
    }
    for (const info of this.enums.values()) {
      for (const variant of info.decl.variants) {
        if (info.variants.has(variant.name)) {
          this.error(
            'E0216',
            `duplicate variant \`${variant.name}\` in enum \`${info.decl.name}\``,
            variant.nameSpan,
            ['each variant in an enum must have a unique name'],
          );
          continue;
        }
        const payload = variant.payload.map((type) => this.resolveTypeExpr(type, 'value'));
        const variantInfo: VariantInfo = {
          name: variant.name,
          payload,
          decl: variant,
        };
        info.variants.set(variant.name, variantInfo);
        info.order.push(variantInfo);
      }
    }
  }

  private resolveTypeExpr(typeExpr: TypeExpr, context: 'value' | 'return'): Type {
    if (typeExpr.kind === 'arrayType') {
      const element = this.resolveTypeExpr(typeExpr.element, 'value');
      if (element.kind === 'error') {
        return ERROR_TYPE;
      }
      return arrayOf(element);
    }
    switch (typeExpr.name) {
      case 'number':
        return NUMBER;
      case 'string':
        return STRING;
      case 'boolean':
        return BOOLEAN;
      case 'void':
        if (context === 'return') {
          return VOID;
        }
        this.error(
          'E0223',
          '`void` is only allowed as a function return type',
          typeExpr.span,
          ['use `number`, `string`, `boolean`, an array type, or a declared struct or enum here'],
        );
        return ERROR_TYPE;
      default: {
        if (this.structs.has(typeExpr.name)) {
          return structType(typeExpr.name);
        }
        if (this.enums.has(typeExpr.name)) {
          return enumType(typeExpr.name);
        }
        this.error('E0202', `unknown type \`${typeExpr.name}\``, typeExpr.span);
        return ERROR_TYPE;
      }
    }
  }

  private collectFunctions(program: Program): void {
    for (const decl of program.decls) {
      if (decl.kind !== 'fn') {
        continue;
      }
      if (isBuiltinName(decl.name)) {
        this.error(
          'E0225',
          `\`${decl.name}\` is a builtin and cannot be redeclared`,
          decl.nameSpan,
          ['rename this function'],
        );
        continue;
      }
      if (this.functions.has(decl.name)) {
        this.error(
          'E0216',
          `duplicate function \`${decl.name}\``,
          decl.nameSpan,
          [`a function named \`${decl.name}\` is already defined`],
        );
        continue;
      }
      const params = decl.params.map((param) => ({
        decl: param,
        type: this.resolveTypeExpr(param.type, 'value'),
      }));
      let returnType: Type;
      let returnTypeSpan: Span;
      if (decl.returnType !== null) {
        returnType = this.resolveTypeExpr(decl.returnType, 'return');
        returnTypeSpan = decl.returnType.span;
      } else {
        returnType = VOID;
        returnTypeSpan = decl.nameSpan;
      }
      this.functions.set(decl.name, { decl, params, returnType, returnTypeSpan });
    }
  }

  private checkMain(program: Program): void {
    const main = this.functions.get('main');
    if (main === undefined) {
      const first = program.decls[0];
      const span = first === undefined ? program.span : first.span;
      this.error('E0217', 'program must define `fn main()`', span, [
        'add `fn main() { ... }` as the entry point',
      ]);
      return;
    }
    if (main.params.length > 0) {
      this.error('E0217', '`main` cannot take parameters', main.params[0]!.decl.span, [
        'define `main` as `fn main() { ... }`',
      ]);
    }
    if (main.returnType.kind !== 'void' && main.returnType.kind !== 'error') {
      this.error('E0217', '`main` must return `void`', main.returnTypeSpan, [
        'remove the `-> ...` return type from `main`',
      ]);
    }
  }

  private pushScope(): void {
    this.scopes.push(new Map());
  }

  private popScope(): void {
    const scope = this.scopes.pop();
    if (scope === undefined) {
      return;
    }
    for (const local of scope.values()) {
      this.reportScopeLocal(local);
    }
  }

  private reportScopeLocal(local: LocalInfo): void {
    if (local.kind === 'let' && local.mutable && !local.mutated) {
      this.warning(
        'W0302',
        `variable \`${local.name}\` does not need to be mutable`,
        local.declaredSpan,
        ['remove `mut` or assign to the variable'],
      );
    }
    if (!local.used && !local.name.startsWith('_')) {
      const noun =
        local.kind === 'param'
          ? 'parameter'
          : local.kind === 'for'
            ? 'loop variable'
            : local.kind === 'match'
              ? 'pattern binding'
              : 'variable';
      this.warning(
        'W0301',
        `unused ${noun} \`${local.name}\``,
        local.declaredSpan,
        [`prefix it with \`_\` (for example \`_${local.name}\`) to silence this warning`],
      );
    }
  }

  private lookupLocal(name: string): LocalInfo | null {
    for (let index = this.scopes.length - 1; index >= 0; index -= 1) {
      const found = this.scopes[index]?.get(name);
      if (found !== undefined) {
        return found;
      }
    }
    return null;
  }

  private currentScope(): Scope {
    return this.scopes[this.scopes.length - 1]!;
  }

  private declareLocal(
    name: string,
    nameSpan: Span,
    type: Type,
    mutable: boolean,
    kind: LocalKind,
  ): LocalInfo | null {
    if (isBuiltinName(name)) {
      this.error(
        'E0225',
        `\`${name}\` is a builtin and cannot be redeclared or shadowed`,
        nameSpan,
        ['rename this binding'],
      );
      return null;
    }
    const scope = this.currentScope();
    if (scope.has(name)) {
      this.error(
        'E0216',
        `\`${name}\` is already declared in this scope`,
        nameSpan,
        ['a binding with this name already exists in the current scope'],
      );
      return null;
    }
    const local: LocalInfo = {
      name,
      type,
      mutable,
      kind,
      declaredSpan: nameSpan,
      used: false,
      mutated: false,
    };
    scope.set(name, local);
    return local;
  }

  private checkFunction(info: FunctionInfo): void {
    this.scopes = [];
    this.loopDepth = 0;
    this.currentReturn = info.returnType;
    this.pushScope();
    for (const param of info.params) {
      this.declareLocal(param.decl.name, param.decl.nameSpan, param.type, false, 'param');
    }
    const bodyType = this.checkBlock(info.decl.body, null);
    this.popScope();

    if (info.returnType.kind === 'error' || bodyType.kind === 'never' || bodyType.kind === 'error') {
      return;
    }

    if (info.returnType.kind === 'void') {
      if (bodyType.kind !== 'void') {
        this.error(
          'E0201',
          `expected \`void\`, found \`${typeToString(bodyType)}\``,
          info.decl.body.tail?.span ?? info.decl.body.span,
        );
      }
      return;
    }

    if (bodyType.kind === 'void') {
      const end = info.decl.body.span.end;
      const span: Span = {
        start: Math.max(info.decl.body.span.start, end - 1),
        end,
      };
      this.error(
        'E0211',
        `function \`${info.decl.name}\` must return a value of type \`${typeToString(info.returnType)}\` on all paths`,
        span,
        ['add a final expression or a `return` statement on every path'],
      );
      return;
    }

    if (!isAssignable(bodyType, info.returnType)) {
      this.error(
        'E0201',
        `expected \`${typeToString(info.returnType)}\`, found \`${typeToString(bodyType)}\``,
        info.decl.body.tail?.span ?? info.decl.body.span,
      );
    }
  }

  private checkBlock(block: Block, expected: Type | null): Type {
    this.pushScope();
    let diverged = false;
    let unreachableReported = false;

    for (const stmt of block.statements) {
      if (diverged && !unreachableReported) {
        this.warning('W0303', 'unreachable code', stmt.span, [
          'any statements after this point are never executed',
        ]);
        unreachableReported = true;
      }
      const stmtType = this.checkStmt(stmt);
      if (stmtType.kind === 'never') {
        diverged = true;
      }
    }

    let result: Type;
    if (block.tail !== null) {
      if (diverged && !unreachableReported) {
        this.warning('W0303', 'unreachable expression', block.tail.span, [
          'any code after this point is never executed',
        ]);
      }
      const tailType = this.checkExpr(block.tail, expected ?? undefined);
      result = diverged ? NEVER : tailType;
    } else {
      result = diverged ? NEVER : VOID;
    }

    this.popScope();
    return result;
  }

  private checkStmt(stmt: Stmt): Type {
    switch (stmt.kind) {
      case 'let':
        return this.checkLet(stmt);
      case 'return':
        return this.checkReturn(stmt);
      case 'break':
      case 'continue':
        if (this.loopDepth === 0) {
          this.error(
            'E0215',
            `\`${stmt.kind}\` can only be used inside a loop`,
            stmt.span,
            ['this statement is not inside a `while` or `for` loop'],
          );
          return ERROR_TYPE;
        }
        return NEVER;
      case 'exprStmt': {
        const type = this.checkExpr(stmt.expr);
        return type.kind === 'never' ? NEVER : VOID;
      }
    }
  }

  private checkLet(stmt: Extract<Stmt, { kind: 'let' }>): Type {
    let declaredType: Type | null = null;
    if (stmt.typeAnnotation !== null) {
      declaredType = this.resolveTypeExpr(stmt.typeAnnotation, 'value');
    }

    const initType = this.checkExpr(
      stmt.init,
      declaredType !== null && declaredType.kind !== 'error' ? declaredType : undefined,
    );

    let variableType: Type;
    if (initType.kind === 'void' && declaredType?.kind !== 'error') {
      this.error(
        'E0223',
        `cannot bind a \`void\` value to \`${stmt.name}\``,
        stmt.init.span,
        ['`let` initializers must produce a value'],
      );
      variableType = ERROR_TYPE;
    } else if (declaredType !== null) {
      variableType = declaredType;
    } else {
      variableType = initType;
    }

    this.declareLocal(stmt.name, stmt.nameSpan, variableType, stmt.mutable, 'let');
    return initType.kind === 'never' ? NEVER : VOID;
  }

  private checkReturn(stmt: Extract<Stmt, { kind: 'return' }>): Type {
    if (stmt.value === null) {
      if (this.currentReturn.kind !== 'void' && this.currentReturn.kind !== 'error') {
        this.error(
          'E0201',
          `missing return value: expected \`${typeToString(this.currentReturn)}\``,
          stmt.span,
          ['add a value after `return`, or change the function to return `void`'],
        );
      }
      return NEVER;
    }

    if (this.currentReturn.kind === 'void') {
      this.checkExpr(stmt.value);
      this.error(
        'E0201',
        'cannot return a value from a function that returns `void`',
        stmt.value.span,
        ['write `return;` or give the function a non-void return type'],
      );
      return NEVER;
    }

    if (this.currentReturn.kind === 'error') {
      this.checkExpr(stmt.value);
      return NEVER;
    }

    this.checkExpr(stmt.value, this.currentReturn);
    return NEVER;
  }

  private checkExpr(expr: Expr, expected?: Type): Type {
    const actual = this.inferExpr(expr, expected);
    let result: Type;
    if (expected === undefined || expected.kind === 'error') {
      result = actual;
    } else if (isAssignable(actual, expected)) {
      result = actual;
    } else {
      this.error(
        'E0201',
        `expected \`${typeToString(expected)}\`, found \`${typeToString(actual)}\``,
        expr.span,
      );
      result = expected;
    }
    this.types.set(expr, result);
    return result;
  }

  private inferExpr(expr: Expr, expected?: Type): Type {
    switch (expr.kind) {
      case 'number':
        return NUMBER;
      case 'string':
        return STRING;
      case 'boolean':
        return BOOLEAN;
      case 'identifier':
        return this.inferIdentifier(expr);
      case 'array':
        return this.inferArray(expr, expected);
      case 'structLiteral':
        return this.inferStructLiteral(expr);
      case 'enumVariant':
        return this.inferEnumVariant(expr);
      case 'call':
        return this.inferCall(expr);
      case 'field':
        return this.inferField(expr);
      case 'index':
        return this.inferIndex(expr);
      case 'unary':
        return this.inferUnary(expr);
      case 'binary':
        return this.inferBinary(expr);
      case 'assign':
        return this.inferAssign(expr);
      case 'if':
        return this.inferIf(expr, expected ?? null);
      case 'while':
        return this.inferWhile(expr);
      case 'forRange':
        return this.inferForRange(expr);
      case 'forEach':
        return this.inferForEach(expr);
      case 'match':
        return this.inferMatch(expr, expected ?? null);
      case 'block':
        return this.checkBlock(expr.block, expected ?? null);
    }
  }

  private reportNameNotValue(name: string, span: Span): void {
    if (isBuiltinName(name)) {
      this.error('E0226', `builtin \`${name}\` can only be used in a call`, span);
      return;
    }
    if (this.functions.has(name)) {
      this.error(
        'E0226',
        `function \`${name}\` can only be used in a call`,
        span,
        ['functions are not first-class values in TiedScript'],
      );
      return;
    }
    if (this.structs.has(name)) {
      this.error('E0226', `struct \`${name}\` cannot be used as a value`, span, [
        `write a struct literal such as \`${name} { ... }\``,
      ]);
      return;
    }
    if (this.enums.has(name)) {
      this.error('E0226', `enum \`${name}\` cannot be used as a value`, span, [
        `write an enum variant such as \`${name}::Variant\``,
      ]);
      return;
    }
    this.error('E0200', `unknown name \`${name}\``, span, [
      'no variable, function, builtin, or type with this name is in scope',
    ]);
  }

  private inferIdentifier(expr: IdentifierExpr): Type {
    const local = this.lookupLocal(expr.name);
    if (local !== null) {
      local.used = true;
      return local.type;
    }
    this.reportNameNotValue(expr.name, expr.span);
    return ERROR_TYPE;
  }

  private inferArray(expr: ArrayLiteral, expected?: Type): Type {
    const expectedArray = expected !== undefined && expected.kind === 'array' ? expected : null;

    if (expr.elements.length === 0) {
      if (expectedArray !== null) {
        if (expectedArray.element.kind === 'error') {
          return ERROR_TYPE;
        }
        return arrayOf(expectedArray.element);
      }
      this.error(
        'E0222',
        'cannot infer the element type of an empty array literal',
        expr.span,
        ['add a type annotation, for example `let xs: number[] = []`'],
      );
      return ERROR_TYPE;
    }

    let sawNever = false;

    if (expectedArray !== null) {
      let anyError = false;
      for (const element of expr.elements) {
        const elementType = this.checkExpr(
          element,
          expectedArray.element.kind === 'error' ? undefined : expectedArray.element,
        );
        if (elementType.kind === 'never') {
          sawNever = true;
        }
        if (elementType.kind === 'error') {
          anyError = true;
        }
      }
      if (sawNever) {
        return NEVER;
      }
      if (anyError) {
        return ERROR_TYPE;
      }
      return arrayOf(expectedArray.element);
    }

    let elementType: Type | null = null;
    let anyError = false;
    for (const element of expr.elements) {
      const current = this.checkExpr(element);
      if (current.kind === 'never') {
        sawNever = true;
        continue;
      }
      if (current.kind === 'error') {
        anyError = true;
        continue;
      }
      if (elementType === null) {
        elementType = current;
      } else {
        elementType = this.unify(
          elementType,
          current,
          element.span,
          'array elements have incompatible types',
        );
      }
    }

    if (sawNever) {
      return NEVER;
    }
    if (anyError || elementType === null) {
      return ERROR_TYPE;
    }
    return arrayOf(elementType);
  }

  private inferStructLiteral(expr: StructLiteral): Type {
    const info = this.structs.get(expr.name);
    if (info === undefined) {
      for (const field of expr.fields) {
        this.checkExpr(field.value);
      }
      if (this.enums.has(expr.name)) {
        this.error('E0208', `\`${expr.name}\` is an enum, not a struct`, expr.nameSpan, [
          'enum values are constructed with `Enum::Variant(...)`',
        ]);
      } else {
        this.error('E0200', `unknown struct \`${expr.name}\``, expr.nameSpan);
      }
      return ERROR_TYPE;
    }

    const seen = new Set<string>();
    for (const field of expr.fields) {
      const fieldInfo = info.fields.get(field.name);
      if (fieldInfo === undefined) {
        this.error(
          'E0207',
          `struct \`${info.decl.name}\` has no field \`${field.name}\``,
          field.nameSpan,
          info.order.length > 0
            ? [`available fields: ${info.order.map((item) => `\`${item.name}\``).join(', ')}`]
            : undefined,
        );
        this.checkExpr(field.value);
        continue;
      }
      const expectedField = fieldInfo.type.kind === 'error' ? undefined : fieldInfo.type;
      if (seen.has(field.name)) {
        this.error(
          'E0208',
          `field \`${field.name}\` is specified more than once`,
          field.nameSpan,
          ['remove the duplicate field from the struct literal'],
        );
        this.checkExpr(field.value, expectedField);
        continue;
      }
      seen.add(field.name);
      this.checkExpr(field.value, expectedField);
    }

    const missing = info.order.filter((field) => !seen.has(field.name));
    if (missing.length > 0) {
      const label = missing.length === 1 ? 'field' : 'fields';
      this.error(
        'E0208',
        `missing ${label} ${missing.map((field) => `\`${field.name}\``).join(', ')} in \`${info.decl.name}\` literal`,
        expr.nameSpan,
        [`all fields must be provided: ${info.order.map((field) => `\`${field.name}\``).join(', ')}`],
      );
    }

    return structType(info.decl.name);
  }

  private inferEnumVariant(expr: EnumVariantExpr): Type {
    const info = this.enums.get(expr.enumName);
    if (info === undefined) {
      for (const arg of expr.args) {
        this.checkExpr(arg);
      }
      if (this.structs.has(expr.enumName)) {
        this.error('E0221', `\`${expr.enumName}\` is a struct, not an enum`, expr.enumNameSpan, [
          'construct struct values with a struct literal',
        ]);
      } else {
        this.error('E0200', `unknown enum \`${expr.enumName}\``, expr.enumNameSpan);
      }
      return ERROR_TYPE;
    }

    const variant = info.variants.get(expr.variantName);
    if (variant === undefined) {
      for (const arg of expr.args) {
        this.checkExpr(arg);
      }
      this.error(
        'E0221',
        `enum \`${info.decl.name}\` has no variant \`${expr.variantName}\``,
        expr.variantSpan,
        info.order.length > 0
          ? [`available variants: ${info.order.map((item) => `\`${item.name}\``).join(', ')}`]
          : undefined,
      );
      return ERROR_TYPE;
    }

    if (variant.payload.length === 0 && expr.hasParens) {
      this.error(
        'E0205',
        `unit variant \`${info.decl.name}::${variant.name}\` takes no arguments`,
        expr.span,
        [`write \`${info.decl.name}::${variant.name}\` without parentheses`],
      );
      for (const arg of expr.args) {
        this.checkExpr(arg);
      }
      return ERROR_TYPE;
    }

    let hasError = false;
    let sawNever = false;
    if (expr.args.length !== variant.payload.length) {
      this.error(
        'E0205',
        `variant \`${info.decl.name}::${variant.name}\` expects ${variant.payload.length} argument${variant.payload.length === 1 ? '' : 's'}, found ${expr.args.length}`,
        expr.span,
        [
          `signature: \`${info.decl.name}::${variant.name}(${variant.payload.map(typeToString).join(', ')})\``,
        ],
      );
      hasError = true;
    }

    for (let index = 0; index < expr.args.length; index += 1) {
      const arg = expr.args[index]!;
      const payloadType = index < variant.payload.length ? variant.payload[index] : undefined;
      const argType = this.checkExpr(
        arg,
        payloadType !== undefined && payloadType.kind !== 'error' ? payloadType : undefined,
      );
      if (argType.kind === 'never') {
        sawNever = true;
      }
      if (argType.kind === 'error') {
        hasError = true;
      }
    }

    if (sawNever) {
      return NEVER;
    }
    if (hasError) {
      return ERROR_TYPE;
    }
    return enumType(info.decl.name);
  }

  private inferCall(expr: CallExpr): Type {
    const callee = expr.callee;
    if (callee.kind !== 'identifier') {
      this.checkExpr(callee);
      for (const arg of expr.args) {
        this.checkExpr(arg);
      }
      this.error('E0206', 'only named functions can be called', callee.span, [
        'method calls and function values are not supported',
      ]);
      return ERROR_TYPE;
    }

    const name = callee.name;
    const local = this.lookupLocal(name);
    if (local !== null) {
      local.used = true;
      for (const arg of expr.args) {
        this.checkExpr(arg);
      }
      this.error('E0206', `\`${name}\` is not a function`, callee.span, [
        'only top-level functions and the builtins `print` and `panic` can be called',
      ]);
      return ERROR_TYPE;
    }

    if (name === 'print') {
      return this.inferPrint(expr);
    }
    if (name === 'panic') {
      return this.inferPanic(expr);
    }

    const fn = this.functions.get(name);
    if (fn === undefined) {
      for (const arg of expr.args) {
        this.checkExpr(arg);
      }
      if (this.structs.has(name) || this.enums.has(name)) {
        this.error('E0226', `type \`${name}\` is not callable`, callee.span, [
          this.structs.has(name)
            ? `construct values with \`${name} { ... }\``
            : `construct values with \`${name}::Variant(...)\``,
        ]);
      } else {
        this.error('E0200', `unknown function \`${name}\``, callee.span);
      }
      return ERROR_TYPE;
    }

    let hasError = false;
    let sawNever = false;
    for (let index = 0; index < expr.args.length; index += 1) {
      const arg = expr.args[index]!;
      const paramType = index < fn.params.length ? fn.params[index]!.type : undefined;
      const argType = this.checkExpr(
        arg,
        paramType !== undefined && paramType.kind !== 'error' ? paramType : undefined,
      );
      if (argType.kind === 'never') {
        sawNever = true;
      }
      if (argType.kind === 'error') {
        hasError = true;
      }
    }

    if (expr.args.length !== fn.params.length) {
      this.error(
        'E0205',
        `function \`${name}\` expects ${fn.params.length} argument${fn.params.length === 1 ? '' : 's'}, found ${expr.args.length}`,
        expr.span,
        [
          `signature: \`fn ${name}(${fn.params.map((param) => `${param.decl.name}: ${typeToString(param.type)}`).join(', ')})${fn.returnType.kind === 'void' ? '' : ` -> ${typeToString(fn.returnType)}`}\``,
        ],
      );
      hasError = true;
    }

    if (sawNever) {
      return NEVER;
    }
    if (hasError || fn.returnType.kind === 'error') {
      return ERROR_TYPE;
    }
    return fn.returnType;
  }

  private inferPrint(expr: CallExpr): Type {
    let hasError = false;
    let sawNever = false;
    if (expr.args.length !== 1) {
      this.error(
        'E0205',
        `builtin \`print\` expects 1 argument, found ${expr.args.length}`,
        expr.span,
        ['signature: `print(value: number | string | boolean) -> void`'],
      );
      hasError = true;
    }
    for (const arg of expr.args) {
      const argType = this.checkExpr(arg);
      if (argType.kind === 'never') {
        sawNever = true;
        continue;
      }
      if (argType.kind === 'error') {
        hasError = true;
        continue;
      }
      if (argType.kind !== 'number' && argType.kind !== 'string' && argType.kind !== 'boolean') {
        this.error(
          'E0201',
          `\`print\` only supports \`number\`, \`string\`, and \`boolean\`, found \`${typeToString(argType)}\``,
          arg.span,
          ['aggregate values must be destructured or formatted before printing'],
        );
        hasError = true;
      }
    }
    if (sawNever) {
      return NEVER;
    }
    return hasError ? ERROR_TYPE : VOID;
  }

  private inferPanic(expr: CallExpr): Type {
    if (expr.args.length !== 1) {
      this.error(
        'E0205',
        `builtin \`panic\` expects 1 argument, found ${expr.args.length}`,
        expr.span,
        ['signature: `panic(message: string) -> never`'],
      );
    }
    for (let index = 0; index < expr.args.length; index += 1) {
      this.checkExpr(expr.args[index]!, index === 0 ? STRING : undefined);
    }
    return NEVER;
  }

  private inferField(expr: FieldAccessExpr): Type {
    const objectType = this.checkExpr(expr.object);
    if (objectType.kind === 'never') {
      return NEVER;
    }
    return this.fieldType(objectType, expr.field, expr.fieldSpan, 'read');
  }

  private fieldType(
    objectType: Type,
    field: string,
    span: Span,
    mode: 'read' | 'write',
  ): Type {
    switch (objectType.kind) {
      case 'error':
        return ERROR_TYPE;
      case 'never':
        return NEVER;
      case 'array':
        if (field === 'length') {
          if (mode === 'write') {
            this.error(
              'E0220',
              "cannot assign to an array's `length`",
              span,
              ['arrays have a fixed length in TiedScript'],
            );
            return ERROR_TYPE;
          }
          return NUMBER;
        }
        this.error('E0207', `arrays have no field \`${field}\``, span, [
          'the only field available on an array is `length`',
        ]);
        return ERROR_TYPE;
      case 'struct': {
        const info = this.structs.get(objectType.name);
        const fieldInfo = info?.fields.get(field);
        if (info === undefined || fieldInfo === undefined) {
          this.error(
            'E0207',
            `struct \`${objectType.name}\` has no field \`${field}\``,
            span,
            info !== undefined && info.order.length > 0
              ? [`available fields: ${info.order.map((item) => `\`${item.name}\``).join(', ')}`]
              : undefined,
          );
          return ERROR_TYPE;
        }
        return fieldInfo.type;
      }
      default:
        this.error(
          'E0219',
          `type \`${typeToString(objectType)}\` has no fields`,
          span,
          ['field access is only supported on structs and arrays'],
        );
        return ERROR_TYPE;
    }
  }

  private inferIndex(expr: IndexExpr): Type {
    const objectType = this.checkExpr(expr.object);
    const indexType = this.checkExpr(expr.index, NUMBER);
    if (objectType.kind === 'never' || indexType.kind === 'never') {
      return NEVER;
    }
    if (objectType.kind === 'error') {
      return ERROR_TYPE;
    }
    if (objectType.kind !== 'array') {
      this.error(
        'E0214',
        `only arrays can be indexed, found \`${typeToString(objectType)}\``,
        expr.object.span,
        ['indexing requires an array and a numeric index'],
      );
      return ERROR_TYPE;
    }
    if (objectType.element.kind === 'error') {
      return ERROR_TYPE;
    }
    return objectType.element.kind === 'never' ? NEVER : objectType.element;
  }

  private inferUnary(expr: UnaryExpr): Type {
    const operandType = this.checkExpr(expr.operand);
    if (operandType.kind === 'error') {
      return ERROR_TYPE;
    }
    if (operandType.kind === 'never') {
      return NEVER;
    }
    if (expr.op === '-') {
      if (operandType.kind !== 'number') {
        this.error(
          'E0209',
          `unary \`-\` requires a \`number\` operand, found \`${typeToString(operandType)}\``,
          expr.span,
        );
        return ERROR_TYPE;
      }
      return NUMBER;
    }
    if (operandType.kind !== 'boolean') {
      this.error(
        'E0209',
        `unary \`!\` requires a \`boolean\` operand, found \`${typeToString(operandType)}\``,
        expr.span,
      );
      return ERROR_TYPE;
    }
    return BOOLEAN;
  }

  private inferBinary(expr: BinaryExpr): Type {
    const left = this.checkExpr(expr.left);
    const right = this.checkExpr(expr.right);
    return this.binaryResult(expr, left, right);
  }

  private binaryResult(expr: BinaryExpr, left: Type, right: Type): Type {
    if (left.kind === 'error' || right.kind === 'error') {
      return ERROR_TYPE;
    }
    const leftNever = left.kind === 'never';
    const rightNever = right.kind === 'never';
    const op = expr.op;

    switch (op) {
      case '&&':
      case '||': {
        const leftBad = !leftNever && left.kind !== 'boolean';
        const rightBad = !rightNever && right.kind !== 'boolean';
        if (leftBad || rightBad) {
          this.error(
            'E0209',
            `operator \`${op}\` requires \`boolean\` operands, found \`${typeToString(left)}\` and \`${typeToString(right)}\``,
            expr.span,
          );
          return ERROR_TYPE;
        }
        return leftNever ? NEVER : BOOLEAN;
      }
      case '==':
      case '!=': {
        const leftPrimitive = leftNever || isPrimitiveType(left);
        const rightPrimitive = rightNever || isPrimitiveType(right);
        if (!leftPrimitive || !rightPrimitive) {
          const culprit = !leftPrimitive ? left : right;
          this.error(
            'E0209',
            `operator \`${op}\` is not supported for \`${typeToString(culprit)}\``,
            expr.span,
            ['equality is only defined for primitive values of the same type (`number`, `string`, or `boolean`)'],
          );
          return ERROR_TYPE;
        }
        if (!leftNever && !rightNever && left.kind !== right.kind) {
          this.error(
            'E0209',
            `operator \`${op}\` cannot compare \`${typeToString(left)}\` with \`${typeToString(right)}\``,
            expr.span,
            ['both operands of an equality check must have the same type'],
          );
          return ERROR_TYPE;
        }
        return leftNever || rightNever ? NEVER : BOOLEAN;
      }
      case '<':
      case '<=':
      case '>':
      case '>=': {
        const leftBad = !leftNever && left.kind !== 'number';
        const rightBad = !rightNever && right.kind !== 'number';
        if (leftBad || rightBad) {
          this.error(
            'E0209',
            `operator \`${op}\` requires \`number\` operands, found \`${typeToString(left)}\` and \`${typeToString(right)}\``,
            expr.span,
          );
          return ERROR_TYPE;
        }
        return leftNever || rightNever ? NEVER : BOOLEAN;
      }
      case '+': {
        const leftBad = !leftNever && left.kind !== 'number' && left.kind !== 'string';
        const rightBad = !rightNever && right.kind !== 'number' && right.kind !== 'string';
        if (leftBad || rightBad) {
          this.error(
            'E0209',
            `operator \`+\` is not defined for \`${typeToString(left)}\` and \`${typeToString(right)}\``,
            expr.span,
            ['`+` works on two numbers or two strings'],
          );
          return ERROR_TYPE;
        }
        if (!leftNever && !rightNever && left.kind !== right.kind) {
          this.error(
            'E0209',
            `operator \`+\` cannot combine \`${typeToString(left)}\` and \`${typeToString(right)}\``,
            expr.span,
            ['`+` works on two numbers or two strings; convert values explicitly instead of relying on coercion'],
          );
          return ERROR_TYPE;
        }
        if (leftNever || rightNever) {
          return NEVER;
        }
        return left.kind === 'string' ? STRING : NUMBER;
      }
      case '-':
      case '*':
      case '/':
      case '%': {
        const leftBad = !leftNever && left.kind !== 'number';
        const rightBad = !rightNever && right.kind !== 'number';
        if (leftBad || rightBad) {
          this.error(
            'E0209',
            `operator \`${op}\` requires \`number\` operands, found \`${typeToString(left)}\` and \`${typeToString(right)}\``,
            expr.span,
          );
          return ERROR_TYPE;
        }
        return leftNever || rightNever ? NEVER : NUMBER;
      }
    }
  }

  private inferAssign(expr: AssignExpr): Type {
    const target = this.resolveAssignTarget(expr.target);
    if (target.root !== null && !target.root.mutable) {
      this.error(
        'E0203',
        `cannot assign to immutable binding \`${target.root.name}\``,
        expr.target.span,
        [immutableNote(target.root.kind)],
      );
    }

    if (expr.op === '=') {
      const targetTypeIsKnown =
        target.type.kind !== 'error' && target.type.kind !== 'void' && target.type.kind !== 'never';
      const valueType = this.checkExpr(
        expr.value,
        targetTypeIsKnown ? target.type : undefined,
      );
      if (valueType.kind === 'never') {
        return NEVER;
      }
      if (target.type.kind === 'error' || target.type.kind === 'void') {
        return ERROR_TYPE;
      }
      return VOID;
    }

    const targetOk =
      target.type.kind === 'number' ||
      target.type.kind === 'error' ||
      target.type.kind === 'never';
    const valueType = this.checkExpr(
      expr.value,
      target.type.kind === 'number' ? NUMBER : undefined,
    );
    if (!targetOk) {
      this.error(
        'E0209',
        `compound assignment \`${expr.op}\` requires a \`number\` target, found \`${typeToString(target.type)}\``,
        expr.opSpan,
        ['compound assignment operators are only defined for numbers; write the assignment explicitly'],
      );
    }
    if (valueType.kind === 'never' || target.type.kind === 'never') {
      return NEVER;
    }
    if (target.type.kind === 'error' || !targetOk || valueType.kind === 'error') {
      return ERROR_TYPE;
    }
    return VOID;
  }

  private resolveAssignTarget(expr: Expr): AssignTarget {
    switch (expr.kind) {
      case 'identifier': {
        const local = this.lookupLocal(expr.name);
        if (local === null) {
          this.reportAssignNonLocal(expr.name, expr.span);
          this.types.set(expr, ERROR_TYPE);
          return { type: ERROR_TYPE, root: null };
        }
        local.used = true;
        if (local.mutable) {
          local.mutated = true;
        }
        this.types.set(expr, local.type);
        return { type: local.type, root: local };
      }
      case 'field': {
        const base = this.resolveAssignTarget(expr.object);
        const type = this.fieldType(base.type, expr.field, expr.fieldSpan, 'write');
        this.types.set(expr, type);
        return { type, root: base.root };
      }
      case 'index': {
        const base = this.resolveAssignTarget(expr.object);
        const indexType = this.checkExpr(expr.index, NUMBER);
        let type: Type;
        if (base.type.kind === 'never' || indexType.kind === 'never') {
          type = NEVER;
        } else if (base.type.kind === 'error') {
          type = ERROR_TYPE;
        } else if (base.type.kind !== 'array') {
          this.error(
            'E0214',
            `only arrays can be indexed, found \`${typeToString(base.type)}\``,
            expr.object.span,
            ['indexing requires an array and a numeric index'],
          );
          type = ERROR_TYPE;
        } else {
          type = base.type.element.kind === 'error' ? ERROR_TYPE : base.type.element;
        }
        this.types.set(expr, type);
        return { type, root: base.root };
      }
      default: {
        const type = this.checkExpr(expr);
        this.error('E0220', 'invalid assignment target', expr.span, [
          'assignments can target variables, struct fields, or array elements',
        ]);
        return { type, root: null };
      }
    }
  }

  private reportAssignNonLocal(name: string, span: Span): void {
    if (isBuiltinName(name)) {
      this.error('E0220', `cannot assign to builtin \`${name}\``, span);
      return;
    }
    if (this.functions.has(name)) {
      this.error('E0220', `cannot assign to function \`${name}\``, span);
      return;
    }
    if (this.structs.has(name) || this.enums.has(name)) {
      this.error('E0220', `cannot assign to type \`${name}\``, span);
      return;
    }
    this.error('E0200', `unknown name \`${name}\``, span, [
      'no variable with this name is in scope',
    ]);
  }

  private unify(left: Type, right: Type, span: Span, context: string): Type {
    if (left.kind === 'error') {
      return right;
    }
    if (right.kind === 'error') {
      return left;
    }
    if (left.kind === 'never') {
      return right;
    }
    if (right.kind === 'never') {
      return left;
    }
    if (sameType(left, right)) {
      return left;
    }
    this.error(
      'E0201',
      `${context}: expected \`${typeToString(left)}\`, found \`${typeToString(right)}\``,
      span,
    );
    return left;
  }

  private inferIf(expr: IfExpr, expected: Type | null): Type {
    const conditionType = this.checkExpr(expr.condition, BOOLEAN);

    if (expr.elseBranch === null) {
      const thenType = this.checkBlock(expr.thenBranch, null);
      let invalidBody = false;
      if (
        thenType.kind !== 'void' &&
        thenType.kind !== 'never' &&
        thenType.kind !== 'error'
      ) {
        this.error(
          'E0201',
          `an \`if\` without \`else\` must have type \`void\`, but its body has type \`${typeToString(thenType)}\``,
          expr.thenBranch.tail?.span ?? expr.thenBranch.span,
          ['add an `else` branch if this expression should produce a value'],
        );
        invalidBody = true;
      }
      if (conditionType.kind === 'never') {
        return NEVER;
      }
      return invalidBody ? ERROR_TYPE : VOID;
    }

    const thenType = this.checkBlock(expr.thenBranch, expected);
    const elseType =
      expr.elseBranch.kind === 'block'
        ? this.checkBlock(expr.elseBranch, expected)
        : this.checkExpr(expr.elseBranch, expected ?? undefined);

    if (conditionType.kind === 'never') {
      return NEVER;
    }
    if (thenType.kind === 'error') {
      return elseType;
    }
    if (elseType.kind === 'error') {
      return thenType;
    }
    if (thenType.kind === 'never') {
      return elseType;
    }
    if (elseType.kind === 'never') {
      return thenType;
    }
    if (!sameType(thenType, elseType)) {
      this.error(
        'E0201',
        `\`if\` branches have incompatible types: \`${typeToString(thenType)}\` and \`${typeToString(elseType)}\``,
        expr.elseBranch.span,
        ['both branches must produce the same type'],
      );
      return thenType;
    }
    return thenType;
  }

  private inferWhile(expr: WhileExpr): Type {
    this.loopDepth += 1;
    const conditionType = this.checkExpr(expr.condition, BOOLEAN);
    const bodyType = this.checkBlock(expr.body, null);
    this.loopDepth -= 1;

    if (
      bodyType.kind !== 'void' &&
      bodyType.kind !== 'never' &&
      bodyType.kind !== 'error'
    ) {
      this.error(
        'E0201',
        `loop body must have type \`void\`, found \`${typeToString(bodyType)}\``,
        expr.body.tail?.span ?? expr.body.span,
        ['end the loop body with a statement terminated by `;` or remove the trailing expression'],
      );
    }
    return conditionType.kind === 'never' ? NEVER : VOID;
  }

  private inferForRange(expr: ForRangeExpr): Type {
    const startType = this.checkExpr(expr.start, NUMBER);
    const endType = this.checkExpr(expr.end, NUMBER);

    this.pushScope();
    this.declareLocal(expr.binding, expr.bindingSpan, NUMBER, false, 'for');
    this.loopDepth += 1;
    const bodyType = this.checkBlock(expr.body, null);
    this.loopDepth -= 1;
    this.popScope();

    this.checkLoopBody(bodyType, expr.body);
    if (startType.kind === 'never' || endType.kind === 'never') {
      return NEVER;
    }
    return VOID;
  }

  private inferForEach(expr: ForEachExpr): Type {
    const iterableType = this.checkExpr(expr.iterable);
    let elementType: Type = ERROR_TYPE;

    if (iterableType.kind === 'array') {
      if (iterableType.element.kind !== 'error') {
        elementType = iterableType.element;
      }
    } else if (
      iterableType.kind !== 'error' &&
      iterableType.kind !== 'never'
    ) {
      this.error(
        'E0214',
        `\`for\` loops iterate over arrays or numeric ranges, found \`${typeToString(iterableType)}\``,
        expr.iterable.span,
        ['write `for item in array { ... }` or `for index in start..end { ... }`'],
      );
    }

    this.pushScope();
    this.declareLocal(expr.binding, expr.bindingSpan, elementType, false, 'for');
    this.loopDepth += 1;
    const bodyType = this.checkBlock(expr.body, null);
    this.loopDepth -= 1;
    this.popScope();

    this.checkLoopBody(bodyType, expr.body);
    return iterableType.kind === 'never' ? NEVER : VOID;
  }

  private checkLoopBody(bodyType: Type, body: Block): void {
    if (bodyType.kind !== 'void' && bodyType.kind !== 'never' && bodyType.kind !== 'error') {
      this.error(
        'E0201',
        `loop body must have type \`void\`, found \`${typeToString(bodyType)}\``,
        body.tail?.span ?? body.span,
        ['end the loop body with a statement terminated by `;` or remove the trailing expression'],
      );
    }
  }

  private inferMatch(expr: MatchExpr, expected: Type | null): Type {
    const scrutineeType = this.checkExpr(expr.scrutinee);
    if (scrutineeType.kind === 'error') {
      return ERROR_TYPE;
    }
    if (scrutineeType.kind !== 'enum') {
      this.error(
        'E0218',
        `\`match\` requires an enum value, found \`${typeToString(scrutineeType)}\``,
        expr.scrutinee.span,
        ['`match` expressions only support declared enum types'],
      );
      return ERROR_TYPE;
    }
    const enumInfo = this.enums.get(scrutineeType.name);
    if (enumInfo === undefined) {
      return ERROR_TYPE;
    }

    const covered = new Set<string>();
    let wildcardSeen = false;
    let resultType: Type | null = null;
    let sawError = false;

    for (const arm of expr.arms) {
      const pattern = arm.pattern;

      if (wildcardSeen) {
        this.error(
          'E0213',
          'unreachable match arm: `_` already covers every value',
          pattern.span,
          ['remove this arm or move it before the `_` arm'],
        );
      }

      if (pattern.kind === 'wildcardPattern') {
        wildcardSeen = true;
        const armType = this.checkExpr(arm.body, expected ?? undefined);
        if (armType.kind === 'never') {
          continue;
        }
        if (armType.kind === 'error') {
          sawError = true;
          continue;
        }
        resultType =
          resultType === null
            ? armType
            : this.unify(resultType, armType, arm.body.span, '`match` arms have incompatible types');
        continue;
      }

      const sameEnum = pattern.enumName === enumInfo.decl.name;
      if (!sameEnum) {
        this.error(
          'E0218',
          `pattern matches enum \`${pattern.enumName}\`, but the scrutinee has type \`${enumInfo.decl.name}\``,
          pattern.enumNameSpan,
          [`use \`${enumInfo.decl.name}::...\` variants or a \`_\` wildcard`],
        );
      }
      const variant = sameEnum ? enumInfo.variants.get(pattern.variantName) : undefined;
      if (sameEnum && variant === undefined) {
        this.error(
          'E0221',
          `enum \`${enumInfo.decl.name}\` has no variant \`${pattern.variantName}\``,
          pattern.variantSpan,
          enumInfo.order.length > 0
            ? [`available variants: ${enumInfo.order.map((item) => `\`${item.name}\``).join(', ')}`]
            : undefined,
        );
      }

      if (sameEnum && variant !== undefined && !wildcardSeen) {
        if (covered.has(pattern.variantName)) {
          this.error(
            'E0213',
            `unreachable match arm: variant \`${enumInfo.decl.name}::${pattern.variantName}\` is already covered`,
            pattern.span,
            ['remove this duplicate arm'],
          );
        } else {
          covered.add(pattern.variantName);
        }
      }

      if (variant !== undefined) {
        if (variant.payload.length === 0) {
          if (pattern.bindings.length > 0) {
            this.error(
              'E0218',
              `unit variant \`${enumInfo.decl.name}::${variant.name}\` binds no payload, but the pattern has ${pattern.bindings.length} binding${pattern.bindings.length === 1 ? '' : 's'}`,
              pattern.span,
              [`write \`${enumInfo.decl.name}::${variant.name}\` without parentheses`],
            );
          }
        } else if (pattern.bindings.length !== variant.payload.length) {
          this.error(
            'E0218',
            `variant \`${enumInfo.decl.name}::${variant.name}\` has ${variant.payload.length} payload field${variant.payload.length === 1 ? '' : 's'}, but the pattern binds ${pattern.bindings.length}`,
            pattern.span,
            [
              `expected pattern: \`${enumInfo.decl.name}::${variant.name}(${variant.payload.map(() => '_').join(', ')})\``,
            ],
          );
        }
      }

      this.pushScope();
      for (let index = 0; index < pattern.bindings.length; index += 1) {
        const binding = pattern.bindings[index]!;
        if (binding.name === '_') {
          continue;
        }
        let bindingType: Type = ERROR_TYPE;
        if (variant !== undefined && index < variant.payload.length) {
          const payloadType = variant.payload[index]!;
          bindingType = payloadType.kind === 'error' ? ERROR_TYPE : payloadType;
        }
        this.declareLocal(binding.name, binding.span, bindingType, false, 'match');
      }
      const armType = this.checkExpr(arm.body, expected ?? undefined);
      this.popScope();

      if (armType.kind === 'never') {
        continue;
      }
      if (armType.kind === 'error') {
        sawError = true;
        continue;
      }
      resultType =
        resultType === null
          ? armType
          : this.unify(resultType, armType, arm.body.span, '`match` arms have incompatible types');
    }

    if (!wildcardSeen) {
      const missing = enumInfo.order.filter((variant) => !covered.has(variant.name));
      if (missing.length > 0) {
        this.error(
          'E0212',
          `non-exhaustive match: missing ${missing.map((variant) => `\`${enumInfo.decl.name}::${variant.name}\``).join(', ')}`,
          expr.span,
          ['add the missing arm(s) or a `_` wildcard arm'],
        );
      }
    }

    if (resultType !== null) {
      return resultType;
    }
    return sawError ? ERROR_TYPE : NEVER;
  }
}

export function checkProgram(program: Program): CheckResult {
  return new Checker().run(program);
}
