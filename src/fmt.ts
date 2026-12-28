function countCodeDelimiters(
  line: string,
  state: { inBlockComment: number; templateDepths: number[] },
): { opens: number; closes: number; startsInComment: boolean } {
  let opens = 0;
  let closes = 0;
  const startsInComment = state.inBlockComment > 0;
  let inString = false;

  for (let i = 0; i < line.length; i += 1) {
    const ch = line[i]!;
    const next = line[i + 1];

    if (state.inBlockComment > 0) {
      if (ch === '/' && next === '*') {
        state.inBlockComment += 1;
        i += 1;
      } else if (ch === '*' && next === '/') {
        state.inBlockComment -= 1;
        i += 1;
      }
      continue;
    }

    if (inString) {
      if (ch === '\\') {
        i += 1;
      } else if (ch === '"') {
        inString = false;
      }
      continue;
    }

    // Inside a template literal text chunk (not inside `${ ... }`).
    const inTemplateText =
      state.templateDepths.length > 0 &&
      state.templateDepths[state.templateDepths.length - 1] === -1;
    if (inTemplateText) {
      if (ch === '\\') {
        i += 1;
      } else if (ch === '`') {
        state.templateDepths.pop();
      } else if (ch === '$' && next === '{') {
        state.templateDepths[state.templateDepths.length - 1] = 0;
        opens += 1;
        i += 1;
      }
      continue;
    }

    if (ch === '/' && next === '/') {
      break;
    }
    if (ch === '/' && next === '*') {
      state.inBlockComment += 1;
      i += 1;
      continue;
    }
    if (ch === '"') {
      inString = true;
      continue;
    }
    if (ch === '`') {
      state.templateDepths.push(-1);
      continue;
    }

    if (ch === '{') {
      if (state.templateDepths.length > 0) {
        state.templateDepths[state.templateDepths.length - 1]! += 1;
      }
      opens += 1;
    } else if (ch === '(' || ch === '[') {
      opens += 1;
    } else if (ch === '}') {
      if (state.templateDepths.length > 0) {
        const top = state.templateDepths[state.templateDepths.length - 1]!;
        if (top === 0) {
          state.templateDepths[state.templateDepths.length - 1] = -1;
        } else if (top > 0) {
          state.templateDepths[state.templateDepths.length - 1] = top - 1;
        }
      }
      closes += 1;
    } else if (ch === ')' || ch === ']') {
      closes += 1;
    }
  }

  return { opens, closes, startsInComment };
}

export function formatTiedSource(source: string): string {
  const lines = source.replace(/\r\n/g, '\n').split('\n');
  const out: string[] = [];
  let indent = 0;
  const state = { inBlockComment: 0, templateDepths: [] as number[] };

  for (const rawLine of lines) {
    const trimmed = rawLine.trim();
    if (trimmed.length === 0) {
      if (out.length > 0 && out[out.length - 1] !== '') {
        out.push('');
      }
      continue;
    }

    const { opens, closes, startsInComment } = countCodeDelimiters(trimmed, state);
    const leadingClose = !startsInComment && (trimmed.startsWith('}') || trimmed.startsWith(']') || trimmed.startsWith(')'));
    if (leadingClose) {
      indent = Math.max(0, indent - 1);
    }

    if (startsInComment && trimmed.startsWith('*')) {
      out.push(`${'  '.repeat(indent)} ${trimmed}`);
    } else {
      out.push(`${'  '.repeat(indent)}${trimmed}`);
    }

    const net = opens - closes;
    if (leadingClose) {
      indent = Math.max(0, indent + Math.max(0, net + 1));
    } else {
      indent = Math.max(0, indent + net);
    }
  }

  while (out.length > 0 && out[out.length - 1] === '') {
    out.pop();
  }
  return `${out.join('\n')}\n`;
}
