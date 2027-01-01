import { compile } from './compiler.js';

interface TransformResult {
  code: string;
}

interface JestTransform {
  process(sourceText: string, sourcePath: string): TransformResult;
}

const transform: JestTransform = {
  process(sourceText: string, sourcePath: string): TransformResult {
    const result = compile(sourceText, { fileName: sourcePath });
    const diagnostics = JSON.stringify(result.diagnostics);
    const code = result.code === null ? 'null' : JSON.stringify(result.code);
    const source = JSON.stringify(sourceText);
    const fileName = JSON.stringify(sourcePath);

    const js = `
import vm from 'node:vm';

const source = ${source};
const fileName = ${fileName};
const compiledCode = ${code};
const diagnostics = ${diagnostics};

export function run(context = {}) {
  if (compiledCode === null) {
    const err = new Error('TiedScript compilation failed: ' + fileName);
    err.diagnostics = diagnostics;
    throw err;
  }
  const output = [];
  const sandbox = {
    console: { log: (...args) => { output.push(args.map(String).join(' ')); } },
    ...context,
  };
  vm.runInNewContext(compiledCode, sandbox);
  return { output, diagnostics, code: compiledCode };
}

export default { source, fileName, diagnostics, code: compiledCode, run };
`;
    return { code: js };
  },
};

export default transform;
