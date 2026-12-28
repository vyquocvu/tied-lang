pub fn get_stdlib_module(specifier: &str) -> Option<&'static str> {
    match specifier {
        "std/option" => Some(STD_OPTION),
        "std/result" => Some(STD_RESULT),
        "std/array" => Some(STD_ARRAY),
        "std/string" => Some(STD_STRING),
        "std/io" => Some(STD_IO),
        _ => None,
    }
}

const STD_OPTION: &str = r#"export enum Option<T> {
  Some(T),
  None,
}

export function isSome<T>(opt: Option<T>): boolean {
  return match (opt) {
    Option.Some(_) => true,
    Option.None => false,
  };
}

export function isNone<T>(opt: Option<T>): boolean {
  return match (opt) {
    Option.Some(_) => false,
    Option.None => true,
  };
}

export function unwrapOr<T>(opt: Option<T>, fallback: T): T {
  return match (opt) {
    Option.Some(v) => v,
    Option.None => fallback,
  };
}
"#;

const STD_RESULT: &str = r#"export enum Result<T, E> {
  Ok(T),
  Err(E),
}

export function isOk<T, E>(res: Result<T, E>): boolean {
  return match (res) {
    Result.Ok(_) => true,
    Result.Err(_) => false,
  };
}

export function isErr<T, E>(res: Result<T, E>): boolean {
  return match (res) {
    Result.Ok(_) => false,
    Result.Err(_) => true,
  };
}

export function unwrapOr<T, E>(res: Result<T, E>, fallback: T): T {
  return match (res) {
    Result.Ok(v) => v,
    Result.Err(_) => fallback,
  };
}
"#;

const STD_ARRAY: &str = r#"export function sum(values: number[]): number {
  let total: number = 0;
  for (const v of values) {
    total += v;
  }
  return total;
}

export function containsNumber(values: number[], target: number): boolean {
  for (const v of values) {
    if (v === target) {
      return true;
    }
  }
  return false;
}

export function containsString(values: string[], target: string): boolean {
  for (const v of values) {
    if (v === target) {
      return true;
    }
  }
  return false;
}

export function reduce<T, A>(values: T[], init: A, f: (A, T) => A): A {
  let acc: A = init;
  for (const v of values) {
    acc = f(acc, v);
  }
  return acc;
}

export function forEach<T>(values: T[], f: (T) => void): void {
  for (const v of values) {
    f(v);
  }
}
"#;

const STD_STRING: &str = r#"export function isEmpty(s: string): boolean {
  return s === "";
}

export function repeat(s: string, count: number): string {
  let out: string = "";
  for (let i: number = 0; i < count; i++) {
    out = out + s;
  }
  return out;
}
"#;

const STD_IO: &str = r#"import { Result } from "std/result";

export function logLine(s: string): void {
  console.log(s);
}

export function args(): string[] {
  return __tiedArgs();
}

export function readTextFile(path: string): Result<string, string> {
  return __tiedReadFile(
    path,
    (text: string): Result<string, string> => Result.Ok(text),
    (err: string): Result<string, string> => Result.Err(err),
  );
}
"#;
