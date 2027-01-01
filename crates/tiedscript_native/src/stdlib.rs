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
        "std/async" => Some(STD_ASYNC),
        "std/path" => Some(STD_PATH),
        "std/map" => Some(STD_MAP),
        "std/test" => Some(STD_TEST),
        _ => None,
    }
}

const STD_TEST: &str = r#"export function assert(condition: boolean, message: string): void {
  if (!condition) { panic(message); }
}

export function assertEqualNumber(actual: number, expected: number): void {
  if (actual !== expected) { panic("numbers are not equal"); }
}

export function assertEqualString(actual: string, expected: string): void {
  if (actual !== expected) { panic("strings are not equal"); }
}

export function assertEqualBool(actual: boolean, expected: boolean): void {
  if (actual !== expected) { panic("booleans are not equal"); }
}
"#;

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

export function map<T, U>(opt: Option<T>, f: (T) => U): Option<U> {
  return match (opt) {
    Option.Some(v) => Option.Some(f(v)),
    Option.None => Option.None,
  };
}

export function andThen<T, U>(opt: Option<T>, f: (T) => Option<U>): Option<U> {
  return match (opt) {
    Option.Some(v) => f(v),
    Option.None => Option.None,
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

export function map<T, E, U>(res: Result<T, E>, f: (T) => U): Result<U, E> {
  return match (res) {
    Result.Ok(v) => Result.Ok(f(v)),
    Result.Err(e) => Result.Err(e),
  };
}

export function mapErr<T, E, F>(res: Result<T, E>, f: (E) => F): Result<T, F> {
  return match (res) {
    Result.Ok(v) => Result.Ok(v),
    Result.Err(e) => Result.Err(f(e)),
  };
}

export function andThen<T, E, U>(res: Result<T, E>, f: (T) => Result<U, E>): Result<U, E> {
  return match (res) {
    Result.Ok(v) => f(v),
    Result.Err(e) => Result.Err(e),
  };
}
"#;

const STD_ARRAY: &str = r#"import { Option } from "std/option";

export function isEmpty<T>(values: T[]): boolean {
  return values.length === 0;
}

export function sum(values: number[]): number {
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

export function concat<T>(a: T[], b: T[]): T[] {
  let out: T[] = a;
  for (const item of b) {
    out = append(out, item);
  }
  return out;
}

export function reverse<T>(values: T[]): T[] {
  let out: T[] = [];
  for (let i: number = values.length - 1; i >= 0; i--) {
    out = append(out, values[i]);
  }
  return out;
}

export function find<T>(values: T[], pred: (T) => boolean): Option<T> {
  for (const item of values) {
    if (pred(item)) {
      return Option.Some(item);
    }
  }
  return Option.None;
}

export function some<T>(values: T[], pred: (T) => boolean): boolean {
  for (const item of values) {
    if (pred(item)) {
      return true;
    }
  }
  return false;
}

export function every<T>(values: T[], pred: (T) => boolean): boolean {
  for (const item of values) {
    if (!pred(item)) {
      return false;
    }
  }
  return true;
}

export function flatMap<T, R>(values: T[], f: (T) => R[]): R[] {
  let out: R[] = [];
  for (const item of values) {
    const chunk = f(item);
    for (const elem of chunk) {
      out = append(out, elem);
    }
  }
  return out;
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

export function join(parts: string[], sep: string): string {
  let out: string = "";
  for (let i: number = 0; i < parts.length; i++) {
    if (i > 0) {
      out = out + sep;
    }
    out = out + parts[i];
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

export function removeFile(path: string): Result<boolean, string> {
  return __tiedRemoveFile(
    path,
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

const STD_ASYNC: &str = r#"export function all<T>(tasks: Promise<T>[]): Promise<T[]> {
  return __tiedPromiseAll(tasks);
}

export function race<T>(tasks: Promise<T>[]): Promise<T> {
  return __tiedPromiseRace(tasks);
}
"#;

const STD_PATH: &str = r#"import { len, slice, split, endsWith, startsWith, indexOf } from "std/string";

function toSlashes(p: string): string {
  const parts = split(p, "\\");
  let out = "";
  for (let i = 0; i < parts.length; i++) {
    if (i > 0) {
      out = out + "/";
    }
    out = out + parts[i];
  }
  return out;
}

export function join(a: string, b: string): string {
  const na = toSlashes(a);
  const nb = toSlashes(b);
  if (na === "") {
    return nb;
  }
  if (nb === "") {
    return na;
  }
  const left = endsWith(na, "/") ? slice(na, 0, len(na) - 1) : na;
  const right = startsWith(nb, "/") ? slice(nb, 1, len(nb)) : nb;
  return `${left}/${right}`;
}

export function basename(p: string): string {
  const norm = toSlashes(p);
  if (norm === "" || norm === "/") {
    return norm;
  }
  const clean = endsWith(norm, "/") ? slice(norm, 0, len(norm) - 1) : norm;
  const parts = split(clean, "/");
  return parts[parts.length - 1];
}

export function dirname(p: string): string {
  const norm = toSlashes(p);
  if (norm === "" || indexOf(norm, "/") < 0) {
    return ".";
  }
  const clean = endsWith(norm, "/") && len(norm) > 1 ? slice(norm, 0, len(norm) - 1) : norm;
  const parts = split(clean, "/");
  if (parts.length <= 1) {
    return ".";
  }
  let out = "";
  for (let i = 0; i < parts.length - 1; i++) {
    if (i > 0) {
      out = out + "/";
    }
    out = out + parts[i];
  }
  return out === "" ? "/" : out;
}

export function extname(p: string): string {
  const base = basename(p);
  const parts = split(base, ".");
  if (parts.length <= 1) {
    return "";
  }
  if (parts.length === 2 && parts[0] === "") {
    return "";
  }
  return `.${parts[parts.length - 1]}`;
}
"#;

const STD_JSON: &str = r#"import { Result } from "std/result";
import { len, slice } from "std/string";
import { append } from "std/array";

export enum JsonEntry {
  Pair(string, JsonValue),
}

export enum JsonValue {
  Null,
  Bool(boolean),
  Num(number),
  Str(string),
  Arr(JsonValue[]),
  Obj(JsonEntry[]),
}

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

export function stringifyValue(v: JsonValue): string {
  return match (v) {
    JsonValue.Null => "null",
    JsonValue.Bool(b) => stringifyBool(b),
    JsonValue.Num(n) => stringifyNumber(n),
    JsonValue.Str(s) => stringifyString(s),
    JsonValue.Arr(items) => stringifyArray(items),
    JsonValue.Obj(entries) => stringifyObject(entries),
  };
}

function stringifyArray(items: JsonValue[]): string {
  let out = "[";
  for (let i = 0; i < items.length; i++) {
    if (i > 0) {
      out = out + ",";
    }
    out = out + stringifyValue(items[i]);
  }
  return out + "]";
}

function stringifyObject(entries: JsonEntry[]): string {
  let out = "{";
  for (let i = 0; i < entries.length; i++) {
    if (i > 0) {
      out = out + ",";
    }
    const pairText = match (entries[i]) {
      JsonEntry.Pair(k, val) => `${stringifyString(k)}:${stringifyValue(val)}`,
    };
    out = out + pairText;
  }
  return out + "}";
}

enum ParseOut {
  Ok(JsonValue, number),
  Err(string),
}

enum StrOut {
  Ok(string, number),
  Err(string),
}

function skipWs(s: string, startPos: number, total: number): number {
  let p = startPos;
  while (p < total) {
    const ch = slice(s, p, p + 1);
    if (ch === " " || ch === "\n" || ch === "\r" || ch === "\t") {
      p += 1;
    } else {
      break;
    }
  }
  return p;
}

function parseJsonString(s: string, startPos: number, total: number): StrOut {
  let p = startPos + 1;
  let out = "";
  while (p < total) {
    const ch = slice(s, p, p + 1);
    if (ch === "\"") {
      return StrOut.Ok(out, p + 1);
    }
    if (ch === "\\") {
      p += 1;
      if (p >= total) {
        return StrOut.Err("unterminated escape sequence");
      }
      const esc = slice(s, p, p + 1);
      if (esc === "\"") {
        out = out + "\"";
      } else if (esc === "\\") {
        out = out + "\\";
      } else if (esc === "/") {
        out = out + "/";
      } else if (esc === "n") {
        out = out + "\n";
      } else if (esc === "r") {
        out = out + "\r";
      } else if (esc === "t") {
        out = out + "\t";
      } else {
        return StrOut.Err("unsupported escape sequence");
      }
      p += 1;
    } else {
      out = out + ch;
      p += 1;
    }
  }
  return StrOut.Err("unterminated string");
}

function parseJsonArray(s: string, startPos: number, total: number): ParseOut {
  let p = skipWs(s, startPos + 1, total);
  let items: JsonValue[] = [];
  if (p < total && slice(s, p, p + 1) === "]") {
    return ParseOut.Ok(JsonValue.Arr(items), p + 1);
  }
  while (p < total) {
    const elemRes = parseJsonAt(s, p, total);
    const nextPos = match (elemRes) {
      ParseOut.Ok(_, np) => np,
      ParseOut.Err(_) => -1,
    };
    if (nextPos < 0) {
      return elemRes;
    }
    items = match (elemRes) {
      ParseOut.Ok(val, _) => append(items, val),
      ParseOut.Err(_) => items,
    };
    p = skipWs(s, nextPos, total);
    if (p >= total) {
      return ParseOut.Err("unterminated array");
    }
    const sep = slice(s, p, p + 1);
    if (sep === "]") {
      return ParseOut.Ok(JsonValue.Arr(items), p + 1);
    }
    if (sep !== ",") {
      return ParseOut.Err("expected ',' or ']' in array");
    }
    p = skipWs(s, p + 1, total);
  }
  return ParseOut.Err("unterminated array");
}

function parseJsonObject(s: string, startPos: number, total: number): ParseOut {
  let p = skipWs(s, startPos + 1, total);
  let entries: JsonEntry[] = [];
  if (p < total && slice(s, p, p + 1) === "}") {
    return ParseOut.Ok(JsonValue.Obj(entries), p + 1);
  }
  while (p < total) {
    if (slice(s, p, p + 1) !== "\"") {
      return ParseOut.Err("expected string key in object");
    }
    const keyRes = parseJsonString(s, p, total);
    const afterKey = match (keyRes) {
      StrOut.Ok(_, np) => np,
      StrOut.Err(_) => -1,
    };
    if (afterKey < 0) {
      return match (keyRes) {
        StrOut.Ok(_, _) => ParseOut.Err("invalid key"),
        StrOut.Err(msg) => ParseOut.Err(msg),
      };
    }
    const keyText = match (keyRes) {
      StrOut.Ok(k, _) => k,
      StrOut.Err(_) => "",
    };
    p = skipWs(s, afterKey, total);
    if (p >= total || slice(s, p, p + 1) !== ":") {
      return ParseOut.Err("expected ':' after object key");
    }
    p = skipWs(s, p + 1, total);
    const valRes = parseJsonAt(s, p, total);
    const afterVal = match (valRes) {
      ParseOut.Ok(_, np) => np,
      ParseOut.Err(_) => -1,
    };
    if (afterVal < 0) {
      return valRes;
    }
    entries = match (valRes) {
      ParseOut.Ok(val, _) => append(entries, JsonEntry.Pair(keyText, val)),
      ParseOut.Err(_) => entries,
    };
    p = skipWs(s, afterVal, total);
    if (p >= total) {
      return ParseOut.Err("unterminated object");
    }
    const sep = slice(s, p, p + 1);
    if (sep === "}") {
      return ParseOut.Ok(JsonValue.Obj(entries), p + 1);
    }
    if (sep !== ",") {
      return ParseOut.Err("expected ',' or '}' in object");
    }
    p = skipWs(s, p + 1, total);
  }
  return ParseOut.Err("unterminated object");
}

function parseJsonAt(s: string, startPos: number, total: number): ParseOut {
  const p = skipWs(s, startPos, total);
  if (p >= total) {
    return ParseOut.Err("unexpected end of JSON input");
  }
  const ch = slice(s, p, p + 1);
  if (ch === "\"") {
    return match (parseJsonString(s, p, total)) {
      StrOut.Ok(strVal, np) => ParseOut.Ok(JsonValue.Str(strVal), np),
      StrOut.Err(msg) => ParseOut.Err(msg),
    };
  }
  if (ch === "[") {
    return parseJsonArray(s, p, total);
  }
  if (ch === "{") {
    return parseJsonObject(s, p, total);
  }
  if (slice(s, p, p + 4) === "null") {
    return ParseOut.Ok(JsonValue.Null, p + 4);
  }
  if (slice(s, p, p + 4) === "true") {
    return ParseOut.Ok(JsonValue.Bool(true), p + 4);
  }
  if (slice(s, p, p + 5) === "false") {
    return ParseOut.Ok(JsonValue.Bool(false), p + 5);
  }
  let end = p;
  while (end < total) {
    const nc = slice(s, end, end + 1);
    if (
      nc === "," ||
      nc === "]" ||
      nc === "}" ||
      nc === " " ||
      nc === "\n" ||
      nc === "\r" ||
      nc === "\t"
    ) {
      break;
    }
    end += 1;
  }
  const token = slice(s, p, end);
  return match (parseNumber(token)) {
    Result.Ok(numVal) => ParseOut.Ok(JsonValue.Num(numVal), end),
    Result.Err(err) => ParseOut.Err(err),
  };
}

function finishParse(s: string, val: JsonValue, pos: number, total: number): Result<JsonValue, string> {
  const rest = skipWs(s, pos, total);
  return rest === total ? Result.Ok(val) : Result.Err("unexpected trailing characters");
}

export function parseValue(s: string): Result<JsonValue, string> {
  const total = len(s);
  return match (parseJsonAt(s, 0, total)) {
    ParseOut.Ok(val, pos) => finishParse(s, val, pos, total),
    ParseOut.Err(msg) => Result.Err(msg),
  };
}
"#;

const STD_MAP: &str = r#"import { Option } from "std/option";
import { append } from "std/array";

export enum MapEntry<V> {
  Pair(string, V),
}

export function empty<V>(): MapEntry<V>[] {
  const out: MapEntry<V>[] = [];
  return out;
}

export function size<V>(m: MapEntry<V>[]): number {
  return m.length;
}

export function has<V>(m: MapEntry<V>[], key: string): boolean {
  for (const entry of m) {
    const matched = match (entry) {
      MapEntry.Pair(k, _) => k === key,
    };
    if (matched) {
      return true;
    }
  }
  return false;
}

export function get<V>(m: MapEntry<V>[], key: string): Option<V> {
  for (const entry of m) {
    const found: Option<V> = match (entry) {
      MapEntry.Pair(k, v) => k === key ? Option.Some(v) : Option.None,
    };
    const ok = match (found) {
      Option.Some(_) => true,
      Option.None => false,
    };
    if (ok) {
      return found;
    }
  }
  return Option.None;
}

export function set<V>(m: MapEntry<V>[], key: string, value: V): MapEntry<V>[] {
  let out: MapEntry<V>[] = [];
  let replaced = false;
  for (const entry of m) {
    const isMatch = match (entry) {
      MapEntry.Pair(k, _) => k === key,
    };
    if (isMatch) {
      out = append(out, MapEntry.Pair(key, value));
      replaced = true;
    } else {
      out = append(out, entry);
    }
  }
  if (!replaced) {
    out = append(out, MapEntry.Pair(key, value));
  }
  return out;
}

export function remove<V>(m: MapEntry<V>[], key: string): MapEntry<V>[] {
  let out: MapEntry<V>[] = [];
  for (const entry of m) {
    const isMatch = match (entry) {
      MapEntry.Pair(k, _) => k === key,
    };
    if (!isMatch) {
      out = append(out, entry);
    }
  }
  return out;
}

export function keys<V>(m: MapEntry<V>[]): string[] {
  let out: string[] = [];
  for (const entry of m) {
    const k = match (entry) {
      MapEntry.Pair(entryKey, _) => entryKey,
    };
    out = append(out, k);
  }
  return out;
}

export function values<V>(m: MapEntry<V>[]): V[] {
  let out: V[] = [];
  for (const entry of m) {
    const v = match (entry) {
      MapEntry.Pair(_, entryVal) => entryVal,
    };
    out = append(out, v);
  }
  return out;
}
"#;
