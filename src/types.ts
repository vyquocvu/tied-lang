export type PrimitiveKind = 'number' | 'string' | 'boolean' | 'void' | 'never' | 'error';

export type Type =
  | { readonly kind: PrimitiveKind }
  | { readonly kind: 'array'; readonly element: Type }
  | { readonly kind: 'struct'; readonly name: string }
  | { readonly kind: 'enum'; readonly name: string };

export const NUMBER: Type = { kind: 'number' };
export const STRING: Type = { kind: 'string' };
export const BOOLEAN: Type = { kind: 'boolean' };
export const VOID: Type = { kind: 'void' };
export const NEVER: Type = { kind: 'never' };
export const ERROR_TYPE: Type = { kind: 'error' };

export function arrayOf(element: Type): Type {
  return { kind: 'array', element };
}

export function structType(name: string): Type {
  return { kind: 'struct', name };
}

export function enumType(name: string): Type {
  return { kind: 'enum', name };
}

export function isPrimitiveType(type: Type): boolean {
  return type.kind === 'number' || type.kind === 'string' || type.kind === 'boolean';
}

export function isNumericType(type: Type): boolean {
  return type.kind === 'number';
}

export function isBooleanType(type: Type): boolean {
  return type.kind === 'boolean';
}

export function isStringType(type: Type): boolean {
  return type.kind === 'string';
}

export function sameType(left: Type, right: Type): boolean {
  if (left.kind !== right.kind) {
    return false;
  }
  switch (left.kind) {
    case 'array':
      return right.kind === 'array' && sameType(left.element, right.element);
    case 'struct':
    case 'enum':
      return right.kind === left.kind && right.name === left.name;
    default:
      return true;
  }
}

export function isAssignable(from: Type, to: Type): boolean {
  if (from.kind === 'error' || to.kind === 'error') {
    return true;
  }
  if (from.kind === 'never') {
    return true;
  }
  if (to.kind === 'never') {
    return false;
  }
  if (from.kind === 'array' && to.kind === 'array') {
    return isAssignable(from.element, to.element);
  }
  if (from.kind === 'struct' && to.kind === 'struct') {
    return from.name === to.name;
  }
  if (from.kind === 'enum' && to.kind === 'enum') {
    return from.name === to.name;
  }
  return from.kind === to.kind;
}

export function typeToString(type: Type): string {
  switch (type.kind) {
    case 'array':
      return `${typeToString(type.element)}[]`;
    case 'struct':
    case 'enum':
      return type.name;
    case 'error':
      return '<error>';
    default:
      return type.kind;
  }
}
