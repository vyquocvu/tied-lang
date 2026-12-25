export type PrimitiveKind = 'number' | 'string' | 'boolean' | 'void' | 'never' | 'error';

export interface ObjectFieldType {
  readonly name: string;
  readonly type: Type;
}

export type Type =
  | { readonly kind: PrimitiveKind }
  | { readonly kind: 'typeParam'; readonly id: number; readonly name: string }
  | { readonly kind: 'array'; readonly element: Type }
  | {
      readonly kind: 'object';
      readonly name: string | null;
      readonly typeArgs: readonly Type[];
      readonly fields: readonly ObjectFieldType[];
    }
  | { readonly kind: 'enum'; readonly name: string; readonly typeArgs: readonly Type[] };

export const NUMBER: Type = { kind: 'number' };
export const STRING: Type = { kind: 'string' };
export const BOOLEAN: Type = { kind: 'boolean' };
export const VOID: Type = { kind: 'void' };
export const NEVER: Type = { kind: 'never' };
export const ERROR_TYPE: Type = { kind: 'error' };

export function typeParamType(id: number, name: string): Type {
  return { kind: 'typeParam', id, name };
}

export function arrayOf(element: Type): Type {
  return { kind: 'array', element };
}

export function objectType(
  name: string | null,
  fields: readonly ObjectFieldType[],
  typeArgs: readonly Type[] = [],
): Type {
  return { kind: 'object', name, typeArgs, fields };
}

export function enumType(name: string, typeArgs: readonly Type[] = []): Type {
  return { kind: 'enum', name, typeArgs };
}

export function substituteType(type: Type, mapping: ReadonlyMap<number, Type>): Type {
  switch (type.kind) {
    case 'typeParam':
      return mapping.get(type.id) ?? type;
    case 'array':
      return arrayOf(substituteType(type.element, mapping));
    case 'object':
      return objectType(
        type.name,
        type.fields.map((field) => ({ name: field.name, type: substituteType(field.type, mapping) })),
        type.typeArgs.map((arg) => substituteType(arg, mapping)),
      );
    case 'enum':
      return enumType(
        type.name,
        type.typeArgs.map((arg) => substituteType(arg, mapping)),
      );
    default:
      return type;
  }
}

export function isPrimitiveType(type: Type): boolean {
  return type.kind === 'number' || type.kind === 'string' || type.kind === 'boolean';
}

export function sameType(left: Type, right: Type): boolean {
  if (left.kind !== right.kind) {
    return false;
  }
  switch (left.kind) {
    case 'typeParam':
      return right.kind === 'typeParam' && left.id === right.id;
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
      return (
        right.kind === 'enum' &&
        right.name === left.name &&
        right.typeArgs.length === left.typeArgs.length &&
        left.typeArgs.every((arg, index) => sameType(arg, right.typeArgs[index]!))
      );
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
  if (from.kind === 'typeParam' || to.kind === 'typeParam') {
    return sameType(from, to);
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
    return (
      from.name === to.name &&
      from.typeArgs.length === to.typeArgs.length &&
      from.typeArgs.every((arg, index) => isAssignable(arg, to.typeArgs[index]!))
    );
  }
  return from.kind === to.kind;
}

export function typeToString(type: Type): string {
  switch (type.kind) {
    case 'typeParam':
      return type.name;
    case 'array':
      return `${typeToString(type.element)}[]`;
    case 'object': {
      if (type.name !== null) {
        if (type.typeArgs.length === 0) {
          return type.name;
        }
        return `${type.name}<${type.typeArgs.map(typeToString).join(', ')}>`;
      }
      return `{ ${type.fields.map((field) => `${field.name}: ${typeToString(field.type)}`).join(', ')} }`;
    }
    case 'enum':
      if (type.typeArgs.length === 0) {
        return type.name;
      }
      return `${type.name}<${type.typeArgs.map(typeToString).join(', ')}>`;
    case 'error':
      return '<error>';
    default:
      return type.kind;
  }
}
