pub fn get_stdlib_module(specifier: &str) -> Option<&'static str> {
    match specifier {
        "std/option" => Some(STD_OPTION),
        "std/result" => Some(STD_RESULT),
        "std/array" => Some(STD_ARRAY),
        "std/string" => Some(STD_STRING),
        "std/io" => Some(STD_IO),
        "std/math" => Some(STD_MATH),
        "std/fs" => Some(STD_FS),
        "std/env" => Some(STD_ENV),
        "std/time" => Some(STD_TIME),
        "std/json" => Some(STD_JSON),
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

export function append<T>(values: T[], item: T): T[] {
  return __tiedArrAppend(values, item);
}

export function slice<T>(values: T[], start: number, end: number): T[] {
  return __tiedArrSlice(values, start, end);
}

export function map<T, R>(values: T[], f: (T) => R): R[] {
  return __tiedArrMap(values, f);
}

export function filter<T>(values: T[], pred: (T) => boolean): T[] {
  return __tiedArrFilter(values, pred);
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

export function trim(s: string): string {
  return __tiedStrTrim(s);
}

export function startsWith(s: string, prefix: string): boolean {
  return __tiedStrStartsWith(s, prefix);
}

export function endsWith(s: string, suffix: string): boolean {
  return __tiedStrEndsWith(s, suffix);
}

export function toUpper(s: string): string {
  return __tiedStrToUpper(s);
}

export function toLower(s: string): string {
  return __tiedStrToLower(s);
}

export function len(s: string): number {
  return __tiedStrLen(s);
}

export function split(s: string, sep: string): string[] {
  return __tiedStrSplit(s, sep);
}

export function indexOf(s: string, needle: string): number {
  return __tiedStrIndexOf(s, needle);
}

export function replace(s: string, target: string, replacement: string): string {
  return __tiedStrReplace(s, target, replacement);
}

export function slice(s: string, start: number, end: number): string {
  return __tiedStrSlice(s, start, end);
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

const STD_MATH: &str = r#"export function abs(x: number): number {
  return x < 0 ? -x : x;
}

export function min(a: number, b: number): number {
  return a < b ? a : b;
}

export function max(a: number, b: number): number {
  return a > b ? a : b;
}

export function clamp(x: number, lo: number, hi: number): number {
  if (x < lo) {
    return lo;
  }
  if (x > hi) {
    return hi;
  }
  return x;
}

export function sign(x: number): number {
  if (x < 0) {
    return -1;
  }
  if (x > 0) {
    return 1;
  }
  return 0;
}

export function isEven(n: number): boolean {
  return n % 2 === 0;
}

export function isOdd(n: number): boolean {
  return n % 2 !== 0;
}
"#;

const STD_FS: &str = r#"import { Result } from "std/result";

export function exists(path: string): boolean {
  return __tiedFileExists(path);
}

export function writeTextFile(path: string, content: string): Result<boolean, string> {
  return __tiedWriteFile(
    path,
    content,
    (ok: boolean): Result<boolean, string> => Result.Ok(ok),
    (err: string): Result<boolean, string> => Result.Err(err),
  );
}
"#;

const STD_ENV: &str = r#"import { Option } from "std/option";

export function getEnv(name: string): Option<string> {
  return __tiedGetEnv(
    name,
    (val: string): Option<string> => Option.Some(val),
    (): Option<string> => Option.None,
  );
}
"#;

const STD_TIME: &str = r#"export function sleep(ms: number): Promise<void> {
  return __tiedSleepMs(ms);
}
"#;

const STD_JSON: &str = r#"import { Result } from "std/result";

export function stringifyNumber(n: number): string {
  return `${n}`;
}

export function stringifyBool(b: boolean): string {
  return b ? "true" : "false";
}

export function stringifyString(s: string): string {
  return __tiedJsonQuoteStr(s);
}

export function parseBool(s: string): Result<boolean, string> {
  return match (s) {
    "true" => Result.Ok(true),
    "false" => Result.Ok(false),
    _ => Result.Err("invalid boolean literal"),
  };
}

export function parseNumber(s: string): Result<number, string> {
  return __tiedJsonParseNum(
    s,
    (n: number): Result<number, string> => Result.Ok(n),
    (err: string): Result<number, string> => Result.Err(err),
  );
}
"#;


