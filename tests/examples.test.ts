import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import { compile } from '../src/index.js';
import { runProgram } from './helpers.js';

function example(name: string): string {
  return readFileSync(new URL(`../examples/${name}`, import.meta.url), 'utf8');
}

describe('examples', () => {
  it.each([
    ['hello.tied', ['Hello from TiedScript!']],
    [
      'fizzbuzz.tied',
      [
        1,
        2,
        'Fizz',
        4,
        'Buzz',
        'Fizz',
        7,
        8,
        'Fizz',
        'Buzz',
        11,
        'Fizz',
        13,
        14,
        'FizzBuzz',
      ],
    ],
    [
      'shapes.tied',
      ['circle', 'rectangle', 'point', 24, 0, 2, 3, 2, 1, 2],
    ],
    ['option.tied', ['small', 'none', 99, 'ready']],
    ['result.tied', ['adult', 'minor', 'negative age', 0]],
    ['functions.tied', [20, 11, 6, 4, 6]],
    ['closures.tied', [15, 21, 10, 'abc', 12]],
  ])('%s compiles cleanly and produces the expected output', (name, expected) => {
    const source = example(name);
    const result = compile(source, { fileName: `examples/${name}` });
    expect(result.diagnostics).toEqual([]);
    expect(result.code).not.toBeNull();
    const { output } = runProgram(source, { fileName: `examples/${name}` });
    expect(output).toEqual(expected);
  });
});
