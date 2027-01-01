import { compile } from './compiler.js';
import { loadNative } from './native.js';
import { formatTiedSource } from './fmt.js';
import { lex, type Token } from './lexer.js';
import type { Decl, FunctionDecl, TypeExpr } from './ast.js';
import { SourceFile, type Diagnostic } from './diagnostics.js';

export interface LspPosition {
  readonly line: number;
  readonly character: number;
}

export interface LspRange {
  readonly start: LspPosition;
  readonly end: LspPosition;
}

export interface LspLocation {
  readonly uri: string;
  readonly range: LspRange;
}

export interface LspDiagnostic {
  readonly range: LspRange;
  readonly severity: number;
  readonly code: string;
  readonly source: string;
  readonly message: string;
}

export interface LspTextEdit {
  readonly range: LspRange;
  readonly newText: string;
}


interface FieldInfoJson {
  readonly name: string;
  readonly ty: string;
  readonly readonly: boolean;
  readonly optional: boolean;
}

interface ExprTypeEntry {
  readonly start: number;
  readonly end: number;
  readonly ty: string;
  readonly fields?: readonly FieldInfoJson[];
}

interface LocalSymbolEntry {
  readonly name: string;
  readonly defStart: number;
  readonly defEnd: number;
  readonly scopeStart: number;
  readonly scopeEnd: number;
  readonly ty: string;
  readonly fields?: readonly FieldInfoJson[];
}

interface EnumInfoEntry {
  readonly name: string;
  readonly variants: readonly { readonly name: string; readonly arity: number }[];
}

interface AnalysisOutput {
  readonly diagnostics: readonly Diagnostic[];
  readonly exprTypes: readonly ExprTypeEntry[];
  readonly locals: readonly LocalSymbolEntry[];
  readonly enums: readonly EnumInfoEntry[];
}

interface DocumentState {
  uri: string;
  text: string;
  sourceFile: SourceFile;
  tokens: readonly Token[];
  decls: readonly Decl[];
  diagnostics: readonly Diagnostic[];
  exprTypes: readonly ExprTypeEntry[];
  locals: readonly LocalSymbolEntry[];
  enums: readonly EnumInfoEntry[];
}

function spanToRange(sf: SourceFile, start: number, end: number): LspRange {
  const s = sf.positionAt(start);
  const e = sf.positionAt(end);
  return {
    start: { line: s.line - 1, character: s.column - 1 },
    end: { line: e.line - 1, character: e.column - 1 },
  };
}

function positionToOffset(text: string, pos: LspPosition): number {
  const lines = text.split('\n');
  let offset = 0;
  for (let i = 0; i < pos.line && i < lines.length; i += 1) {
    offset += lines[i]!.length + 1;
  }
  return offset + pos.character;
}

function formatTypeExpr(ty: TypeExpr | null | undefined): string {
  if (!ty) return 'void';
  switch (ty.kind) {
    case 'namedType':
      return ty.typeArgs.length > 0
        ? `${ty.name}<${ty.typeArgs.map((a) => formatTypeExpr(a)).join(', ')}>`
        : ty.name;
    case 'arrayType':
      return `${formatTypeExpr(ty.element)}[]`;
    case 'functionType':
      return `(${ty.params.map((p) => formatTypeExpr(p)).join(', ')}) => ${formatTypeExpr(ty.returnType)}`;
  }
}

export class LspSession {
  private readonly docs = new Map<string, DocumentState>();

  open(uri: string, text: string): readonly LspDiagnostic[] {
    return this.update(uri, text);
  }

  update(uri: string, text: string): readonly LspDiagnostic[] {
    const res = compile(text, { fileName: uri });
    const lexed = lex(text);
    const analysis = JSON.parse(loadNative().analyzeJson(text)) as AnalysisOutput;
    const diagnostics = analysis.diagnostics.length >= res.diagnostics.length
      ? analysis.diagnostics
      : res.diagnostics;
    const state: DocumentState = {
      uri,
      text,
      sourceFile: res.sourceFile,
      tokens: lexed.tokens,
      decls: res.program?.decls ?? [],
      diagnostics,
      exprTypes: analysis.exprTypes,
      locals: analysis.locals,
      enums: analysis.enums,
    };
    this.docs.set(uri, state);
    return diagnostics.map((d) => ({
      range: spanToRange(res.sourceFile, d.span.start, d.span.end),
      severity: d.severity === 'error' ? 1 : 2,
      code: d.code,
      source: 'tiedscript',
      message: d.message,
    }));
  }

  close(uri: string): void {
    this.docs.delete(uri);
  }

  private tokenAt(doc: DocumentState, pos: LspPosition): Token | null {
    const offset = positionToOffset(doc.text, pos);
    for (const tok of doc.tokens) {
      if (tok.kind === 'identifier' && offset >= tok.start && offset <= tok.end) {
        return tok;
      }
    }
    return null;
  }

  hover(uri: string, pos: LspPosition): { contents: { kind: string; value: string }; range: LspRange } | null {
    const doc = this.docs.get(uri);
    if (!doc) return null;
    const tok = this.tokenAt(doc, pos);
    if (!tok) return null;

    for (const decl of doc.decls) {
      if (decl.name === tok.text) {
        if (decl.kind === 'function') {
          const fn = decl as FunctionDecl;
          const params = fn.params.map((p) => `${p.name || '<pattern>'}: ${formatTypeExpr(p.type)}`).join(', ');
          const prefix = fn.isAsync ? 'async ' : '';
          const sig = `${prefix}function ${fn.name}(${params}): ${formatTypeExpr(fn.returnType)}`;
          return {
            contents: { kind: 'markdown', value: `\`\`\`tied\n${sig}\n\`\`\`` },
            range: spanToRange(doc.sourceFile, tok.start, tok.end),
          };
        }
        return {
          contents: { kind: 'markdown', value: `\`\`\`tied\n${decl.kind} ${decl.name}\n\`\`\`` },
          range: spanToRange(doc.sourceFile, tok.start, tok.end),
        };
      }
    }
    const offset = positionToOffset(doc.text, pos);
    // Check local declaration name directly
    const localDecl = doc.locals.find(
      (l) => l.name === tok.text && offset >= l.defStart && offset <= l.defEnd,
    );
    if (localDecl) {
      return {
        contents: { kind: 'markdown', value: `\`\`\`tied\n${localDecl.name}: ${localDecl.ty}\n\`\`\`` },
        range: spanToRange(doc.sourceFile, tok.start, tok.end),
      };
    }
    // Check smallest enclosing checked expression span
    let bestExpr: ExprTypeEntry | null = null;
    for (const entry of doc.exprTypes) {
      if (offset >= entry.start && offset <= entry.end) {
        if (!bestExpr || (entry.end - entry.start) <= (bestExpr.end - bestExpr.start)) {
          bestExpr = entry;
        }
      }
    }
    if (bestExpr) {
      return {
        contents: { kind: 'markdown', value: `\`\`\`tied\n${tok.text}: ${bestExpr.ty}\n\`\`\`` },
        range: spanToRange(doc.sourceFile, tok.start, tok.end),
      };
    }
    return {
      contents: { kind: 'markdown', value: `\`${tok.text}\`` },
      range: spanToRange(doc.sourceFile, tok.start, tok.end),
    };
  }

  definition(uri: string, pos: LspPosition): LspLocation | null {
    const doc = this.docs.get(uri);
    if (!doc) return null;
    const tok = this.tokenAt(doc, pos);
    if (!tok) return null;

    for (const decl of doc.decls) {
      if (decl.name === tok.text) {
        return {
          uri,
          range: spanToRange(doc.sourceFile, decl.nameSpan.start, decl.nameSpan.end),
        };
      }
    }
    const first = doc.tokens.find((t) => t.kind === 'identifier' && t.text === tok.text);
    if (first) {
      return {
        uri,
        range: spanToRange(doc.sourceFile, first.start, first.end),
      };
    }
    return null;
  }

  references(uri: string, pos: LspPosition): readonly LspLocation[] {
    const doc = this.docs.get(uri);
    if (!doc) return [];
    const tok = this.tokenAt(doc, pos);
    if (!tok) return [];
    const offset = positionToOffset(doc.text, pos);
    // Find innermost enclosing local binding for scope-aware references/rename
    let scopeLocal: LocalSymbolEntry | null = null;
    for (const l of doc.locals) {
      if (l.name === tok.text && offset >= l.scopeStart && offset <= l.scopeEnd) {
        if (!scopeLocal || (l.scopeEnd - l.scopeStart) <= (scopeLocal.scopeEnd - scopeLocal.scopeStart)) {
          scopeLocal = l;
        }
      }
    }
    const results: LspLocation[] = [];
    for (let i = 0; i < doc.tokens.length; i += 1) {
      const t = doc.tokens[i]!;
      if (t.kind !== 'identifier' || t.text !== tok.text) continue;
      if (scopeLocal) {
        if (t.start < scopeLocal.scopeStart || t.end > scopeLocal.scopeEnd) continue;
        const prev = i > 0 ? doc.tokens[i - 1] : null;
        if (prev && prev.kind === '.') continue;
      }
      results.push({
        uri,
        range: spanToRange(doc.sourceFile, t.start, t.end),
      });
    }
    return results;
  }

  rename(uri: string, pos: LspPosition, newName: string): { changes: Record<string, readonly LspTextEdit[]> } | null {
    const refs = this.references(uri, pos);
    if (refs.length === 0) return null;
    return {
      changes: {
        [uri]: refs.map((r) => ({ range: r.range, newText: newName })),
      },
    };
  }

  formatting(uri: string): readonly LspTextEdit[] {
    const doc = this.docs.get(uri);
    if (!doc) return [];
    const formatted = formatTiedSource(doc.text);
    if (formatted === doc.text) return [];
    const lines = doc.text.split('\n');
    const lastLine = lines.length - 1;
    const lastChar = lines[lastLine]?.length ?? 0;
    return [
      {
        range: {
          start: { line: 0, character: 0 },
          end: { line: lastLine, character: lastChar },
        },
        newText: formatted,
      },
    ];
  }

  completion(
    uri: string,
    pos: LspPosition,
  ): Array<{ label: string; kind: number; detail?: string }> {
    const doc = this.docs.get(uri);
    if (!doc) return [];
    const offset = positionToOffset(doc.text, pos);
    const before = doc.text.slice(0, offset);
    const lineStart = before.lastIndexOf('\n') + 1;
    const linePrefix = before.slice(lineStart);

    // Inside import specifier quotes: suggest std/* modules
    if (/\bfrom\s+"[^"]*$/.test(linePrefix)) {
      const stdModules = [
        'std/option',
        'std/result',
        'std/array',
        'std/string',
        'std/math',
        'std/io',
        'std/fs',
        'std/env',
        'std/time',
        'std/json',
        'std/async',
        'std/path',
        'std/map',
      ];
      return stdModules.map((m) => ({ label: m, kind: 9, detail: 'TiedScript standard library' }));
    }

    // Dot completion: Enum.Variant or obj.field
    const dotMatch = /([A-Za-z_][A-Za-z0-9_]*)\.[A-Za-z0-9_]*$/.exec(linePrefix);
    if (dotMatch) {
      const receiver = dotMatch[1]!;
      const enumInfo = doc.enums.find((e) => e.name === receiver);
      if (enumInfo) {
        return enumInfo.variants.map((v) => ({
          label: v.name,
          kind: 20,
          detail: v.arity > 0 ? `${enumInfo.name}.${v.name}(...)` : `${enumInfo.name}.${v.name}`,
        }));
      }
      let matchedLocal: LocalSymbolEntry | null = null;
      for (const l of doc.locals) {
        if (l.name === receiver && offset >= l.scopeStart && offset <= l.scopeEnd && l.fields) {
          if (!matchedLocal || (l.scopeEnd - l.scopeStart) <= (matchedLocal.scopeEnd - matchedLocal.scopeStart)) {
            matchedLocal = l;
          }
        }
      }
      if (matchedLocal?.fields) {
        return matchedLocal.fields.map((f) => ({
          label: f.name,
          kind: 5,
          detail: `${f.readonly ? 'readonly ' : ''}${f.name}${f.optional ? '?' : ''}: ${f.ty}`,
        }));
      }
    }

    const items: Array<{ label: string; kind: number; detail?: string }> = [];
    const seen = new Set<string>();
    const add = (label: string, kind: number, detail?: string): void => {
      if (seen.has(label)) return;
      seen.add(label);
      items.push(detail ? { label, kind, detail } : { label, kind });
    };

    for (const decl of doc.decls) {
      if (decl.kind === 'function') {
        const fn = decl as FunctionDecl;
        const prefix = fn.isAsync ? 'async ' : '';
        add(decl.name, 3, `${prefix}function`);
      } else if (decl.kind === 'enum') {
        add(decl.name, 13, 'enum');
      } else {
        add(decl.name, 22, 'type');
      }
    }

    const keywords = [
      'function',
      'async',
      'await',
      'const',
      'let',
      'type',
      'enum',
      'match',
      'when',
      'if',
      'else',
      'for',
      'while',
      'return',
      'break',
      'continue',
      'import',
      'export',
      'extern',
      'Promise',
      'number',
      'string',
      'boolean',
      'void',
      'has',
      'panic',
    ];
    for (const kw of keywords) {
      add(kw, 14, 'keyword');
    }
    return items;
  }
}

export function runLspServer(): void {
  const session = new LspSession();
  let buffer = Buffer.alloc(0);

  const send = (msg: unknown): void => {
    const json = JSON.stringify(msg);
    const header = `Content-Length: ${Buffer.byteLength(json, 'utf8')}\r\n\r\n`;
    process.stdout.write(header + json);
  };

  interface LspParams {
    textDocument?: { uri: string; text?: string };
    contentChanges?: Array<{ text: string }>;
    position?: LspPosition;
    newName?: string;
  }

  const handleMessage = (msg: { id?: number | string; method?: string; params?: LspParams }): void => {
    const { id, method, params } = msg;
    if (method === 'initialize') {
      send({
        jsonrpc: '2.0',
        id,
        result: {
          capabilities: {
            textDocumentSync: 1,
            hoverProvider: true,
            definitionProvider: true,
            referencesProvider: true,
            renameProvider: true,
            documentFormattingProvider: true,
            completionProvider: { triggerCharacters: ['"', '/'] },
          },
        },
      });
      return;
    }
    if (method === 'shutdown') {
      send({ jsonrpc: '2.0', id, result: null });
      return;
    }
    if (method === 'exit') {
      process.exit(0);
    }
    if (method === 'textDocument/didOpen') {
      const td = params?.textDocument as { uri: string; text: string };
      const diagnostics = session.open(td.uri, td.text);
      send({ jsonrpc: '2.0', method: 'textDocument/publishDiagnostics', params: { uri: td.uri, diagnostics } });
      return;
    }
    if (method === 'textDocument/didChange') {
      const td = params?.textDocument as { uri: string };
      const changes = params?.contentChanges as Array<{ text: string }>;
      if (changes && changes.length > 0) {
        const diagnostics = session.update(td.uri, changes[changes.length - 1]!.text);
        send({ jsonrpc: '2.0', method: 'textDocument/publishDiagnostics', params: { uri: td.uri, diagnostics } });
      }
      return;
    }
    if (method === 'textDocument/didClose') {
      const td = params?.textDocument as { uri: string };
      session.close(td.uri);
      return;
    }
    if (method === 'textDocument/hover') {
      const td = params?.textDocument as { uri: string };
      const position = params?.position as LspPosition;
      send({ jsonrpc: '2.0', id, result: session.hover(td.uri, position) });
      return;
    }
    if (method === 'textDocument/definition') {
      const td = params?.textDocument as { uri: string };
      const position = params?.position as LspPosition;
      send({ jsonrpc: '2.0', id, result: session.definition(td.uri, position) });
      return;
    }
    if (method === 'textDocument/references') {
      const td = params?.textDocument as { uri: string };
      const position = params?.position as LspPosition;
      send({ jsonrpc: '2.0', id, result: session.references(td.uri, position) });
      return;
    }
    if (method === 'textDocument/rename') {
      const td = params?.textDocument as { uri: string };
      const position = params?.position as LspPosition;
      const newName = params?.newName as string;
      send({ jsonrpc: '2.0', id, result: session.rename(td.uri, position, newName) });
      return;
    }
    if (method === 'textDocument/formatting') {
      const td = params?.textDocument as { uri: string };
      send({ jsonrpc: '2.0', id, result: session.formatting(td.uri) });
      return;
    }
    if (method === 'textDocument/completion') {
      const td = params?.textDocument as { uri: string };
      const position = params?.position as LspPosition;
      send({ jsonrpc: '2.0', id, result: session.completion(td.uri, position) });
      return;
    }
    if (id !== undefined) {
      send({ jsonrpc: '2.0', id, result: null });
    }
  };

  process.stdin.on('data', (chunk: Buffer) => {
    buffer = Buffer.concat([buffer, chunk]);
    while (true) {
      const sep = buffer.indexOf('\r\n\r\n');
      if (sep === -1) break;
      const header = buffer.slice(0, sep).toString('utf8');
      const match = /Content-Length:\s*(\d+)/i.exec(header);
      if (!match) {
        buffer = buffer.slice(sep + 4);
        continue;
      }
      const len = Number(match[1]);
      if (buffer.length < sep + 4 + len) break;
      const body = buffer.slice(sep + 4, sep + 4 + len).toString('utf8');
      buffer = buffer.slice(sep + 4 + len);
      handleMessage(JSON.parse(body));
    }
  });
}
