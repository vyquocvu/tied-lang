# TiedScript Syntax Reference (v0.9.1)

This document describes the TiedScript v0.9.1 syntax and language rules.
For a practical workflow guide, see [`GUIDE.md`](./GUIDE.md).

> **JS is freestyle. Tied is first.**  
> TiedScript keeps JavaScript's shape, but every type, binding, and control path
> must be known at compile time. Inference is allowed only when unambiguous.

TiedScript uses JavaScript-shaped syntax with strict static semantics. The
compiler emits either plain JavaScript (for V8 / Node.js) or native executables
via C11 (`--target native` / `tiedc`).

## 1. Source files and program structure

### File extension

- Source files use the `.tied` extension.

### Top-level declarations only

A program is a sequence of top-level declarations. Top-level statements are not
allowed.

Supported declarations:

- `import` / `export`
- `function` / `async function` (returns `Promise<T>`)
- `extern function` (JS target only; rejected with `E0238` on native)
- `type` (object alias with optional `readonly` and `field?: T`)
- `enum` (tagged unions)

Example:

```tied
type Point = { x: number, y: number };

enum Color { Red, Green, Blue }

function main(): void {
  console.log("ok");
}
```

### Entry point

Every program must define `main`:

```tied
function main(): void {
  // ...
}
```

Rules:

- `main` must not declare type parameters
- `main` must have no parameters
- `main` must return `void` (or omit the return type)

The compiler appends a call to `main()` in generated JavaScript.

### Declaration order

Declarations may appear in any order. Functions can call functions declared
later; mutual recursion is allowed.

## 2. Lexical syntax

### Comments

```tied
// line comment

/* block comment */
/* nested /* block */ comment */
```

Block comments nest.

### Whitespace

Spaces, tabs, newlines, and carriage returns are whitespace.

### Semicolons

Semicolons are required where a statement/expression statement ends. There is no
automatic semicolon insertion.

### Identifiers

Syntax (ASCII):

- start: `a-z`, `A-Z`, `_`
- continue: start chars plus `0-9`

Examples: `name`, `Point2`, `_value`, `snake_case`.

Rules:

- cannot start with `__tied` (reserved for compiler-generated names)
- cannot be `__proto__`
- cannot use reserved words / built-in protected names as user declarations
- `_` is a normal identifier in expressions/declarations, but acts as wildcard
  in `match` patterns

Reserved/protected names include JavaScript reserved words and runtime/compiler
names such as `console`, `globalThis`, `console.log`, and `panic`.

### Keywords

```text
function let const return if else while for break continue
match type enum true false
```

### Literals

#### Number literals

Supported forms:

- decimal: `0`, `42`, `1_000`, `3.14`, `1.5e2`, `1e-3`
- binary: `0b1010`, `0B1_0`
- octal: `0o17`
- hex: `0xff`, `0XFF`

Rules:

- decimal literals cannot have invalid leading-zero forms like `01`
- underscores are allowed only between digits (not leading/trailing/adjacent)
- literals must be finite

#### String literals

Double-quoted only:

```tied
"hello"
"line\nbreak"
"quote: \"hi\""
"unicode: \u{1F600}"
```

Supported escapes:

- `\\`
- `\"`
- `\n`
- `\r`
- `\t`
- `\0`
- `\u{...}` (1–6 hex digits, valid Unicode code point)

Single-quoted strings and template literals are not supported.

#### Boolean literals

```tied
true
false
```

#### Array literals

```tied
[1, 2, 3]
[]
[pointA, pointB]
```

Trailing commas are allowed.

#### Object literals

```tied
{ x: 1, y: 2 }
{ x, y }          // shorthand
{ type: "node" }  // keyword property names allowed
```

Rules:

- fields use `name: expr` or shorthand `name`
- duplicate fields are errors
- no spread, computed keys, methods, or getters/setters
- `__proto__` is not allowed as a field name

## 3. Types

### Primitive/builtin types

- `number`
- `string`
- `boolean`
- `void` (function return type only)
- `never` (internal/diverging type; cannot be written as a normal annotation)

### Array types

```tied
number[]
string[][]
Point[]
```

### Object type aliases

Object shapes are declared with `type`:

```tied
type Point = { x: number, y: number };
```

Generic object aliases:

```tied
type Pair<A, B> = { first: A, second: B };
type Box<T> = { value: T };
```

Rules:

- aliases declare object shapes only (no primitive aliases like `type N = number;`)
- at least one field is required
- field names must be unique
- aliases are structural and exact (same field set and compatible field types)
- recursive object aliases are not supported

### Enum types

```tied
enum Shape {
  Circle(number),
  Rect(number, number),
  Point,
}
```

Generic enums:

```tied
enum Option<T> {
  Some(T),
  None,
}

enum Result<T, E> {
  Ok(T),
  Err(E),
}
```

Rules:

- at least one variant is required
- variant names must be unique within the enum
- unit variants are written without parentheses (`None`)
- payload variants declare zero or more payload types (`Some(T)`)
- recursive generic enums are allowed (e.g. `List<T>`)

### Type parameters and type arguments

Type parameters can be declared on functions, type aliases, and enums:

```tied
function id<T>(value: T): T { return value; }
type Box<T> = { value: T };
enum Option<T> { Some(T), None }
```

Type arguments use angle brackets:

```tied
Option<number>
Result<string, number>
Pair<Option<string>, number[]>
```

Rules:

- type argument count must match the declaration
- empty type argument lists (`<>`) are invalid
- nested type arguments are supported

## 4. Declarations

### Function declarations

```tied
function add(a: number, b: number): number {
  return a + b;
}

function log(message: string): void {
  console.log(message);
}

function log2(message: string) { // return type omitted => void
  console.log(message);
}
```

Rules:

- parameters require type annotations
- return type is optional; omitted means `void`
- non-`void` functions must return on every path
- `return;` is only valid in `void` functions
- functions are declarations, not values

Generic functions:

```tied
function identity<T>(value: T): T {
  return value;
}
```

- call-site type args may be inferred or explicit: `identity(1)`, `identity<number>(1)`
- `main` cannot be generic

### Type alias declarations

```tied
type User = { id: number, name: string };
type Pair<A, B> = { first: A, second: B };
```

### Enum declarations

```tied
enum Direction { Up, Down, Left, Right }
enum Option<T> { Some(T), None }
```

## 5. Statements

### Variable declarations (`let` / `const`)

```tied
const x = 1;
let count: number = 0;
count = count + 1;
```

Rules:

- initializer is required
- optional type annotation is allowed
- `const` is deeply immutable through that binding
- `let` may be reassigned/mutated
- `void` cannot be stored in a variable

### Expression statements

Any expression followed by `;` is a statement:

```tied
console.log("hi");
add(1, 2);
x++;
```

### Block statements

```tied
{
  let x = 1;
  console.log(x);
}
```

Blocks create lexical scope.

### `if` / `else`

```tied
if (n > 0) {
  console.log("positive");
} else if (n === 0) {
  console.log("zero");
} else {
  console.log("negative");
}
```

Rules:

- condition must be `boolean`
- parentheses and braces are required
- `if` is a statement (not an expression)

### `while`

```tied
while (count > 0) {
  count -= 1;
}
```

- condition must be `boolean`
- braces required

### C-style `for`

```tied
for (let i = 0; i < 3; i++) {
  console.log(i);
}

for (;;) {
  break;
}
```

Forms:

- init: `let`/`const` declaration, expression, or empty
- condition: boolean expression or empty
- update: expression or empty

`continue` in a `for` loop still executes the update expression.

### `for...of`

```tied
for (const value of values) {
  console.log(value);
}

for (let value of values) {
  value += 1;
  console.log(value);
}
```

Rules:

- iterable must be an array
- loop binding is scoped to the loop
- use `let` for a mutable loop binding, `const` for immutable

### `return`

```tied
return;
return value;
```

- `return;` only in `void` functions
- `return value;` must match the function return type

### `break` and `continue`

```tied
while (true) {
  break;
}

for (const x of xs) {
  continue;
}
```

Valid only inside loops.

### Empty statement

```tied
;
```

## 6. Expressions

### Primary expressions

- identifiers: `value`
- number/string/boolean literals
- parentheses: `(expr)`
- array literals: `[1, 2]`
- object literals: `{ x: 1 }`

### Member access and indexing

```tied
point.x
values[0]
matrix[i][j]
```

- `.field` reads object fields
- `.length` reads array length (read-only)
- indexing requires a `number` index
- array indexing is bounds-checked at runtime

### Calls

```tied
console.log("hi")
add(1, 2)
identity<number>(1)
Option.Some(42)
```

Callable forms:

- named functions
- builtins (`console.log`, `panic`)
- enum variant constructors (`Enum.Variant(...)`)

Functions are not values; you cannot call an arbitrary expression result except
through these supported forms.

### Unary expressions

```tied
-x
!done
++count
--count
```

Rules:

- unary `-` requires `number`
- `!` requires `boolean`
- `++` / `--` require a mutable numeric target (variable, object field, array element)

### Postfix update expressions

```tied
count++
count--
point.x++
values[i]--
```

Rules:

- numeric mutable target only
- expression type is `void` (statement-use only)

### Binary expressions

Arithmetic:

```tied
a + b
a - b
a * b
a / b
a % b
```

- `+` supports `number + number` and `string + string`
- other arithmetic operators require `number`

Comparison:

```tied
a < b
a <= b
a > b
a >= b
```

- numeric only

Equality:

```tied
a === b
a !== b
```

- strict only
- both sides must be the same primitive type (`number`, `string`, or `boolean`)
- objects/arrays/enums are not comparable with `===`

Logical (short-circuiting):

```tied
a && b
a || b
```

- boolean only

### Conditional (ternary) expression

```tied
const label = ok ? "yes" : "no";
```

Rules:

- condition must be boolean
- both branches must produce compatible types (or one side may be `never`)

### Assignment expressions

```tied
x = 1
point.x = 2
values[0] = 3
total += 1
total -= 1
total *= 2
total /= 2
total %= 2
```

Rules:

- target must be mutable (`let` binding path)
- target type is preserved
- compound assignments (`+=` etc.) require numeric targets/values
- assignment expressions evaluate to `void`

### `match` expression

`match` is an expression (and can produce a value):

```tied
function describe(value: Option<number>): string {
  return match (value) {
    Option.Some(n) => n > 0 ? "some" : "zero-or-negative",
    Option.None => "none",
  };
}
```

Syntax:

```tied
match (scrutinee) {
  Pattern => expression,
  Pattern => expression,
}
```

Pattern forms:

- wildcard: `_`
- unit variant: `Enum.Variant`
- payload variant: `Enum.Variant(binding1, binding2, ...)`
- payload ignore slot: `_` inside payload (`Enum.Pair(_, second)`)

Rules:

- scrutinee must be an enum value
- patterns must match the scrutinee enum
- payload arity must match the variant
- bindings are immutable and scoped to the arm
- all arms must return compatible types
- match must be exhaustive (cover all variants, or include `_`)
- duplicate/unreachable arms are errors
- arms are comma-separated; trailing comma is allowed

## 7. Generics and type inference

TiedScript supports generics on:

- functions
- enums
- object type aliases

### Generic declarations

```tied
function identity<T>(value: T): T { return value; }

type Box<T> = { value: T };

enum Option<T> { Some(T), None }
```

### Inference

Type arguments are inferred from:

- call arguments
- expected result type (annotation, return type, parameter context, etc.)

Examples:

```tied
const n = identity(1);                  // T = number
const s = identity("hi");               // T = string
const x: Option<number> = Option.None;  // T inferred from expected type
```

### Explicit type arguments

```tied
identity<number>(1)
Option.Some<string>("hi")
```

Explicit type arguments override/define the type arguments at the call site.

### Generic constraints and limits

- no trait/bounds syntax
- no higher-kinded types
- no variance annotations
- no specialization
- type parameters are erased in generated JavaScript

## 8. Builtins

Only two builtins are available:

### `console.log(value: number | string | boolean): void`

Prints one value as a line (maps to `console.log` in JS).

```tied
console.log("hello");
console.log(42);
console.log(true);
```

### `panic(message: string): never`

Throws a runtime error and diverges.

```tied
panic("unreachable");
```

`panic` cannot be shadowed or redeclared. `console` is reserved; only `console.log(...)` is supported.

## 9. Operators and precedence (high to low)

1. assignment: `=`, `+=`, `-=`, `*=`, `/=`, `%=` (right-associative)
2. conditional: `? :` (right-associative)
3. logical or: `||`
4. logical and: `&&`
5. equality: `===`, `!==`
6. comparison: `<`, `<=`, `>`, `>=`
7. additive: `+`, `-`
8. multiplicative: `*`, `/`, `%`
9. unary: `-`, `!`, `++`, `--` (prefix)
10. postfix/call/member/index: `call()`, `.field`, `[index]`, `x++`, `x--`

## 10. Runtime behavior notes

- Array indexing throws a `RangeError` when out of bounds or not a non-negative integer.
- `panic(...)` throws a JavaScript `Error`.
- Generated code is strict-mode JavaScript wrapped in an IIFE.
- Enums are represented as plain objects with `tag` and `values`.

## 11. Unsupported features (by design in v0.3)

Not supported:

- imports/exports/modules
- classes, interfaces, methods
- `null`, `undefined`, optional chaining, nullish coalescing
- function values, closures, arrow functions, callbacks
- `==` / `!=`
- template literals / single-quoted strings
- destructuring, spread/rest
- `switch`, `try/catch`, `do...while`, `for...in`
- tuple types, union/intersection types
- traits/bounds and generic constraints
- user-defined operators
- standard library beyond `console.log` and `panic`

## 12. Quick syntax checklist

- [ ] File ends with `.tied`
- [ ] Program has `main(): void`
- [ ] Every statement ends with `;`
- [ ] Conditions are boolean
- [ ] Use `===` / `!==`
- [ ] `const` for immutable bindings, `let` for mutable
- [ ] `match` covers all enum variants
- [ ] Empty arrays have a known type (`number[]`, etc.)
