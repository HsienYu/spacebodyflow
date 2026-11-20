# Export results

- `first-red.txt`: initial compile-failing test run before the API was implemented.
- `cargo-test.txt`: final full crate test run.
- `benchmarks.csv`: release exporter time, counts and file sizes for 6 m cube snapshots at 10 cm and 5 cm, with all dots and a synthetic displaced sphere of 0.8 m radius. Timings include export and buffered file flush, excluding synthetic snapshot construction, under a 300% CPU quota and four build jobs on studio.
- `sample-surface.stl`: synthetic 10 cm displaced-region surface from the benchmark.
- `independent-surface-check.txt`: independent Python 3 standard-library binary STL parser results for that sample.
- `green-attempt*.txt`: intermediate failing test output retained so every failure remains inspectable.
