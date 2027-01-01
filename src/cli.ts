import { spawnSync } from 'node:child_process';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, watch, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { basename, dirname, extname, join, relative, resolve } from 'node:path';
import { compile, compileBundle, compileBundleToC, compileModules, compileToC } from './compiler.js';
import { formatTiedSource } from './fmt.js';
import { lex } from './lexer.js';
import { runLspServer } from './lsp.js';
import { parse } from './parser.js';
import {
  formatDiagnostics,
  SourceFile,
  type Diagnostic,
} from './diagnostics.js';
import { VERSION } from './version.js';

export interface CliIO {
  readonly stdout: (text: string) => void;
  readonly stderr: (text: string) => void;
  readonly color: boolean;
  readonly cwd: string;
  readonly env: NodeJS.ProcessEnv;
}

type Command = 'build' | 'check' | 'run' | 'test' | 'eval' | 'repl' | 'fmt' | 'watch' | 'lsp';

const HELP = `TiedScript ${VERSION} - JavaScript syntax with Rust-style strictness, compiled to JavaScript

Usage:
  tied build <file.tied> [-o <out.js>] [--emit-modules] [--deny-warnings]
  tied check <file.tied> [--deny-warnings]
  tied run <file.tied> [--deny-warnings] [-- <args>...]
  tied test <file.tied> [--target js|native|both] [--json]
  tied eval <code> [--target js|native]
  tied repl
  tied fmt <file.tied> [--check]
  tied watch <file.tied> [--deny-warnings]
  tied lsp
  tied --help
  tied --version

Commands:
  build   Compile a .tied file to JavaScript
          (default output: <name>.js next to the input file)
  check   Type-check a .tied file without writing output
  run     Compile and run a .tied file with Node.js (with .tied stack traces)
  test    Run top-level test_* functions on JS, Native, or both targets
  eval    Compile and run a TiedScript snippet directly
  repl    Start an interactive TiedScript REPL
  fmt     Format a .tied file in canonical style
  watch   Watch a .tied file and its imports and recompile incrementally
  lsp     Start the Language Server Protocol server on stdio

Options:
  -o, --output <path>   Write output to <path>; use "-" for stdout (build only)
      --target <target> Target backend: js (default) or native (build/run)
      --format <fmt>    JS module format: cjs (default) or esm (build only)
      --minify          Minify generated JavaScript output (build only)
      --emit-modules    Emit one .js file per module (build only)
      --check           Verify formatting without writing (fmt only)
      --deny-warnings   Exit with a failure if the compiler reports warnings
  -h, --help            Show this help
  -V, --version         Show the version

Exit codes:
  0  success
  1  compilation, I/O, or program failure
  2  invalid command-line usage
`;

function errorMessage(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

function minifyJs(code: string): string {
  let out = '';
  let i = 0;
  let pendingSpace = false;
  const isIdent = (ch: string): boolean => /[A-Za-z0-9_$]/.test(ch);
  while (i < code.length) {
    const ch = code[i]!;
    const next = code[i + 1] ?? '';
    if (ch === '/' && next === '/') {
      while (i < code.length && code[i] !== '\n') i += 1;
      continue;
    }
    if (ch === '/' && next === '*') {
      i += 2;
      while (i < code.length && !(code[i] === '*' && code[i + 1] === '/')) i += 1;
      i += 2;
      continue;
    }
    if (ch === '"' || ch === "'" || ch === '`') {
      if (pendingSpace && out.length > 0 && isIdent(out[out.length - 1]!)) {
        out += ' ';
      }
      pendingSpace = false;
      const quote = ch;
      out += quote;
      i += 1;
      while (i < code.length) {
        const sc = code[i]!;
        out += sc;
        i += 1;
        if (sc === '\\' && i < code.length) {
          out += code[i]!;
          i += 1;
          continue;
        }
        if (sc === quote) break;
      }
      continue;
    }
    if (/\s/.test(ch)) {
      pendingSpace = true;
      i += 1;
      continue;
    }
    if (pendingSpace && out.length > 0) {
      const prev = out[out.length - 1]!;
      if (
        (isIdent(prev) && isIdent(ch)) ||
        (prev === '+' && ch === '+') ||
        (prev === '-' && ch === '-')
      ) {
        out += ' ';
      }
    }
    pendingSpace = false;
    out += ch;
    i += 1;
  }
  return out.trim();
}

function toEsmModule(code: string): string {
  const transformed = code
    .replace(
      /^const\s+\{([^}]+)\}\s*=\s*require\((["'][^"']+["'])\);\s*$/gm,
      (_m, names: string, spec: string) => `import {${names}} from ${spec};`,
    )
    .replace(
      /^module\.exports\s*=\s*\{([^}]+)\};\s*$/gm,
      (_m, names: string) => `export {${names}};`,
    );
  return transformed;
}

function isCommand(value: string): value is Command {
  return (
    value === 'build' ||
    value === 'check' ||
    value === 'run' ||
    value === 'test' ||
    value === 'eval' ||
    value === 'repl' ||
    value === 'fmt' ||
    value === 'watch' ||
    value === 'lsp'
  );
}

export class ReplSession {
  private readonly decls: string[] = [];
  private readonly bindings: string[] = [];

  evalLine(line: string, io: CliIO): number {
    const trimmed = line.trim();
    if (trimmed.length === 0) return 0;

    if (/^(function|async\s+function|type|enum|import)\b/.test(trimmed)) {
      const candidate = [...this.decls, trimmed, 'function main(): void {}'].join('\n');
      const res = compile(candidate, { fileName: '<repl>' });
      if (res.diagnostics.some((d) => d.severity === 'error')) {
        printDiagnostics(res.diagnostics, res.sourceFile, io);
        return 1;
      }
      this.decls.push(trimmed);
      return 0;
    }

    if (/^(const|let)\b/.test(trimmed)) {
      const stmt = trimmed.endsWith(';') ? trimmed : `${trimmed};`;
      const candidate = [
        ...this.decls,
        'function main(): void {',
        ...this.bindings,
        stmt,
        '}',
      ].join('\n');
      const res = compile(candidate, { fileName: '<repl>' });
      if (res.diagnostics.some((d) => d.severity === 'error')) {
        printDiagnostics(res.diagnostics, res.sourceFile, io);
        return 1;
      }
      this.bindings.push(stmt);
      return 0;
    }

    const stmt = trimmed.endsWith(';') ? trimmed : `console.log(${trimmed});`;
    const candidate = [
      ...this.decls,
      'function main(): void {',
      ...this.bindings,
      stmt,
      '}',
    ].join('\n');
    const res = compile(candidate, { fileName: '<repl>' });
    if (res.code === null) {
      printDiagnostics(res.diagnostics, res.sourceFile, io);
      return 1;
    }
    return runJavaScript(res.code, res.sourceMap, [], io);
  }
}

function defaultOutputName(input: string): string {
  const extension = extname(input);
  if (extension.toLowerCase() === '.tied') {
    return `${input.slice(0, -extension.length)}.js`;
  }
  return `${input}.js`;
}

function printDiagnostics(
  diagnostics: readonly Diagnostic[],
  sourceFile: SourceFile,
  io: CliIO,
): void {
  if (diagnostics.length === 0) {
    return;
  }
  io.stderr(`${formatDiagnostics(diagnostics, sourceFile, io.color)}\n`);
}

function runJavaScript(
  code: string,
  sourceMap: string | null,
  args: readonly string[],
  io: CliIO,
  timeout?: number,
): number {
  let directory: string;
  try {
    directory = mkdtempSync(join(tmpdir(), 'tied-'));
  } catch (error) {
    io.stderr(`tied: cannot create a temporary directory: ${errorMessage(error)}\n`);
    return 1;
  }

  const file = join(directory, 'main.js');
  const fullCode =
    sourceMap !== null
      ? `${code}\n//# sourceMappingURL=data:application/json;base64,${Buffer.from(sourceMap, 'utf8').toString('base64')}\n`
      : code;
  const nodeArgs = sourceMap !== null ? ['--enable-source-maps', file, ...args] : [file, ...args];
  try {
    try {
      writeFileSync(file, fullCode, 'utf8');
    } catch (error) {
      io.stderr(`tied: cannot write temporary program: ${errorMessage(error)}\n`);
      return 1;
    }

    const result = spawnSync(process.execPath, nodeArgs, {
      cwd: io.cwd,
      env: io.env,
      encoding: 'utf8',
      timeout,
    });

    if (result.error !== undefined) {
      io.stderr(`tied: failed to start program: ${result.error.message}\n`);
      return 1;
    }
    if (typeof result.stdout === 'string' && result.stdout.length > 0) {
      io.stdout(result.stdout);
    }
    if (typeof result.stderr === 'string' && result.stderr.length > 0) {
      io.stderr(result.stderr);
    }
    if (result.signal !== null) {
      io.stderr(`tied: program terminated by signal ${result.signal}\n`);
      return 1;
    }
    return result.status ?? 1;
  } finally {
    rmSync(directory, { recursive: true, force: true });
  }
}

function runNativeTest(code: string, io: CliIO): number {
  const dir = mkdtempSync(join(tmpdir(), 'tied-native-test-'));
  try {
    const source = join(dir, 'test.c');
    const binary = join(dir, 'test');
    writeFileSync(source, code, 'utf8');
    const cc = io.env['CC'] ?? 'cc';
    const built = spawnSync(cc, ['-O2', '-std=c11', source, '-lm', '-o', binary], {
      cwd: io.cwd, env: io.env, encoding: 'utf8', timeout: 30_000,
    });
    if (built.error !== undefined || built.status !== 0) {
      io.stderr(`tied: C compiler failed: ${built.error?.message ?? built.stderr}\n`);
      return 1;
    }
    const result = spawnSync(binary, [], {
      cwd: io.cwd, env: io.env, encoding: 'utf8', timeout: 10_000,
    });
    if (result.stdout) io.stdout(result.stdout);
    if (result.stderr) io.stderr(result.stderr);
    if (result.error !== undefined) io.stderr(`tied: test process failed: ${result.error.message}\n`);
    return result.status ?? 1;
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
}

export class IncrementalCompiler {
  private lastSnapshot = '';
  private lastCode: string | null = null;
  public compileCount = 0;

  compileIfChanged(
    entryPath: string,
    denyWarnings: boolean,
    io: CliIO,
  ): { ok: boolean; recompiled: boolean; code: string | null } {
    const source = readFileSync(entryPath, 'utf8');
    const { hasImports, modules, entryKey } = collectModules(entryPath, source);
    const snapshot = JSON.stringify(Object.entries(modules).sort(([a], [b]) => a.localeCompare(b)));
    if (snapshot === this.lastSnapshot) {
      return { ok: this.lastCode !== null, recompiled: false, code: this.lastCode };
    }
    this.lastSnapshot = snapshot;
    this.compileCount += 1;
    if (hasImports) {
      const bundle = compileBundle(entryKey, modules, { denyWarnings });
      for (const diag of bundle.diagnostics) {
        const sf = bundle.sourceFiles.get(diag.file) ?? new SourceFile(diag.file, '');
        printDiagnostics([diag], sf, io);
      }
      this.lastCode = bundle.code;
    } else {
      const res = compile(source, { fileName: entryPath, denyWarnings });
      printDiagnostics(res.diagnostics, res.sourceFile, io);
      this.lastCode = res.code;
    }
    return { ok: this.lastCode !== null, recompiled: true, code: this.lastCode };
  }
}

function collectModules(
  inputPath: string,
  source: string,
): { entryDir: string; entryKey: string; modules: Record<string, string>; hasImports: boolean; watchedFiles: string[] } {
  const entryDir = dirname(inputPath);
  const entryKey = relative(entryDir, inputPath).replace(/\\/g, '/');
  const modules: Record<string, string> = { [entryKey]: source };
  const watchedFiles = [inputPath];
  const queue: Array<{ key: string; absPath: string; text: string }> = [
    { key: entryKey, absPath: inputPath, text: source },
  ];
  let hasImports = false;

  while (queue.length > 0) {
    const current = queue.shift()!;
    let importSpecs: string[] = [];
    try {
      const lexed = lex(current.text);
      const program = parse(lexed.tokens);
      importSpecs = program.imports.map((imp) => imp.source);
    } catch {
      // Let the main compile step report any lex/parse diagnostics.
    }
    for (const spec of importSpecs) {
      hasImports = true;
      if (spec.startsWith('std/') || (!spec.startsWith('./') && !spec.startsWith('../'))) {
        continue;
      }
      const targetAbs = resolve(
        dirname(current.absPath),
        spec.endsWith('.tied') ? spec : `${spec}.tied`,
      );
      const targetKey = relative(entryDir, targetAbs).replace(/\\/g, '/');
      if (modules[targetKey] === undefined && existsSync(targetAbs)) {
        const targetText = readFileSync(targetAbs, 'utf8');
        modules[targetKey] = targetText;
        watchedFiles.push(targetAbs);
        queue.push({ key: targetKey, absPath: targetAbs, text: targetText });
      }
    }
  }
  return { entryDir, entryKey, modules, hasImports, watchedFiles };
}

export function runCli(argv: readonly string[], io: CliIO): number {
  if (argv.length === 0) {
    io.stdout(HELP);
    return 0;
  }

  const first = argv[0]!;
  if (first === '--help' || first === '-h' || first === 'help') {
    io.stdout(HELP);
    return 0;
  }
  if (first === '--version' || first === '-V') {
    io.stdout(`tiedscript ${VERSION}\n`);
    return 0;
  }
  if (!isCommand(first)) {
    io.stderr(`tied: unknown command \`${first}\`\nRun \`tied --help\` for usage.\n`);
    return 2;
  }
  const command: Command = first;
  if (command === 'lsp') {
    runLspServer();
    return 0;
  }
  if (command === 'repl') {
    const session = new ReplSession();
    io.stdout(`TiedScript ${VERSION} REPL (type .exit to quit)\n> `);
    process.stdin.setEncoding('utf8');
    let buf = '';
    process.stdin.on('data', (chunk: string) => {
      buf += chunk;
      let idx = buf.indexOf('\n');
      while (idx !== -1) {
        const line = buf.slice(0, idx).replace(/\r$/, '');
        buf = buf.slice(idx + 1);
        if (line.trim() === '.exit' || line.trim() === 'exit') {
          process.exit(0);
        }
        session.evalLine(line, io);
        io.stdout('> ');
        idx = buf.indexOf('\n');
      }
    });
    return 0;
  }
  if (command === 'eval') {
    let evalTarget: 'js' | 'native' = 'js';
    let snippet: string | null = null;
    for (let i = 1; i < argv.length; i += 1) {
      const a = argv[i]!;
      if (a === '--target') {
        const v = argv[i + 1];
        if (v !== 'js' && v !== 'native') {
          io.stderr('tied: option `--target` requires `js` or `native`\n');
          return 2;
        }
        evalTarget = v;
        i += 1;
        continue;
      }
      if (a.startsWith('--target=')) {
        const v = a.slice('--target='.length);
        if (v !== 'js' && v !== 'native') {
          io.stderr('tied: option `--target` requires `js` or `native`\n');
          return 2;
        }
        evalTarget = v;
        continue;
      }
      if (a === '-h' || a === '--help') {
        io.stdout(HELP);
        return 0;
      }
      if (snippet === null) {
        snippet = a;
        continue;
      }
      io.stderr(`tied: unexpected extra argument \`${a}\`\n`);
      return 2;
    }
    if (snippet === null) {
      io.stderr('tied: `eval` requires a code snippet\n');
      return 2;
    }
    const wrapped = /\bfunction\s+main\s*\(/.test(snippet)
      ? snippet
      : `function main(): void {\n${snippet}\n}\n`;
    const tmpDir = mkdtempSync(join(tmpdir(), 'tied-eval-'));
    try {
      const tmpFile = join(tmpDir, 'eval.tied');
      writeFileSync(tmpFile, wrapped, 'utf8');
      return runCli(['run', tmpFile, '--target', evalTarget], io);
    } finally {
      rmSync(tmpDir, { recursive: true, force: true });
    }
  }

  let fileArg: string | null = null;
  let outputArg: string | null = null;
  let denyWarnings = false;
  let fmtCheck = false;
  let emitModules = false;
  let emitSourceMap = false;
  let minify = false;
  let format: 'cjs' | 'esm' = 'cjs';
  let target: 'js' | 'native' = 'js';
  let testTarget: 'js' | 'native' | 'both' = 'js';
  let testJson = false;
  let programArgs: string[] = [];

  for (let index = 1; index < argv.length; index += 1) {
    const arg = argv[index]!;

    if (command === 'run' && arg === '--') {
      programArgs = [...argv.slice(index + 1)];
      break;
    }
    if (arg === '--deny-warnings') {
      denyWarnings = true;
      continue;
    }
    if (command === 'test' && arg === '--json') {
      testJson = true;
      continue;
    }
    if ((command === 'build' || command === 'run') && arg === '--target') {
      const val = argv[index + 1];
      if (val !== 'js' && val !== 'native') {
        io.stderr('tied: option `--target` requires `js` or `native`\n');
        return 2;
      }
      target = val;
      index += 1;
      continue;
    }
    if ((command === 'build' || command === 'run') && arg.startsWith('--target=')) {
      const val = arg.slice('--target='.length);
      if (val !== 'js' && val !== 'native') {
        io.stderr('tied: option `--target` requires `js` or `native`\n');
        return 2;
      }
      target = val;
      continue;
    }
    if (command === 'test' && arg === '--target') {
      const val = argv[index + 1];
      if (val !== 'js' && val !== 'native' && val !== 'both') {
        io.stderr('tied: test `--target` requires `js`, `native`, or `both`\n');
        return 2;
      }
      testTarget = val;
      index += 1;
      continue;
    }
    if (command === 'test' && arg.startsWith('--target=')) {
      const val = arg.slice('--target='.length);
      if (val !== 'js' && val !== 'native' && val !== 'both') {
        io.stderr('tied: test `--target` requires `js`, `native`, or `both`\n');
        return 2;
      }
      testTarget = val;
      continue;
    }
    if (command === 'build' && arg === '--format') {
      const val = argv[index + 1];
      if (val !== 'cjs' && val !== 'esm') {
        io.stderr('tied: option `--format` requires `cjs` or `esm`\n');
        return 2;
      }
      format = val;
      index += 1;
      continue;
    }
    if (command === 'build' && arg.startsWith('--format=')) {
      const val = arg.slice('--format='.length);
      if (val !== 'cjs' && val !== 'esm') {
        io.stderr('tied: option `--format` requires `cjs` or `esm`\n');
        return 2;
      }
      format = val;
      continue;
    }
    if (command === 'build' && arg === '--minify') {
      minify = true;
      continue;
    }
    if (command === 'build' && arg === '--emit-modules') {
      emitModules = true;
      continue;
    }
    if (command === 'build' && arg === '--source-map') {
      emitSourceMap = true;
      continue;
    }
    if (command === 'fmt' && arg === '--check') {
      fmtCheck = true;
      continue;
    }
    if (arg === '--help' || arg === '-h') {
      io.stdout(HELP);
      return 0;
    }
    if (command === 'build' && (arg === '-o' || arg === '--output')) {
      const value = argv[index + 1];
      if (value === undefined || value.length === 0) {
        io.stderr(`tied: option \`${arg}\` requires an output path\n`);
        return 2;
      }
      outputArg = value;
      index += 1;
      continue;
    }
    if (command === 'build' && arg.startsWith('--output=')) {
      const value = arg.slice('--output='.length);
      if (value.length === 0) {
        io.stderr('tied: option `--output` requires an output path\n');
        return 2;
      }
      outputArg = value;
      continue;
    }
    if (arg.startsWith('-')) {
      io.stderr(`tied: unknown option \`${arg}\` for \`${command}\`\n`);
      return 2;
    }
    if (fileArg === null) {
      fileArg = arg;
      continue;
    }
    io.stderr(`tied: unexpected extra argument \`${arg}\`\n`);
    return 2;
  }

  if (fileArg === null) {
    io.stderr(`tied: \`${command}\` requires an input file\n`);
    return 2;
  }

  const inputPath = resolve(io.cwd, fileArg);
  let source: string;
  try {
    source = readFileSync(inputPath, 'utf8');
  } catch (error) {
    io.stderr(`tied: cannot read \`${fileArg}\`: ${errorMessage(error)}\n`);
    return 1;
  }

  if (command === 'fmt') {
    const normalized = source.replace(/\r\n/g, '\n');
    const formatted = formatTiedSource(normalized);
    if (fmtCheck) {
      if (formatted !== normalized) {
        io.stderr(`tied: ${fileArg} is not formatted\n`);
        return 1;
      }
      return 0;
    }
    if (formatted !== source) {
      writeFileSync(inputPath, formatted, 'utf8');
    }
    return 0;
  }

  if (command === 'watch') {
    const incremental = new IncrementalCompiler();
    const initial = incremental.compileIfChanged(inputPath, denyWarnings, io);
    io.stdout(initial.ok ? `tied watch: ${fileArg} ok\n` : `tied watch: ${fileArg} failed\n`);
    const { watchedFiles } = collectModules(inputPath, source);
    for (const file of watchedFiles) {
      watch(file, () => {
        const res = incremental.compileIfChanged(inputPath, denyWarnings, io);
        if (res.recompiled) {
          io.stdout(res.ok ? `tied watch: ${fileArg} ok\n` : `tied watch: ${fileArg} failed\n`);
        }
      });
    }
    return 0;
  }

  const { entryDir, entryKey, modules, hasImports } = collectModules(inputPath, source);

  if (command === 'test') {
    let program;
    try {
      program = parse(lex(source).tokens);
    } catch (error) {
      io.stderr(`tied: ${errorMessage(error)}\n`);
      return 1;
    }
    const tests = program.decls.filter((decl) => decl.kind === 'function' && decl.name.startsWith('test_'));
    if (tests.length === 0) {
      io.stderr('tied: no top-level `test_*` functions found\n');
      return 1;
    }
    if (program.decls.some((decl) => decl.kind === 'function' && decl.name === 'main')) {
      io.stderr('tied: test files must not define `main`; import the code under test\n');
      return 1;
    }
    if (tests.some((test) => test.kind !== 'function' || test.params.length !== 0)) {
      io.stderr('tied: test functions must take no parameters\n');
      return 1;
    }
    let failed = false;
    const testResults: Array<{ name: string; target: string; ok: boolean; durationMs: number; stdout: string; stderr: string }> = [];
    for (const targetName of testTarget === 'both' ? ['js', 'native'] as const : [testTarget]) {
      for (const test of tests) {
        const started = performance.now();
        const runner = test.kind === 'function' && test.isAsync === true
          ? `async function main(): Promise<void> { await ${test.name}(); }`
          : `function main(): void { ${test.name}(); }`;
        const testModules = { ...modules, [entryKey]: `${source}\n${runner}\n` };
        const output: string[] = [];
        const errors: string[] = [];
        const testIo: CliIO = { ...io, stdout: (text) => output.push(text), stderr: (text) => errors.push(text) };
        let status = 1;
        if (targetName === 'js') {
          const compiled = hasImports
            ? compileBundle(entryKey, testModules, { denyWarnings })
            : compile(testModules[entryKey]!, { fileName: inputPath, denyWarnings });
          if (compiled.code !== null) {
            status = runJavaScript(compiled.code, null, [], testIo, 10_000);
          } else {
            for (const diagnostic of compiled.diagnostics) {
              const sf = 'file' in diagnostic && typeof diagnostic.file === 'string'
                ? new SourceFile(diagnostic.file, testModules[diagnostic.file] ?? '')
                : new SourceFile(inputPath, testModules[entryKey]!);
              printDiagnostics([diagnostic], sf, testIo);
            }
          }
        } else {
          const compiled = hasImports
            ? compileBundleToC(entryKey, testModules, { denyWarnings })
            : compileToC(testModules[entryKey]!, { fileName: inputPath, denyWarnings });
          if (compiled.code !== null) {
            status = runNativeTest(compiled.code, testIo);
          } else {
            for (const diagnostic of compiled.diagnostics) {
              const sf = 'file' in diagnostic && typeof diagnostic.file === 'string'
                ? new SourceFile(diagnostic.file, testModules[diagnostic.file] ?? '')
                : new SourceFile(inputPath, testModules[entryKey]!);
              printDiagnostics([diagnostic], sf, testIo);
            }
          }
        }
        const record = { name: test.name, target: targetName, ok: status === 0,
          durationMs: Math.round(performance.now() - started), stdout: output.join(''), stderr: errors.join('') };
        testResults.push(record);
        if (!testJson) io.stdout(`${status === 0 ? 'PASS' : 'FAIL'} ${targetName} ${test.name}\n`);
        if (status !== 0) {
          failed = true;
          if (!testJson) {
            for (const line of output) io.stdout(line);
            for (const line of errors) io.stderr(line);
          }
        }
      }
    }
    const parity: Array<{ name: string; js: string; native: string }> = [];
    if (testTarget === 'both') {
      for (const test of tests) {
        const js = testResults.find((result) => result.name === test.name && result.target === 'js');
        const native = testResults.find((result) => result.name === test.name && result.target === 'native');
        if (js !== undefined && native !== undefined && (js.ok !== native.ok || js.stdout !== native.stdout)) {
          parity.push({ name: test.name, js: JSON.stringify({ ok: js.ok, stdout: js.stdout }),
            native: JSON.stringify({ ok: native.ok, stdout: native.stdout }) });
          failed = true;
          if (!testJson) io.stderr(`tied: result differs between JS and Native for ${test.name}\n`);
        }
      }
    }
    if (testJson) io.stdout(`${JSON.stringify({ ok: !failed, tests: testResults, parity })}\n`);
    return failed ? 1 : 0;
  }

  if (command === 'build' && emitModules) {
    const emitted = compileModules(entryKey, modules, { denyWarnings });
    for (const diag of emitted.diagnostics) {
      const sf = emitted.sourceFiles.get(diag.file) ?? new SourceFile(diag.file, '');
      printDiagnostics([diag], sf, io);
    }
    if (emitted.modules === null) {
      return 1;
    }
    const outDir = outputArg !== null ? resolve(io.cwd, outputArg) : entryDir;
    try {
      for (const mod of emitted.modules) {
        const outPath = resolve(outDir, mod.file);
        mkdirSync(dirname(outPath), { recursive: true });
        let modCode = format === 'esm' ? toEsmModule(mod.code) : mod.code;
        if (minify) {
          modCode = minifyJs(modCode);
        }
        writeFileSync(outPath, modCode, 'utf8');
      }
    } catch (error) {
      io.stderr(`tied: cannot write modules: ${errorMessage(error)}\n`);
      return 1;
    }
    return 0;
  }

  if (target === 'native' && (command === 'build' || command === 'run')) {
    let cCode: string | null;
    if (hasImports) {
      const bundle = compileBundleToC(entryKey, modules, { denyWarnings });
      for (const diag of bundle.diagnostics) {
        const sf = bundle.sourceFiles.get(diag.file) ?? new SourceFile(diag.file, '');
        printDiagnostics([diag], sf, io);
      }
      cCode = bundle.code;
    } else {
      const res = compileToC(source, { fileName: fileArg, denyWarnings });
      printDiagnostics(res.diagnostics, res.sourceFile, io);
      cCode = res.code;
    }
    if (cCode === null) {
      return 1;
    }

    const cc = io.env['CC'] ?? 'cc';
    const tmpDir = mkdtempSync(join(tmpdir(), 'tied-native-'));
    try {
      const cPath = join(tmpDir, 'prog.c');
      writeFileSync(cPath, cCode, 'utf8');
      const outBin =
        command === 'build'
          ? outputArg !== null
            ? resolve(io.cwd, outputArg)
            : resolve(io.cwd, fileArg.replace(/\.tied$/i, ''))
          : join(tmpDir, 'prog');
      const ccRes = spawnSync(cc, ['-O2', '-std=c11', cPath, '-lm', '-o', outBin], {
        cwd: io.cwd,
        env: io.env,
        encoding: 'utf8',
      });
      if (ccRes.error !== undefined || ccRes.status !== 0) {
        const msg = ccRes.error ? ccRes.error.message : ccRes.stderr;
        io.stderr(`tied: C compiler \`${cc}\` failed: ${msg}\n`);
        return 1;
      }
      if (command === 'build') {
        return 0;
      }
      const execRes = spawnSync(outBin, programArgs, {
        cwd: io.cwd,
        env: io.env,
        encoding: 'utf8',
      });
      if (execRes.stdout) io.stdout(execRes.stdout);
      if (execRes.stderr) io.stderr(execRes.stderr);
      return execRes.status ?? 1;
    } finally {
      rmSync(tmpDir, { recursive: true, force: true });
    }
  }

  let compiledCode: string | null;
  let sourceMap: string | null = null;
  if (hasImports) {
    const bundle = compileBundle(entryKey, modules, { denyWarnings });
    for (const diag of bundle.diagnostics) {
      const sf = bundle.sourceFiles.get(diag.file) ?? new SourceFile(diag.file, '');
      printDiagnostics([diag], sf, io);
    }
    compiledCode = bundle.code;
  } else {
    const result = compile(source, { fileName: fileArg, denyWarnings });
    printDiagnostics(result.diagnostics, result.sourceFile, io);
    compiledCode = result.code;
    sourceMap = result.sourceMap;
  }

  if (compiledCode === null) {
    return 1;
  }
  const result = { code: compiledCode, sourceMap };

  if (command === 'check') {
    return 0;
  }

  if (command === 'build') {
    let finalCode = result.code;
    if (format === 'esm') {
      finalCode = `${toEsmModule(finalCode)}\nexport {};\n`;
    }
    if (minify) {
      finalCode = minifyJs(finalCode);
    }
    if (outputArg === '-') {
      io.stdout(finalCode);
      return 0;
    }

    let outputPath: string;
    let outputLabel: string;
    if (outputArg !== null) {
      outputPath = resolve(io.cwd, outputArg);
      outputLabel = outputArg;
    } else {
      outputLabel = defaultOutputName(fileArg);
      outputPath = resolve(io.cwd, outputLabel);
    }

    if (outputPath === inputPath) {
      io.stderr(
        `tied: refusing to overwrite input file \`${fileArg}\`; choose a different output path\n`,
      );
      return 1;
    }

    try {
      let jsOut = finalCode;
      if (emitSourceMap && result.sourceMap !== null && !minify) {
        const mapPath = `${outputPath}.map`;
        writeFileSync(mapPath, result.sourceMap, 'utf8');
        jsOut = `${jsOut}\n//# sourceMappingURL=${basename(mapPath)}\n`;
      }
      writeFileSync(outputPath, jsOut, 'utf8');
    } catch (error) {
      io.stderr(`tied: cannot write \`${outputLabel}\`: ${errorMessage(error)}\n`);
      return 1;
    }
    return 0;
  }

  return runJavaScript(result.code, result.sourceMap, programArgs, io);
}
