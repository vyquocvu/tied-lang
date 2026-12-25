import type {
  ArrayLiteral,
  AssignExpr,
  BinaryExpr,
  Block,
  CallExpr,
  EnumDecl,
  Expr,
  FieldAccessExpr,
  ForOfStmt,
  ForStmt,
  FunctionDecl,
  IdentifierExpr,
  IfStmt,
  IndexExpr,
  MatchExpr,
  ObjectLiteral,
  Param,
  Program,
  ReturnStmt,
  Stmt,
  TypeAliasDecl,
  TypeExpr,
  TypeParam,
  UnaryExpr,
  UpdateExpr,
  VarDeclStmt,
  VariantDecl,
  WhileStmt,
} from './ast.js';
import { makeError, makeWarning, type Diagnostic, type Span } from './diagnostics.js';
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
  objectType,
  sameType,
  substituteType,
  typeParamType,
  typeToString,
  type ObjectFieldType,
  type Type,
} from './types.js';

interface TypeParamInfo {
  readonly name: string;
  readonly nameSpan: Span;
  readonly id: number;
}

type TypeEnv = ReadonlyMap<string, Type>;

interface VariantInfo {
  readonly name: string;
  readonly payload: Type[];
  readonly decl: VariantDecl;
}

interface EnumInfo {
  readonly decl: EnumDecl;
  readonly typeParams: readonly TypeParamInfo[];
  readonly env: TypeEnv;
  readonly variants: Map<string, VariantInfo>;
  readonly order: VariantInfo[];
}

interface TypeAliasInfo {
  readonly decl: TypeAliasDecl;
  readonly typeParams: readonly TypeParamInfo[];
  readonly env: TypeEnv;
  state: 'unresolved' | 'resolving' | 'resolved';
  type: Type | null;
}

interface ParamInfo {
  readonly decl: Param;
  readonly type: Type;
}

interface FunctionInfo {
  readonly decl: FunctionDecl;
  readonly typeParams: readonly TypeParamInfo[];
  readonly env: TypeEnv;
  readonly params: ParamInfo[];
  readonly returnType: Type;
  readonly returnTypeSpan: Span;
}

interface InferenceConflict {
  readonly paramName: string;
  readonly bound: Type;
  readonly actual: Type;
  readonly span: Span;
}

type LocalKind = 'let' | 'const' | 'param' | 'loop' | 'match';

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

export interface VariantUse {
  readonly enumName: string;
  readonly variantName: string;
}

export interface CheckResult {
  readonly diagnostics: Diagnostic[];
  readonly types: Map<Expr, Type>;
  readonly variantUses: Map<Expr, VariantUse>;
}

const BUILTIN_NAMES: ReadonlySet<string> = new Set(['print', 'panic']);
const BUILTIN_TYPE_NAMES: ReadonlySet<string> = new Set(['number', 'string', 'boolean', 'void']);

function isBuiltinName(name: string): boolean {
  return BUILTIN_NAMES.has(name);
}

function immutableNote(kind: LocalKind): string {
  switch (kind) {
    case 'const':
      return 'declare it with `let` instead of `const` to allow assignment';
    case 'param':
      return 'function parameters are immutable';
    case 'loop':
      return 'loop variables declared with `const` are immutable';
    case 'match':
      return '`match` pattern bindings are immutable';
    case 'let':
      return 'this binding is immutable';
  }
}

function plural(count: number, singular: string, pluralForm = `${singular}s`): string {
  return count === 1 ? singular : pluralForm;
}

function typeArgumentArityMessage(owner: string, expected: number, found: number): string {
  if (expected === 0) {
    return `${owner} expects no type arguments, found ${found}`;
  }
  return `${owner} expects ${expected} ${plural(expected, 'type argument')}, found ${found}`;
}

export class Checker {
  private readonly diagnostics: Diagnostic[] = [];
  private readonly types = new Map<Expr, Type>();
  private readonly variantUses = new Map<Expr, VariantUse>();
  private readonly enums = new Map<string, EnumInfo>();
  private readonly aliases = new Map<string, TypeAliasInfo>();
  private readonly functions = new Map<string, FunctionInfo>();
  private scopes: Scope[] = [];
  private currentReturn: Type = VOID;
  private currentTypeEnv: TypeEnv = new Map();
  private nextTypeParamId = 1;
  private loopDepth = 0;

  run(program: Program): CheckResult {
    this.collectTypes(program);
    this.resolveEnums();
    this.resolveAliases();
    this.collectFunctions(program);
    this.checkMain(program);
    for (const info of this.functions.values()) {
      this.checkFunction(info);
    }
    return { diagnostics: this.diagnostics, types: this.types, variantUses: this.variantUses };
  }

  private error(code: string, message: string, span: Span, notes?: readonly string[]): void {
    this.diagnostics.push(makeError(code, message, span, notes));
  }

  private warning(code: string, message: string, span: Span, notes?: readonly string[]): void {
    this.diagnostics.push(makeWarning(code, message, span, notes));
  }

  private createTypeParams(
    rawParams: readonly TypeParam[],
    ownerDescription: string,
  ): { typeParams: TypeParamInfo[]; env: TypeEnv } {
    const typeParams: TypeParamInfo[] = [];
    const env = new Map<string, Type>();
    for (const raw of rawParams) {
      if (BUILTIN_TYPE_NAMES.has(raw.name)) {
        this.error(
          'E0230',
          `type parameter \`${raw.name}\` cannot use a built-in type name`,
          raw.nameSpan,
          ['choose a different type parameter name'],
        );
        continue;
      }
      if (env.has(raw.name)) {
        this.error(
          'E0216',
          `duplicate type parameter \`${raw.name}\` in ${ownerDescription}`,
          raw.nameSpan,
          ['each type parameter must have a unique name'],
        );
        continue;
      }
      const id = this.nextTypeParamId;
      this.nextTypeParamId += 1;
      typeParams.push({ name: raw.name, nameSpan: raw.nameSpan, id });
      env.set(raw.name, typeParamType(id, raw.name));
    }
    return { typeParams, env };
  }

  private collectTypes(program: Program): void {
    for (const decl of program.decls) {
      if (decl.kind === 'function') {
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
      if (this.aliases.has(decl.name) || this.enums.has(decl.name)) {
        this.error(
          'E0216',
          `duplicate type declaration \`${decl.name}\``,
          decl.nameSpan,
          [`a type named \`${decl.name}\` is already declared`],
        );
        continue;
      }
      if (decl.kind === 'typeAlias') {
        if (decl.fields.length === 0) {
          this.error(
            'E0224',
            `type \`${decl.name}\` must declare at least one field`,
            decl.nameSpan,
          );
        }
        const { typeParams, env } = this.createTypeParams(
          decl.typeParams,
          `type \`${decl.name}\``,
        );
        this.aliases.set(decl.name, {
          decl,
          typeParams,
          env,
          state: 'unresolved',
          type: null,
        });
      } else {
        if (decl.variants.length === 0) {
          this.error(
            'E0224',
            `enum \`${decl.name}\` must declare at least one variant`,
            decl.nameSpan,
          );
        }
        const { typeParams, env } = this.createTypeParams(
          decl.typeParams,
          `enum \`${decl.name}\``,
        );
        this.enums.set(decl.name, { decl, typeParams, env, variants: new Map(), order: [] });
      }
    }
  }

  private resolveEnums(): void {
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
        const payload = variant.payload.map((type) =>
          this.resolveTypeExpr(type, 'value', info.env),
        );
        const variantInfo: VariantInfo = { name: variant.name, payload, decl: variant };
        info.variants.set(variant.name, variantInfo);
        info.order.push(variantInfo);
      }
    }
  }

  private resolveAliases(): void {
    for (const info of this.aliases.values()) {
      this.ensureAliasResolved(info, info.decl.nameSpan);
    }
  }

  private ensureAliasResolved(info: TypeAliasInfo, referenceSpan: Span): Type {
    if (info.state === 'resolved') {
      return info.type ?? ERROR_TYPE;
    }
    if (info.state === 'resolving') {
      this.error(
        'E0227',
        `recursive type alias \`${info.decl.name}\` is not supported`,
        referenceSpan,
        ['object types must have a finite, non-recursive shape'],
      );
      return ERROR_TYPE;
    }
    info.state = 'resolving';
    const seen = new Set<string>();
    const fields: ObjectFieldType[] = [];
    for (const field of info.decl.fields) {
      if (seen.has(field.name)) {
        this.error(
          'E0216',
          `duplicate field \`${field.name}\` in type \`${info.decl.name}\``,
          field.nameSpan,
          ['each field in a type must have a unique name'],
        );
        continue;
      }
      seen.add(field.name);
      const type = this.resolveTypeExpr(field.type, 'value', info.env);
      fields.push({ name: field.name, type });
    }
    const result = objectType(
      info.decl.name,
      fields,
      info.typeParams.map((param) => typeParamType(param.id, param.name)),
    );
    info.type = result;
    info.state = 'resolved';
    return result;
  }

  private resolveTypeArgs(typeArgs: readonly TypeExpr[], env: TypeEnv): Type[] {
    return typeArgs.map((typeArg) => this.resolveTypeExpr(typeArg, 'value', env));
  }

  private resolveTypeExpr(
    typeExpr: TypeExpr,
    context: 'value' | 'return',
    env: TypeEnv,
  ): Type {
    if (typeExpr.kind === 'arrayType') {
      const element = this.resolveTypeExpr(typeExpr.element, 'value', env);
      if (element.kind === 'error') {
        return ERROR_TYPE;
      }
      return arrayOf(element);
    }

    const name = typeExpr.name;
    const envType = env.get(name);
    if (envType !== undefined) {
      if (typeExpr.typeArgs.length > 0) {
        this.error(
          'E0228',
          typeArgumentArityMessage(`type parameter \`${name}\``, 0, typeExpr.typeArgs.length),
          typeExpr.span,
        );
        return ERROR_TYPE;
      }
      return envType;
    }

    switch (name) {
      case 'number':
      case 'string':
      case 'boolean':
      case 'void': {
        if (typeExpr.typeArgs.length > 0) {
          this.error(
            'E0228',
            typeArgumentArityMessage(`type \`${name}\``, 0, typeExpr.typeArgs.length),
            typeExpr.span,
          );
          return ERROR_TYPE;
        }
        if (name === 'number') {
          return NUMBER;
        }
        if (name === 'string') {
          return STRING;
        }
        if (name === 'boolean') {
          return BOOLEAN;
        }
        if (context === 'return') {
          return VOID;
        }
        this.error(
          'E0223',
          '`void` is only allowed as a function return type',
          typeExpr.span,
          ['use `number`, `string`, `boolean`, an array type, or a declared type or enum here'],
        );
        return ERROR_TYPE;
      }
      default: {
        const enumInfo = this.enums.get(name);
        if (enumInfo !== undefined) {
          const args = this.resolveTypeArgs(typeExpr.typeArgs, env);
          if (args.length !== enumInfo.typeParams.length) {
            this.error(
              'E0228',
              typeArgumentArityMessage(`type \`${name}\``, enumInfo.typeParams.length, args.length),
              typeExpr.span,
            );
            return ERROR_TYPE;
          }
          if (args.some((arg) => arg.kind === 'error')) {
            return ERROR_TYPE;
          }
          return enumType(enumInfo.decl.name, args);
        }
        const aliasInfo = this.aliases.get(name);
        if (aliasInfo !== undefined) {
          const args = this.resolveTypeArgs(typeExpr.typeArgs, env);
          if (args.length !== aliasInfo.typeParams.length) {
            this.error(
              'E0228',
              typeArgumentArityMessage(`type \`${name}\``, aliasInfo.typeParams.length, args.length),
              typeExpr.span,
            );
            return ERROR_TYPE;
          }
          if (args.some((arg) => arg.kind === 'error')) {
            return ERROR_TYPE;
          }
          const template = this.ensureAliasResolved(aliasInfo, typeExpr.span);
          if (template.kind === 'error') {
            return ERROR_TYPE;
          }
          if (aliasInfo.typeParams.length === 0) {
            return template;
          }
          const mapping = new Map<number, Type>();
          aliasInfo.typeParams.forEach((param, index) => {
            mapping.set(param.id, args[index]!);
          });
          return substituteType(template, mapping);
        }
        this.error('E0202', `unknown type \`${name}\``, typeExpr.span);
        return ERROR_TYPE;
      }
    }
  }

  private collectFunctions(program: Program): void {
    for (const decl of program.decls) {
      if (decl.kind !== 'function') {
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
      const { typeParams, env } = this.createTypeParams(
        decl.typeParams,
        `function \`${decl.name}\``,
      );
      const params = decl.params.map((param) => ({
        decl: param,
        type: this.resolveTypeExpr(param.type, 'value', env),
      }));
      let returnType: Type;
      let returnTypeSpan: Span;
      if (decl.returnType !== null) {
        returnType = this.resolveTypeExpr(decl.returnType, 'return', env);
        returnTypeSpan = decl.returnType.span;
      } else {
        returnType = VOID;
        returnTypeSpan = decl.nameSpan;
      }
      this.functions.set(decl.name, { decl, typeParams, env, params, returnType, returnTypeSpan });
    }
  }

  private checkMain(program: Program): void {
    const main = this.functions.get('main');
    if (main === undefined) {
      const first = program.decls[0];
      const span = first === undefined ? program.span : first.span;
      this.error('E0217', 'program must define `function main()`', span, [
        'add `function main(): void { ... }` as the entry point',
      ]);
      return;
    }
    if (main.typeParams.length > 0) {
      this.error('E0217', '`main` cannot declare type parameters', main.typeParams[0]!.nameSpan, [
        'remove the `<...>` type parameter list from `main`',
      ]);
    }
    if (main.params.length > 0) {
      this.error('E0217', '`main` cannot take parameters', main.params[0]!.decl.span, [
        'define `main` as `function main(): void { ... }`',
      ]);
    }
    if (main.returnType.kind !== 'void' && main.returnType.kind !== 'error') {
      this.error('E0217', '`main` must return `void`', main.returnTypeSpan, [
        'remove the `: ...` return type from `main`',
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
    if (local.kind === 'let' && !local.mutated) {
      this.warning(
        'W0302',
        `variable \`${local.name}\` is declared with \`let\` but never reassigned`,
        local.declaredSpan,
        ['use `const` instead'],
      );
    }
    if (!local.used && !local.name.startsWith('_')) {
      const noun =
        local.kind === 'param'
          ? 'parameter'
          : local.kind === 'loop'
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
    this.currentTypeEnv = info.env;
    this.pushScope();
    for (const param of info.params) {
      this.declareLocal(param.decl.name, param.decl.nameSpan, param.type, false, 'param');
    }
    const bodyType = this.checkBlock(info.decl.body, false);
    this.popScope();

    if (info.returnType.kind === 'error' || bodyType.kind === 'never' || bodyType.kind === 'error') {
      return;
    }
    if (info.returnType.kind === 'void') {
      return;
    }
    const end = info.decl.body.span.end;
    this.error(
      'E0211',
      `function \`${info.decl.name}\` must return a value of type \`${typeToString(info.returnType)}\` on all paths`,
      { start: Math.max(info.decl.body.span.start, end - 1), end },
      ['add a `return` statement on every path'],
    );
  }

  private checkBlock(block: Block, pushScope = true): Type {
    if (pushScope) {
      this.pushScope();
    }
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

    if (pushScope) {
      this.popScope();
    }
    return diverged ? NEVER : VOID;
  }

  private checkStmt(stmt: Stmt): Type {
    switch (stmt.kind) {
      case 'var':
        return this.checkVarDecl(stmt);
      case 'return':
        return this.checkReturn(stmt);
      case 'if':
        return this.checkIfStmt(stmt);
      case 'while':
        return this.checkWhileStmt(stmt);
      case 'for':
        return this.checkForStmt(stmt);
      case 'forOf':
        return this.checkForOfStmt(stmt);
      case 'break':
      case 'continue':
        if (this.loopDepth === 0) {
          this.error(
            'E0215',
            `\`${stmt.kind}\` can only be used inside a loop`,
            stmt.span,
            ['this statement is not inside a `for` or `while` loop'],
          );
          return ERROR_TYPE;
        }
        return NEVER;
      case 'blockStmt':
        return this.checkBlock(stmt.block);
      case 'exprStmt': {
        const type = this.checkExpr(stmt.expr);
        return type.kind === 'never' ? NEVER : VOID;
      }
    }
  }

  private checkVarDecl(stmt: VarDeclStmt): Type {
    let declaredType: Type | null = null;
    if (stmt.typeAnnotation !== null) {
      declaredType = this.resolveTypeExpr(stmt.typeAnnotation, 'value', this.currentTypeEnv);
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
        ['variable initializers must produce a value'],
      );
      variableType = ERROR_TYPE;
    } else if (declaredType !== null) {
      variableType = declaredType;
    } else {
      variableType = initType;
    }

    this.declareLocal(
      stmt.name,
      stmt.nameSpan,
      variableType,
      stmt.declKind === 'let',
      stmt.declKind,
    );
    return initType.kind === 'never' ? NEVER : VOID;
  }

  private checkReturn(stmt: ReturnStmt): Type {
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

  private checkIfStmt(stmt: IfStmt): Type {
    const conditionType = this.checkExpr(stmt.condition, BOOLEAN);
    const thenType = this.checkBlock(stmt.thenBranch);
    let elseType: Type = VOID;
    if (stmt.elseBranch !== null) {
      elseType =
        stmt.elseBranch.kind === 'block'
          ? this.checkBlock(stmt.elseBranch)
          : this.checkIfStmt(stmt.elseBranch);
    }
    if (conditionType.kind === 'never') {
      return NEVER;
    }
    if (stmt.elseBranch === null) {
      return VOID;
    }
    return thenType.kind === 'never' && elseType.kind === 'never' ? NEVER : VOID;
  }

  private checkWhileStmt(stmt: WhileStmt): Type {
    this.loopDepth += 1;
    const conditionType = this.checkExpr(stmt.condition, BOOLEAN);
    this.checkBlock(stmt.body);
    this.loopDepth -= 1;
    return conditionType.kind === 'never' ? NEVER : VOID;
  }

  private checkForStmt(stmt: ForStmt): Type {
    this.pushScope();

    let initType: Type = VOID;
    if (stmt.init !== null) {
      initType =
        stmt.init.kind === 'var' ? this.checkVarDecl(stmt.init) : this.checkExpr(stmt.init);
    }

    this.loopDepth += 1;
    let conditionType: Type | null = null;
    if (stmt.condition !== null) {
      conditionType = this.checkExpr(stmt.condition, BOOLEAN);
    }
    if (stmt.update !== null) {
      this.checkExpr(stmt.update);
    }
    this.checkBlock(stmt.body);
    this.loopDepth -= 1;

    this.popScope();

    if (initType.kind === 'never' || conditionType?.kind === 'never') {
      return NEVER;
    }
    return VOID;
  }

  private checkForOfStmt(stmt: ForOfStmt): Type {
    const iterableType = this.checkExpr(stmt.iterable);
    let elementType: Type = ERROR_TYPE;

    if (iterableType.kind === 'array') {
      if (iterableType.element.kind !== 'error') {
        elementType = iterableType.element;
      }
    } else if (iterableType.kind !== 'error' && iterableType.kind !== 'never') {
      this.error(
        'E0214',
        `\`for...of\` loops iterate over arrays, found \`${typeToString(iterableType)}\``,
        stmt.iterable.span,
        ['write `for (const item of array) { ... }`'],
      );
    }

    this.pushScope();
    this.declareLocal(stmt.name, stmt.nameSpan, elementType, stmt.declKind === 'let', 'loop');
    this.loopDepth += 1;
    this.checkBlock(stmt.body);
    this.loopDepth -= 1;
    this.popScope();

    return iterableType.kind === 'never' ? NEVER : VOID;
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
      case 'object':
        return this.inferObjectLiteral(expr, expected);
      case 'unary':
        return this.inferUnary(expr);
      case 'update':
        return this.inferUpdate(expr);
      case 'binary':
        return this.inferBinary(expr);
      case 'conditional':
        return this.inferConditional(expr, expected);
      case 'assign':
        return this.inferAssign(expr);
      case 'call':
        return this.inferCall(expr, expected);
      case 'field':
        return this.inferField(expr, expected);
      case 'index':
        return this.inferIndex(expr);
      case 'match':
        return this.inferMatch(expr, expected ?? null);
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
    if (this.enums.has(name)) {
      this.error('E0226', `enum \`${name}\` cannot be used as a value`, span, [
        `write an enum variant such as \`${name}.Variant\``,
      ]);
      return;
    }
    if (this.aliases.has(name)) {
      this.error('E0226', `type \`${name}\` is not a value`, span, [
        'type aliases describe object shapes; write an object literal `{ ... }` instead',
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
        ['add a type annotation, for example `const xs: number[] = []`'],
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

  private inferObjectLiteral(expr: ObjectLiteral, expected?: Type): Type {
    const expectedObject = expected !== undefined && expected.kind === 'object' ? expected : null;

    if (expectedObject !== null) {
      const seen = new Set<string>();
      let sawNever = false;
      for (const field of expr.fields) {
        const fieldInfo = expectedObject.fields.find((item) => item.name === field.name);
        if (fieldInfo === undefined) {
          this.error(
            'E0207',
            `type \`${typeToString(expectedObject)}\` has no field \`${field.name}\``,
            field.nameSpan,
            expectedObject.fields.length > 0
              ? [`available fields: ${expectedObject.fields.map((item) => `\`${item.name}\``).join(', ')}`]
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
            ['remove the duplicate field from the object literal'],
          );
          this.checkExpr(field.value, expectedField);
          continue;
        }
        seen.add(field.name);
        const valueType = this.checkExpr(field.value, expectedField);
        if (valueType.kind === 'never') {
          sawNever = true;
        }
      }

      const missing = expectedObject.fields.filter((field) => !seen.has(field.name));
      if (missing.length > 0) {
        this.error(
          'E0208',
          `missing ${plural(missing.length, 'field')} ${missing.map((field) => `\`${field.name}\``).join(', ')} in \`${typeToString(expectedObject)}\` literal`,
          expr.span,
          [`all fields must be provided: ${expectedObject.fields.map((field) => `\`${field.name}\``).join(', ')}`],
        );
      }

      return sawNever ? NEVER : expectedObject;
    }

    const fields: ObjectFieldType[] = [];
    const seen = new Set<string>();
    let sawNever = false;
    for (const field of expr.fields) {
      const valueType = this.checkExpr(field.value);
      if (valueType.kind === 'never') {
        sawNever = true;
      }
      if (seen.has(field.name)) {
        this.error(
          'E0208',
          `field \`${field.name}\` is specified more than once`,
          field.nameSpan,
          ['remove the duplicate field from the object literal'],
        );
        continue;
      }
      seen.add(field.name);
      fields.push({ name: field.name, type: valueType });
    }
    if (sawNever) {
      return NEVER;
    }
    return objectType(null, fields);
  }

  private typeArgsSpan(typeArgs: readonly TypeExpr[], fallback: Span): Span {
    const first = typeArgs[0];
    const last = typeArgs[typeArgs.length - 1];
    if (first === undefined || last === undefined) {
      return fallback;
    }
    return { start: first.span.start, end: last.span.end };
  }

  private containsOwnTypeParam(type: Type, ownIds: ReadonlySet<number>): boolean {
    switch (type.kind) {
      case 'typeParam':
        return ownIds.has(type.id);
      case 'array':
        return this.containsOwnTypeParam(type.element, ownIds);
      case 'object':
        return (
          type.typeArgs.some((arg) => this.containsOwnTypeParam(arg, ownIds)) ||
          type.fields.some((field) => this.containsOwnTypeParam(field.type, ownIds))
        );
      case 'enum':
        return type.typeArgs.some((arg) => this.containsOwnTypeParam(arg, ownIds));
      default:
        return false;
    }
  }

  private bindPattern(
    pattern: Type,
    actual: Type,
    mapping: Map<number, Type>,
    conflicts: InferenceConflict[],
    span: Span,
  ): void {
    if (actual.kind === 'error' || actual.kind === 'never') {
      return;
    }
    switch (pattern.kind) {
      case 'typeParam': {
        const existing = mapping.get(pattern.id);
        if (existing === undefined) {
          mapping.set(pattern.id, actual);
          return;
        }
        if (existing.kind !== 'error' && !sameType(existing, actual)) {
          conflicts.push({
            paramName: pattern.name,
            bound: existing,
            actual,
            span,
          });
        }
        return;
      }
      case 'array':
        if (actual.kind === 'array') {
          this.bindPattern(pattern.element, actual.element, mapping, conflicts, span);
        }
        return;
      case 'object':
        if (actual.kind === 'object') {
          for (const field of pattern.fields) {
            const actualField = actual.fields.find((candidate) => candidate.name === field.name);
            if (actualField !== undefined) {
              this.bindPattern(field.type, actualField.type, mapping, conflicts, span);
            }
          }
        }
        return;
      case 'enum':
        if (
          actual.kind === 'enum' &&
          actual.name === pattern.name &&
          actual.typeArgs.length === pattern.typeArgs.length
        ) {
          pattern.typeArgs.forEach((arg, index) => {
            this.bindPattern(arg, actual.typeArgs[index]!, mapping, conflicts, span);
          });
        }
        return;
      default:
        return;
    }
  }

  private reportConflicts(conflicts: readonly InferenceConflict[]): boolean {
    const seen = new Set<string>();
    let reported = false;
    for (const conflict of conflicts) {
      const key = `${conflict.paramName}|${typeToString(conflict.bound)}|${typeToString(conflict.actual)}`;
      if (seen.has(key)) {
        continue;
      }
      seen.add(key);
      reported = true;
      this.error(
        'E0229',
        `conflicting types for type parameter \`${conflict.paramName}\`: \`${typeToString(conflict.bound)}\` and \`${typeToString(conflict.actual)}\``,
        conflict.span,
        ['type arguments must have a single consistent type'],
      );
    }
    return reported;
  }

  private missingTypeArgumentsMessage(
    description: string,
    missing: readonly TypeParamInfo[],
  ): string {
    const names = missing.map((param) => `\`${param.name}\``).join(', ');
    const noun = missing.length === 1 ? 'type argument' : 'type arguments';
    return `cannot infer ${noun} ${names} for ${description}`;
  }

  private checkGenericArguments(
    args: readonly Expr[],
    patterns: readonly Type[],
    mapping: Map<number, Type>,
    ownIds: ReadonlySet<number>,
    conflicts: InferenceConflict[],
  ): { hasError: boolean; sawNever: boolean } {
    let hasError = false;
    let sawNever = false;
    const deferred: { arg: Expr; argType: Type; pattern: Type; hadConflict: boolean }[] = [];
    const done = new Set<number>();

    const record = (argType: Type): void => {
      if (argType.kind === 'never') {
        sawNever = true;
      }
      if (argType.kind === 'error') {
        hasError = true;
      }
    };

    while (done.size < args.length) {
      let progress = false;
      for (let index = 0; index < args.length; index += 1) {
        if (done.has(index)) {
          continue;
        }
        const arg = args[index]!;
        const pattern = patterns[index];
        if (pattern === undefined) {
          record(this.checkExpr(arg));
          done.add(index);
          progress = true;
          continue;
        }
        const instantiated = substituteType(pattern, mapping);
        if (!this.containsOwnTypeParam(instantiated, ownIds)) {
          const argType =
            instantiated.kind === 'error'
              ? this.checkExpr(arg)
              : this.checkExpr(arg, instantiated);
          record(argType);
          done.add(index);
          progress = true;
        }
      }
      if (progress) {
        continue;
      }

      const remaining: number[] = [];
      for (let index = 0; index < args.length; index += 1) {
        if (!done.has(index)) {
          remaining.push(index);
        }
      }
      const pick =
        remaining.find((index) => {
          const pattern = patterns[index];
          return (
            pattern !== undefined &&
            pattern.kind === 'typeParam' &&
            mapping.get(pattern.id) === undefined
          );
        }) ?? remaining[0];
      if (pick === undefined) {
        break;
      }
      const arg = args[pick]!;
      const pattern = patterns[pick];
      if (pattern === undefined) {
        record(this.checkExpr(arg));
        done.add(pick);
        continue;
      }
      const argType = this.checkExpr(arg);
      record(argType);
      const conflictCount = conflicts.length;
      this.bindPattern(pattern, argType, mapping, conflicts, arg.span);
      deferred.push({
        arg,
        argType,
        pattern,
        hadConflict: conflicts.length > conflictCount,
      });
      done.add(pick);
    }

    for (const item of deferred) {
      if (item.hadConflict || item.argType.kind === 'never' || item.argType.kind === 'error') {
        continue;
      }
      const instantiated = substituteType(item.pattern, mapping);
      if (this.containsOwnTypeParam(instantiated, ownIds)) {
        continue;
      }
      if (!isAssignable(item.argType, instantiated)) {
        this.error(
          'E0201',
          `expected \`${typeToString(instantiated)}\`, found \`${typeToString(item.argType)}\``,
          item.arg.span,
        );
        hasError = true;
      }
    }

    return { hasError, sawNever };
  }

  private inferEnumConstructor(
    call: CallExpr,
    callee: FieldAccessExpr,
    enumInfo: EnumInfo,
    expected?: Type,
  ): Type {
    const variant = enumInfo.variants.get(callee.field);
    if (variant === undefined) {
      for (const arg of call.args) {
        this.checkExpr(arg);
      }
      this.error(
        'E0221',
        `enum \`${enumInfo.decl.name}\` has no variant \`${callee.field}\``,
        callee.fieldSpan,
        enumInfo.order.length > 0
          ? [`available variants: ${enumInfo.order.map((item) => `\`${item.name}\``).join(', ')}`]
          : undefined,
      );
      return ERROR_TYPE;
    }

    if (variant.payload.length === 0) {
      for (const arg of call.args) {
        this.checkExpr(arg);
      }
      this.error(
        'E0205',
        `unit variant \`${enumInfo.decl.name}.${variant.name}\` takes no arguments`,
        call.span,
        [`write \`${enumInfo.decl.name}.${variant.name}\` without parentheses`],
      );
      return ERROR_TYPE;
    }

    const enumParams = enumInfo.typeParams;
    const ownIds = new Set(enumParams.map((param) => param.id));
    const mapping = new Map<number, Type>();
    const conflicts: InferenceConflict[] = [];
    let hasError = false;
    const explicit = call.typeArgs.length > 0;

    if (explicit) {
      if (enumParams.length === 0) {
        this.error(
          'E0231',
          `enum \`${enumInfo.decl.name}\` is not generic`,
          this.typeArgsSpan(call.typeArgs, call.span),
          ['remove the type arguments'],
        );
        hasError = true;
      } else {
        const resolved = this.resolveTypeArgs(call.typeArgs, this.currentTypeEnv);
        if (resolved.some((arg) => arg.kind === 'error')) {
          hasError = true;
        }
        if (resolved.length !== enumParams.length) {
          this.error(
            'E0228',
            typeArgumentArityMessage(`enum \`${enumInfo.decl.name}\``, enumParams.length, resolved.length),
            this.typeArgsSpan(call.typeArgs, call.span),
          );
          hasError = true;
          enumParams.forEach((param, index) => {
            mapping.set(param.id, resolved[index] ?? ERROR_TYPE);
          });
        } else {
          enumParams.forEach((param, index) => {
            mapping.set(param.id, resolved[index]!);
          });
        }
      }
    } else if (
      enumParams.length > 0 &&
      expected !== undefined &&
      expected.kind === 'enum' &&
      expected.name === enumInfo.decl.name &&
      expected.typeArgs.length === enumParams.length
    ) {
      this.bindPattern(
        enumType(
          enumInfo.decl.name,
          enumParams.map((param) => typeParamType(param.id, param.name)),
        ),
        expected,
        mapping,
        conflicts,
        call.span,
      );
    }

    const arityMismatch = call.args.length !== variant.payload.length;
    if (arityMismatch) {
      this.error(
        'E0205',
        `variant \`${enumInfo.decl.name}.${variant.name}\` expects ${variant.payload.length} ${plural(variant.payload.length, 'argument')}, found ${call.args.length}`,
        call.span,
        [
          `signature: \`${enumInfo.decl.name}.${variant.name}(${variant.payload.map(typeToString).join(', ')})\``,
        ],
      );
      hasError = true;
    }

    const checked = this.checkGenericArguments(
      call.args,
      variant.payload,
      mapping,
      ownIds,
      conflicts,
    );
    if (checked.hasError) {
      hasError = true;
    }
    const sawNever = checked.sawNever;

    if (this.reportConflicts(conflicts)) {
      hasError = true;
    }

    if (
      !explicit &&
      !hasError &&
      enumParams.length > 0 &&
      !variant.payload.some((type) => type.kind === 'error')
    ) {
      const missing = enumParams.filter((param) => !mapping.has(param.id));
      if (missing.length > 0) {
        this.error(
          'E0229',
          this.missingTypeArgumentsMessage(
            `enum variant \`${enumInfo.decl.name}.${variant.name}\``,
            missing,
          ),
          call.span,
          [
            `write explicit type arguments: \`${enumInfo.decl.name}.${variant.name}<${enumParams.map(() => 'number').join(', ')}>(...)\` or add a type annotation`,
          ],
        );
        hasError = true;
      }
    }

    this.variantUses.set(call, {
      enumName: enumInfo.decl.name,
      variantName: variant.name,
    });
    if (sawNever) {
      return NEVER;
    }
    if (hasError) {
      return ERROR_TYPE;
    }
    const typeArgs = enumParams.map((param) => mapping.get(param.id) ?? ERROR_TYPE);
    return enumType(enumInfo.decl.name, typeArgs);
  }

  private inferCall(expr: CallExpr, expected?: Type): Type {
    const callee = expr.callee;

    if (
      callee.kind === 'field' &&
      callee.object.kind === 'identifier' &&
      this.lookupLocal(callee.object.name) === null
    ) {
      const enumInfo = this.enums.get(callee.object.name);
      if (enumInfo !== undefined) {
        return this.inferEnumConstructor(expr, callee, enumInfo, expected);
      }
      if (
        !this.aliases.has(callee.object.name) &&
        !this.functions.has(callee.object.name) &&
        !isBuiltinName(callee.object.name)
      ) {
        for (const arg of expr.args) {
          this.checkExpr(arg);
        }
        this.error('E0200', `unknown enum \`${callee.object.name}\``, callee.object.span, [
          'method calls are not supported; enum variants are called as `Enum.Variant(...)`',
        ]);
        return ERROR_TYPE;
      }
    }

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
        'only top-level functions, builtins, and enum variants can be called',
      ]);
      return ERROR_TYPE;
    }

    if (name === 'print' || name === 'panic') {
      if (expr.typeArgs.length > 0) {
        this.error(
          'E0231',
          `builtin \`${name}\` is not generic`,
          this.typeArgsSpan(expr.typeArgs, expr.span),
          ['remove the type arguments'],
        );
      }
      return name === 'print' ? this.inferPrint(expr) : this.inferPanic(expr);
    }

    const fn = this.functions.get(name);
    if (fn === undefined) {
      for (const arg of expr.args) {
        this.checkExpr(arg);
      }
      if (this.enums.has(name)) {
        this.error('E0226', `enum \`${name}\` is not callable`, callee.span, [
          `construct values with \`${name}.Variant(...)\``,
        ]);
      } else if (this.aliases.has(name)) {
        this.error('E0226', `type \`${name}\` is not callable`, callee.span, [
          `write an object literal \`{ ... }\` for \`${name}\``,
        ]);
      } else {
        this.error('E0200', `unknown function \`${name}\``, callee.span);
      }
      return ERROR_TYPE;
    }

    if (fn.typeParams.length === 0) {
      let hasError = false;
      if (expr.typeArgs.length > 0) {
        this.error(
          'E0231',
          `function \`${name}\` is not generic`,
          this.typeArgsSpan(expr.typeArgs, expr.span),
          ['remove the type arguments'],
        );
        hasError = true;
      }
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
          `function \`${name}\` expects ${fn.params.length} ${plural(fn.params.length, 'argument')}, found ${expr.args.length}`,
          expr.span,
          [
            `signature: \`function ${name}(${fn.params.map((param) => `${param.decl.name}: ${typeToString(param.type)}`).join(', ')})${fn.returnType.kind === 'void' ? '' : `: ${typeToString(fn.returnType)}`}\``,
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

    const typeParams = fn.typeParams;
    const ownIds = new Set(typeParams.map((param) => param.id));
    const mapping = new Map<number, Type>();
    const conflicts: InferenceConflict[] = [];
    let hasError = false;
    const explicit = expr.typeArgs.length > 0;

    if (explicit) {
      const resolved = this.resolveTypeArgs(expr.typeArgs, this.currentTypeEnv);
      if (resolved.some((arg) => arg.kind === 'error')) {
        hasError = true;
      }
      if (resolved.length !== typeParams.length) {
        this.error(
          'E0228',
          typeArgumentArityMessage(`function \`${name}\``, typeParams.length, resolved.length),
          this.typeArgsSpan(expr.typeArgs, expr.span),
        );
        hasError = true;
        typeParams.forEach((param, index) => {
          mapping.set(param.id, resolved[index] ?? ERROR_TYPE);
        });
      } else {
        typeParams.forEach((param, index) => {
          mapping.set(param.id, resolved[index]!);
        });
      }
    } else if (
      expected !== undefined &&
      expected.kind !== 'error' &&
      expected.kind !== 'never'
    ) {
      this.bindPattern(fn.returnType, expected, mapping, conflicts, expr.span);
    }

    const arityMismatch = expr.args.length !== fn.params.length;
    const checked = this.checkGenericArguments(
      expr.args,
      fn.params.map((param) => param.type),
      mapping,
      ownIds,
      conflicts,
    );
    if (checked.hasError) {
      hasError = true;
    }
    const sawNever = checked.sawNever;

    if (arityMismatch) {
      this.error(
        'E0205',
        `function \`${name}\` expects ${fn.params.length} ${plural(fn.params.length, 'argument')}, found ${expr.args.length}`,
        expr.span,
        [
          `signature: \`function ${name}<${typeParams.map((param) => param.name).join(', ')}>(${fn.params.map((param) => `${param.decl.name}: ${typeToString(param.type)}`).join(', ')})${fn.returnType.kind === 'void' ? '' : `: ${typeToString(fn.returnType)}`}\``,
        ],
      );
      hasError = true;
    }

    if (this.reportConflicts(conflicts)) {
      hasError = true;
    }

    const signatureHasError =
      fn.returnType.kind === 'error' || fn.params.some((param) => param.type.kind === 'error');
    if (!explicit && !hasError && !signatureHasError) {
      const missing = typeParams.filter((param) => !mapping.has(param.id));
      if (missing.length > 0) {
        this.error(
          'E0229',
          this.missingTypeArgumentsMessage(`function \`${name}\``, missing),
          expr.span,
          [
            `write explicit type arguments: \`${name}<${typeParams.map(() => 'number').join(', ')}>(...)\` or add a type annotation`,
          ],
        );
        hasError = true;
      }
    }

    if (sawNever) {
      return NEVER;
    }
    if (hasError) {
      return ERROR_TYPE;
    }
    const returnType = substituteType(fn.returnType, mapping);
    if (returnType.kind === 'error') {
      return ERROR_TYPE;
    }
    return returnType;
  }

  private inferPrint(expr: CallExpr): Type {
    let hasError = false;
    let sawNever = false;
    if (expr.args.length !== 1) {
      this.error(
        'E0205',
        `builtin \`print\` expects 1 argument, found ${expr.args.length}`,
        expr.span,
        ['signature: `print(value: number | string | boolean): void`'],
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
        ['signature: `panic(message: string): never`'],
      );
    }
    for (let index = 0; index < expr.args.length; index += 1) {
      this.checkExpr(expr.args[index]!, index === 0 ? STRING : undefined);
    }
    return NEVER;
  }

  private inferField(expr: FieldAccessExpr, expected?: Type): Type {
    if (expr.object.kind === 'identifier' && this.lookupLocal(expr.object.name) === null) {
      const enumInfo = this.enums.get(expr.object.name);
      if (enumInfo !== undefined) {
        const variant = enumInfo.variants.get(expr.field);
        if (variant === undefined) {
          this.error(
            'E0221',
            `enum \`${enumInfo.decl.name}\` has no variant \`${expr.field}\``,
            expr.fieldSpan,
            enumInfo.order.length > 0
              ? [`available variants: ${enumInfo.order.map((item) => `\`${item.name}\``).join(', ')}`]
              : undefined,
          );
          return ERROR_TYPE;
        }
        if (variant.payload.length > 0) {
          this.error(
            'E0205',
            `variant \`${enumInfo.decl.name}.${variant.name}\` expects ${variant.payload.length} ${plural(variant.payload.length, 'argument')}, found 0`,
            expr.span,
            [`call it as \`${enumInfo.decl.name}.${variant.name}(...)\``],
          );
          return ERROR_TYPE;
        }
        const enumParams = enumInfo.typeParams;
        const mapping = new Map<number, Type>();
        const conflicts: InferenceConflict[] = [];
        if (
          enumParams.length > 0 &&
          expected !== undefined &&
          expected.kind === 'enum' &&
          expected.name === enumInfo.decl.name &&
          expected.typeArgs.length === enumParams.length
        ) {
          this.bindPattern(
            enumType(
              enumInfo.decl.name,
              enumParams.map((param) => typeParamType(param.id, param.name)),
            ),
            expected,
            mapping,
            conflicts,
            expr.span,
          );
          this.reportConflicts(conflicts);
        }
        const missing = enumParams.filter((param) => !mapping.has(param.id));
        if (missing.length > 0) {
          this.error(
            'E0229',
            this.missingTypeArgumentsMessage(
              `enum variant \`${enumInfo.decl.name}.${variant.name}\``,
              missing,
            ),
            expr.span,
            [
              `add a type annotation, for example \`const value: ${enumInfo.decl.name}<${enumParams
                .map(() => 'number')
                .join(', ')}> = ${enumInfo.decl.name}.${variant.name}\``,
            ],
          );
          this.variantUses.set(expr, {
            enumName: enumInfo.decl.name,
            variantName: variant.name,
          });
          return ERROR_TYPE;
        }
        this.variantUses.set(expr, {
          enumName: enumInfo.decl.name,
          variantName: variant.name,
        });
        return enumType(
          enumInfo.decl.name,
          enumParams.map((param) => mapping.get(param.id) ?? ERROR_TYPE),
        );
      }
    }

    const objectTypeValue = this.checkExpr(expr.object);
    if (objectTypeValue.kind === 'never') {
      return NEVER;
    }
    return this.fieldType(objectTypeValue, expr.field, expr.fieldSpan, 'read');
  }

  private fieldType(
    objectTypeValue: Type,
    field: string,
    span: Span,
    mode: 'read' | 'write',
  ): Type {
    switch (objectTypeValue.kind) {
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
      case 'object': {
        const fieldInfo = objectTypeValue.fields.find((item) => item.name === field);
        if (fieldInfo === undefined) {
          this.error(
            'E0207',
            `type \`${typeToString(objectTypeValue)}\` has no field \`${field}\``,
            span,
            objectTypeValue.fields.length > 0
              ? [`available fields: ${objectTypeValue.fields.map((item) => `\`${item.name}\``).join(', ')}`]
              : undefined,
          );
          return ERROR_TYPE;
        }
        return fieldInfo.type;
      }
      default:
        this.error(
          'E0219',
          `type \`${typeToString(objectTypeValue)}\` has no fields`,
          span,
          ['field access is only supported on objects and arrays'],
        );
        return ERROR_TYPE;
    }
  }

  private inferIndex(expr: IndexExpr): Type {
    const objectTypeValue = this.checkExpr(expr.object);
    const indexType = this.checkExpr(expr.index, NUMBER);
    if (objectTypeValue.kind === 'never' || indexType.kind === 'never') {
      return NEVER;
    }
    if (objectTypeValue.kind === 'error') {
      return ERROR_TYPE;
    }
    if (objectTypeValue.kind !== 'array') {
      this.error(
        'E0214',
        `only arrays can be indexed, found \`${typeToString(objectTypeValue)}\``,
        expr.object.span,
        ['indexing requires an array and a numeric index'],
      );
      return ERROR_TYPE;
    }
    if (objectTypeValue.element.kind === 'error') {
      return ERROR_TYPE;
    }
    return objectTypeValue.element.kind === 'never' ? NEVER : objectTypeValue.element;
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

  private checkTargetMutability(target: AssignTarget, span: Span): void {
    if (target.root !== null && !target.root.mutable) {
      this.error(
        'E0203',
        `cannot assign to immutable binding \`${target.root.name}\``,
        span,
        [immutableNote(target.root.kind)],
      );
    }
  }

  private inferUpdate(expr: UpdateExpr): Type {
    const target = this.resolveAssignTarget(expr.operand);
    this.checkTargetMutability(target, expr.operand.span);
    if (
      target.type.kind !== 'number' &&
      target.type.kind !== 'error' &&
      target.type.kind !== 'never'
    ) {
      this.error(
        'E0209',
        `update operator \`${expr.op}\` requires a \`number\` target, found \`${typeToString(target.type)}\``,
        expr.operand.span,
      );
      return ERROR_TYPE;
    }
    if (target.type.kind === 'never') {
      return NEVER;
    }
    return target.type.kind === 'error' ? ERROR_TYPE : VOID;
  }

  private inferConditional(expr: Extract<Expr, { kind: 'conditional' }>, expected?: Type): Type {
    const conditionType = this.checkExpr(expr.condition, BOOLEAN);
    const consequentType = this.checkExpr(expr.consequent, expected);
    const alternateType = this.checkExpr(expr.alternate, expected);

    if (conditionType.kind === 'never') {
      return NEVER;
    }
    if (consequentType.kind === 'error') {
      return alternateType;
    }
    if (alternateType.kind === 'error') {
      return consequentType;
    }
    if (consequentType.kind === 'never') {
      return alternateType;
    }
    if (alternateType.kind === 'never') {
      return consequentType;
    }
    if (!sameType(consequentType, alternateType)) {
      this.error(
        'E0201',
        `conditional branches have incompatible types: \`${typeToString(consequentType)}\` and \`${typeToString(alternateType)}\``,
        expr.alternate.span,
        ['both branches of a `? :` expression must have the same type'],
      );
      return consequentType;
    }
    return consequentType;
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
      case '===':
      case '!==': {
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
    this.checkTargetMutability(target, expr.target.span);

    if (expr.op === '=') {
      const targetTypeIsKnown =
        target.type.kind !== 'error' && target.type.kind !== 'void' && target.type.kind !== 'never';
      const valueType = this.checkExpr(expr.value, targetTypeIsKnown ? target.type : undefined);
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
          'assignments can target variables, object fields, or array elements',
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
    if (this.enums.has(name) || this.aliases.has(name)) {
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
          [`use \`${enumInfo.decl.name}.Variant\` patterns or a \`_\` wildcard`],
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
            `unreachable match arm: variant \`${enumInfo.decl.name}.${pattern.variantName}\` is already covered`,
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
              `unit variant \`${enumInfo.decl.name}.${variant.name}\` binds no payload, but the pattern has ${pattern.bindings.length} ${plural(pattern.bindings.length, 'binding')}`,
              pattern.span,
              [`write \`${enumInfo.decl.name}.${variant.name}\` without parentheses`],
            );
          }
        } else if (pattern.bindings.length !== variant.payload.length) {
          this.error(
            'E0218',
            `variant \`${enumInfo.decl.name}.${variant.name}\` has ${variant.payload.length} payload ${plural(variant.payload.length, 'field')}, but the pattern binds ${pattern.bindings.length}`,
            pattern.span,
            [
              `expected pattern: \`${enumInfo.decl.name}.${variant.name}(${variant.payload.map(() => '_').join(', ')})\``,
            ],
          );
        }
      }

      this.pushScope();
      const enumParams = enumInfo.typeParams;
      const typeArgMapping = new Map<number, Type>();
      enumParams.forEach((param, index) => {
        typeArgMapping.set(param.id, scrutineeType.typeArgs[index] ?? ERROR_TYPE);
      });
      for (let index = 0; index < pattern.bindings.length; index += 1) {
        const binding = pattern.bindings[index]!;
        if (binding.name === '_') {
          continue;
        }
        let bindingType: Type = ERROR_TYPE;
        if (variant !== undefined && index < variant.payload.length) {
          const payloadType = variant.payload[index]!;
          if (payloadType.kind !== 'error') {
            const substituted = substituteType(payloadType, typeArgMapping);
            bindingType = substituted.kind === 'error' ? ERROR_TYPE : substituted;
          }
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
          `non-exhaustive match: missing ${missing.map((variant) => `\`${enumInfo.decl.name}.${variant.name}\``).join(', ')}`,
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
