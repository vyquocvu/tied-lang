export interface Span {
  readonly start: number;
  readonly end: number;
}

export interface Position {
  readonly offset: number;
  readonly line: number;
  readonly column: number;
}

export type Severity = 'error' | 'warning';

export interface Diagnostic {
  readonly code: string;
  readonly severity: Severity;
  readonly message: string;
  readonly span: Span;
  readonly notes?: readonly string[];
}

export interface SourceLocation {
  readonly line: number;
  readonly column: number;
  readonly lineText: string;
}

export class SourceFile {
  readonly name: string;
  readonly text: string;
  private readonly lineStarts: readonly number[];

  constructor(name: string, text: string) {
    this.name = name;
    this.text = text;
    this.lineStarts = computeLineStarts(text);
  }

  positionAt(offset: number): Position {
    const clamped = Math.max(0, Math.min(offset, this.text.length));
    let low = 0;
    let high = this.lineStarts.length - 1;
    while (low < high) {
      const mid = Math.ceil((low + high) / 2);
      const start = this.lineStarts[mid] ?? 0;
      if (start <= clamped) {
        low = mid;
      } else {
        high = mid - 1;
      }
    }
    const lineStart = this.lineStarts[low] ?? 0;
    return {
      offset: clamped,
      line: low + 1,
      column: clamped - lineStart + 1,
    };
  }

  lineLocation(line: number): SourceLocation {
    const index = Math.max(0, Math.min(line - 1, this.lineStarts.length - 1));
    const start = this.lineStarts[index] ?? 0;
    const nextStart = this.lineStarts[index + 1];
    let end = nextStart === undefined ? this.text.length : nextStart - 1;
    if (end > start && this.text.charCodeAt(end - 1) === 13) {
      end -= 1;
    }
    const lineText = this.text.slice(start, end);
    const position = this.positionAt(start);
    return { line: position.line, column: 1, lineText };
  }
}

export function computeLineStarts(text: string): number[] {
  const starts = [0];
  for (let index = 0; index < text.length; index += 1) {
    if (text.charCodeAt(index) === 10) {
      starts.push(index + 1);
    }
  }
  return starts;
}

export function makeError(
  code: string,
  message: string,
  span: Span,
  notes?: readonly string[],
): Diagnostic {
  return notes !== undefined && notes.length > 0
    ? { code, severity: 'error', message, span, notes }
    : { code, severity: 'error', message, span };
}

export function makeWarning(
  code: string,
  message: string,
  span: Span,
  notes?: readonly string[],
): Diagnostic {
  return notes !== undefined && notes.length > 0
    ? { code, severity: 'warning', message, span, notes }
    : { code, severity: 'warning', message, span };
}

export function hasErrors(diagnostics: readonly Diagnostic[]): boolean {
  return diagnostics.some((diagnostic) => diagnostic.severity === 'error');
}

export function hasWarnings(diagnostics: readonly Diagnostic[]): boolean {
  return diagnostics.some((diagnostic) => diagnostic.severity === 'warning');
}

export function sortDiagnostics(diagnostics: readonly Diagnostic[]): Diagnostic[] {
  const severityRank = (diagnostic: Diagnostic): number =>
    diagnostic.severity === 'error' ? 0 : 1;
  return [...diagnostics].sort(
    (left, right) =>
      left.span.start - right.span.start ||
      severityRank(left) - severityRank(right) ||
      left.span.end - right.span.end ||
      left.code.localeCompare(right.code),
  );
}

const ANSI = {
  reset: '\u001b[0m',
  bold: '\u001b[1m',
  red: '\u001b[31m',
  yellow: '\u001b[33m',
  cyan: '\u001b[36m',
} as const;

function paint(text: string, color: string, enabled: boolean): string {
  return enabled ? `${color}${text}${ANSI.reset}` : text;
}

export function formatDiagnostic(
  diagnostic: Diagnostic,
  source: SourceFile,
  color = false,
): string {
  const position = source.positionAt(diagnostic.span.start);
  const { line, column } = position;
  const { lineText } = source.lineLocation(line);
  const gutterWidth = String(line).length;
  const gutter = ' '.repeat(gutterWidth);
  const severityColor = diagnostic.severity === 'error' ? ANSI.red : ANSI.yellow;

  const lines: string[] = [];
  lines.push(
    `${paint(`${diagnostic.severity}[${diagnostic.code}]`, `${ANSI.bold}${severityColor}`, color)}: ${diagnostic.message}`,
  );
  lines.push(
    `  ${paint('-->', ANSI.cyan, color)} ${source.name}:${line}:${column}`,
  );
  lines.push(`${gutter} ${paint('|', ANSI.cyan, color)}`);

  const lineNumber = paint(String(line).padStart(gutterWidth), ANSI.cyan, color);
  lines.push(`${lineNumber} ${paint('|', ANSI.cyan, color)} ${lineText}`);

  const startColumn = Math.max(0, column - 1);
  const lineEndOffset =
    diagnostic.span.end <= diagnostic.span.start
      ? diagnostic.span.start
      : diagnostic.span.end;
  const endPosition = source.positionAt(lineEndOffset);
  const availableOnLine = Math.max(0, lineText.length - startColumn);
  const underlineLength =
    endPosition.line === line
      ? Math.max(1, Math.min(endPosition.column - column, Math.max(1, availableOnLine)))
      : Math.max(1, availableOnLine);

  lines.push(
    `${gutter} ${paint('|', ANSI.cyan, color)} ${' '.repeat(startColumn)}${paint(
      '^'.repeat(underlineLength),
      severityColor,
      color,
    )}`,
  );

  if (diagnostic.notes !== undefined && diagnostic.notes.length > 0) {
    lines.push(`${gutter} ${paint('|', ANSI.cyan, color)}`);
    for (const note of diagnostic.notes) {
      lines.push(`${gutter} ${paint('=', ANSI.cyan, color)} note: ${note}`);
    }
  }

  return lines.join('\n');
}

export function formatDiagnostics(
  diagnostics: readonly Diagnostic[],
  source: SourceFile,
  color = false,
): string {
  return diagnostics
    .map((diagnostic) => formatDiagnostic(diagnostic, source, color))
    .join('\n\n');
}
