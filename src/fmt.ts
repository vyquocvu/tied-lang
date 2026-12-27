export function formatTiedSource(source: string): string {
  const lines = source.replace(/\r\n/g, '\n').split('\n');
  const out: string[] = [];
  let indent = 0;

  for (const rawLine of lines) {
    const trimmed = rawLine.trim();
    if (trimmed.length === 0) {
      if (out.length > 0 && out[out.length - 1] !== '') {
        out.push('');
      }
      continue;
    }

    if (trimmed.startsWith('}') || trimmed.startsWith(']') || trimmed.startsWith(')')) {
      indent = Math.max(0, indent - 1);
    }

    out.push(`${'  '.repeat(indent)}${trimmed}`);

    const opens = (trimmed.match(/[{([]/g) ?? []).length;
    const closes = (trimmed.match(/[})\]]/g) ?? []).length;
    const net = opens - closes;
    if (trimmed.startsWith('}') || trimmed.startsWith(']') || trimmed.startsWith(')')) {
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
