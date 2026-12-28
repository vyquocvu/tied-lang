import { spawnSync } from 'node:child_process';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, extname, join, relative, resolve } from 'node:path';
import { compile, compileBundle, compileModules } from './compiler.js';
import { formatTiedSource } from './fmt.js';
import { lex } from './lexer.js';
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

type Command = 'build' | 'check' | 'run' | 'fmt';

const HELP = `TiedScript ${VERSION} - JavaScript syntax with Rust-style strictness, compiled to JavaScript

Usage:
  tied build <file.tied> [-o <out.js>] [--deny-warnings]
  tied check <file.tied> [--deny-warnings]
  tied run <file.tied> [--deny-warnings] [-- <args>...]
  tied --help
  tied --version

Commands:
  build   Compile a .tied file to JavaScript
          (default output: <name>.js next to the input file)
  check   Type-check a .tied file without writing output
  run     Compile and run a .tied file with Node.js

Options:
  -o, --output <path>   Write JavaScript to <path>; use "-" for stdout (build only)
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

function isCommand(value: string): value is Command {
  return value === 'build' || value === 'check' || value === 'run' || value === 'fmt';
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

function runJavaScript(code: string, args: readonly string[], io: CliIO): number {
  let directory: string;
  try {
    directory = mkdtempSync(join(tmpdir(), 'tied-'));
  } catch (error) {
    io.stderr(`tied: cannot create a temporary directory: ${errorMessage(error)}\n`);
    return 1;
  }

  const file = join(directory, 'main.js');
  try {
    try {
      writeFileSync(file, code, 'utf8');
    } catch (error) {
      io.stderr(`tied: cannot write temporary program: ${errorMessage(error)}\n`);
      return 1;
    }

    const result = spawnSync(process.execPath, [file, ...args], {
      cwd: io.cwd,
      env: io.env,
      encoding: 'utf8',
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

  let fileArg: string | null = null;
  let outputArg: string | null = null;
  let denyWarnings = false;
  let fmtCheck = false;
  let emitModules = false;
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
    if (command === 'build' && arg === '--emit-modules') {
      emitModules = true;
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
    const formatted = formatTiedSource(source);
    if (fmtCheck) {
      if (formatted !== source) {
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

  const entryDir = dirname(inputPath);
  const entryKey = relative(entryDir, inputPath).replace(/\\/g, '/');
  const modules: Record<string, string> = { [entryKey]: source };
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
        queue.push({ key: targetKey, absPath: targetAbs, text: targetText });
      }
    }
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
        writeFileSync(outPath, mod.code, 'utf8');
      }
    } catch (error) {
      io.stderr(`tied: cannot write modules: ${errorMessage(error)}\n`);
      return 1;
    }
    return 0;
  }

  let compiledCode: string | null;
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
  }

  if (compiledCode === null) {
    return 1;
  }
  const result = { code: compiledCode };

  if (command === 'check') {
    return 0;
  }

  if (command === 'build') {
    if (outputArg === '-') {
      io.stdout(result.code);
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
      writeFileSync(outputPath, result.code, 'utf8');
    } catch (error) {
      io.stderr(`tied: cannot write \`${outputLabel}\`: ${errorMessage(error)}\n`);
      return 1;
    }
    return 0;
  }

  return runJavaScript(result.code, programArgs, io);
}
