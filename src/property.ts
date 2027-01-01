export interface PropertyOptions {
  readonly seed?: number;
  readonly runs?: number;
  readonly replay?: string;
}

export interface PropertyResult {
  readonly ok: boolean;
  readonly name: string;
  readonly runs: number;
  readonly seed: number;
  readonly initialFailure?: number;
  readonly shrunkFailure?: number;
  readonly replayToken?: string;
  readonly error?: string;
}

export class Tape {
  private state: number;

  constructor(seed: number) {
    this.state = seed >>> 0;
  }

  nextU32(): number {
    this.state = (this.state + 0x6d2b79f5) >>> 0;
    let t = Math.imul(this.state ^ (this.state >>> 15), 1 | this.state);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0);
  }

  pickInt(min: number, max: number): number {
    if (max <= min) return min;
    const span = max - min + 1;
    return min + (this.nextU32() % span);
  }

  pickBool(): boolean {
    return (this.nextU32() & 1) === 1;
  }
}

/**
 * Runs a deterministic property-based test over an integer domain with automatic
 * binary-search shrinking and deterministic `--replay` token generation.
 */
export function checkIntProperty(
  name: string,
  min: number,
  max: number,
  predicate: (value: number) => boolean,
  options: PropertyOptions = {},
): PropertyResult {
  const seed = options.seed ?? 0;
  const runs = options.runs ?? 200;

  if (options.replay) {
    const parts = options.replay.split(':');
    const replayVal = Number(parts[2]);
    const passed = predicate(replayVal);
    return passed
      ? { ok: true, name, runs: 1, seed }
      : {
          ok: false,
          name,
          runs: 1,
          seed,
          initialFailure: replayVal,
          shrunkFailure: replayVal,
          replayToken: options.replay,
          error: `Property "${name}" failed on replayed input ${replayVal}`,
        };
  }

  const tape = new Tape(seed);
  for (let i = 0; i < runs; i += 1) {
    const candidate = tape.pickInt(min, max);
    let passed = false;
    try {
      passed = predicate(candidate);
    } catch {
      passed = false;
    }
    if (!passed) {
      // Shrink toward 0 (or min if min > 0) using binary search
      const target = min <= 0 && max >= 0 ? 0 : min;
      let lo = target;
      let hi = candidate;
      let best = candidate;
      while (Math.abs(hi - lo) > 1) {
        const mid = Math.trunc((lo + hi) / 2);
        let midPassed = false;
        try {
          midPassed = predicate(mid);
        } catch {
          midPassed = false;
        }
        if (!midPassed) {
          best = mid;
          hi = mid;
        } else {
          lo = mid;
        }
      }
      // Check boundary `target` itself
      let targetPassed = false;
      try {
        targetPassed = predicate(target);
      } catch {
        targetPassed = false;
      }
      if (!targetPassed) {
        best = target;
      }
      const replayToken = `${seed}:${i}:${best}`;
      return {
        ok: false,
        name,
        runs: i + 1,
        seed,
        initialFailure: candidate,
        shrunkFailure: best,
        replayToken,
        error: `Property "${name}" failed at ${candidate} (shrunk to ${best}). Replay with: --replay ${replayToken}`,
      };
    }
  }

  return { ok: true, name, runs, seed };
}
