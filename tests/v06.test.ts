import { describe, expect, it } from 'vitest';
import { compileErrorCodes, runProgram } from './helpers.js';

describe('v0.6 data modeling and richer matching', () => {
  it('enforces readonly fields on type aliases', () => {
    const codes = compileErrorCodes(`
      type Config = { readonly port: number, host: string };
      function main(): void {
        let cfg: Config = { port: 8080, host: "localhost" };
        cfg.host = "0.0.0.0";
        cfg.port = 9090;
        console.log(cfg.port);
      }
    `);
    expect(codes).toEqual(['E0203']);
  });

  it('supports exhaustive boolean match and literal number/string match', () => {
    const { output } = runProgram(`
      function describeBool(b: boolean): string {
        return match (b) {
          true => "yes",
          false => "no",
        };
      }

      function describeNum(n: number): string {
        return match (n) {
          0 => "zero",
          1 => "one",
          _ => "many",
        };
      }

      function describeStr(s: string): number {
        return match (s) {
          "a" => 1,
          "b" => 2,
          _ => 0,
        };
      }

      function main(): void {
        console.log(describeBool(true));
        console.log(describeBool(false));
        console.log(describeNum(0));
        console.log(describeNum(42));
        console.log(describeStr("b"));
        console.log(describeStr("z"));
      }
    `);
    expect(output).toEqual(['yes', 'no', 'zero', 'many', 2, 0]);
  });

  it('rejects non-exhaustive boolean and number match', () => {
    const boolCodes = compileErrorCodes(`
      function main(): void {
        const s: string = match (true) {
          true => "yes",
        };
        console.log(s);
      }
    `);
    expect(boolCodes).toEqual(['E0212']);

    const numCodes = compileErrorCodes(`
      function main(): void {
        const s: string = match (1) {
          1 => "one",
        };
        console.log(s);
      }
    `);
    expect(numCodes).toEqual(['E0212']);
  });
});
