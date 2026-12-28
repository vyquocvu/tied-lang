# Benchmarks

Measured with `node benchmarks/bench.mjs` (Node 22, release native build, single VM; numbers vary by machine).

| example | source bytes | JS bytes | compile ms (mean of 200) |
|---|---|---|---|
| closures.tied | 795 | 1259 | 0.422 |
| fizzbuzz.tied | 337 | 545 | 0.142 |
| functions.tied | 514 | 535 | 0.210 |
| hello.tied | 67 | 137 | 0.020 |
| option.tied | 876 | 1888 | 0.371 |
| result.tied | 740 | 1334 | 0.327 |
| shapes.tied | 1067 | 2204 | 0.442 |
