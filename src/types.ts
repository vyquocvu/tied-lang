export type PrimitiveKind = 'number' | 'string' | 'boolean' | 'void' | 'never' | 'error';

export interface ObjectFieldType {
  readonly name: string;
  readonly type: Type;
}

export type Type =
  | { readonly kind: PrimitiveKind }
  | { readonly kind: 'array'; readonly element: Type }
  | { readonly kind: 'object'; readonly name: string | null; readonly fields: readonly ObjectFieldType[] }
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

export function objectType(name: string | null, fields: readonly ObjectFieldType[]): Type {
  return { kind: 'object', name, fields };
}

export function enumType(name: string): Type {
  return { kind: 'enum', name };
}

export function isPrimitiveType(type: Type): boolean {
  return type.kind === 'number' || type.kind === 'string' || type.kind === 'boolean';
}

export function sameType(left: Type, right: Type): boolean {
  if (left.kind !== right.kind) {
    return false;
  }
  switch (left.kind) {
    case 'array':
      return right.kind === 'array' && sameType(left.element, right.element);
    case 'object': {
      if (right.kind !== 'object' || left.fields.length !== right.fields.length) {
        return false;
      }
      for (const field of left.fields) {
        const other = right.fields.find((candidate) => candidate.name === field.name);
        if (other === undefined || !sameType(field.type, other.type)) {
          return false;
        }
      }
      return true;
    }
    case 'enum':
      return right.kind === 'enum' && right.name === left.name;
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
  if (from.kind === 'object' && to.kind === 'object') {
    if (from.fields.length !== to.fields.length) {
      return false;
    }
    for (const targetField of to.fields) {
      const sourceField = from.fields.find((candidate) => candidate.name === targetField.name);
      if (sourceField === undefined || !isAssignable(sourceField.type, targetField.type)) {
        return false;
      }
    }
    return true;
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
    case 'object':
      return (
        type.name ??
        `{ ${type.fields.map((field) => `${field.name}: ${typeToString(field.type)}`).join(', ')} }`
      );
    case 'enum':
      return type.name;
    case 'error':
      return '<error>';
    default:
      return type.kind;
  }
}
