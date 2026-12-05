# v1.0.0 candidate — current-source offline eval and perf (2026-12-03)

Status: pre-freeze measurement on `207-v100-final-candidate`; this working-tree
result is not the final freeze proof. The exact candidate commit and repeat
freeze result are recorded under G08 after branch integration.

## Environment and commands

- Linux `x86_64-unknown-linux-gnu`, Rust `1.100.0` (`0ef1bc386`), LLVM 23.1.5.
- `PATH=/workspace/work/cargo-home/bin:/workspace/.bun/bin:$PATH`,
  `CARGO_HOME=/workspace/work/cargo-home`,
  `RUSTUP_HOME=/workspace/work/rustup-home`.
- The benchmark creates disposable synthetic skill corpora with 50, 100, 200,
  and 500 skills. Each size uses 30 warm recommendation iterations and 30 CLI
  process samples (`src/perf.rs`).

```sh
cargo build --locked
scripts/check-eval-gate.sh ./target/debug/skill-graph
./target/debug/skill-graph perf
```

The eval gate passed all 60 dataset cases: `required_recall=1.0`,
`required_recall_at3=1.0`, and `forbidden_hits=0`.

## Synthetic performance results

| Skills | Cold discover + build (ms) | Warm recommend p95 (ms) | CLI process p95 (ms) | CLI process max (ms) |
|---:|---:|---:|---:|---:|
| 50 | 10.88 | 2.59 | 24.62 | 75.29 |
| 100 | 27.17 | 3.94 | 30.62 | 31.57 |
| 200 | 38.83 | 5.50 | 81.14 | 90.23 |
| 500 | 91.43 | 14.17 | 164.62 | 211.03 |

The 500-skill warm recommendation p95 is below ADR-0002's 100 ms recommendation
reference. CLI process p95/max are below the 250 ms Hook budget, but this CLI
measurement is only a startup/resource proxy; it is not an end-to-end Hook
measurement. The benchmark command completed successfully, and every generated
corpus reported successful cleanup.

## Limits

This is an offline synthetic benchmark on one Linux host, not natural runtime
usage or cross-platform evidence. It does not establish G03/G04 live delivery
effect, and it is not the freeze-SHA evaluation/performance run required by G08.
