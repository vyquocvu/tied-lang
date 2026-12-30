# Benchmarks

Measured with `node benchmarks/bench.mjs` (Node 22, release native build + `tiedc` C11 release binary, single Linux VM; numbers vary by machine).

| example | source bytes | JS bytes | JS compile ms | Native bin bytes | Native run ms |
|---|---|---|---|---|---|
| 01_basics.tied | 458 | 420 | 0.265 | 16648 | 2.91 |
| 02_control_and_loops.tied | 599 | 705 | 0.251 | 16648 | 2.89 |
| 03_structs_and_value_semantics.tied | 633 | 1110 | 0.186 | 17008 | 3.04 |
| 04_enums_match_and_closures.tied | 950 | 2478 | 0.553 | 20944 | 2.57 |
| 05_task_pipeline.tied | 2454 | 8361 | 1.312 | 25320 | 3.20 |
| 06_async_and_stdlib.tied | 1485 | 28104 | 4.992 | 59416 | 6.36 |
| closures.tied | 795 | 1259 | 0.452 | 16840 | 2.60 |
| fizzbuzz.tied | 337 | 545 | 0.153 | 16320 | 2.66 |
| functions.tied | 514 | 535 | 0.232 | 16632 | 2.67 |
| hello.tied | 67 | 137 | 0.027 | 16168 | 2.81 |
| modeling.tied | 731 | 3667 | 0.466 | 21040 | 2.90 |
| option.tied | 876 | 2194 | 0.434 | 16832 | 2.63 |
| result.tied | 740 | 1564 | 0.385 | 16752 | 2.52 |
| shapes.tied | 1067 | 2702 | 0.541 | 16808 | 2.79 |
