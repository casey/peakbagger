# Peak Bagger

## TODO

- [x] Benchmark performance
- [x] Profile benchmark
- [ ] Optimize performance
- [ ] Handle bad SRTM data

## Optimizations

### Replace `HashMap` with `FxHashMap` in `TileCache`

Profile showed 27.5% of CPU in HashMap hashing (`hash_one` 20.4% +
`Hasher::write` 7.1%). `TileCoord` is 4 bytes (two `i16`s) but `HashMap` uses
SipHash. Switched to `FxHashMap` from `rustc-hash` which uses a fast
multiply-xor hash.

- Baseline: 7.91s
- After: 5.16s
- **Improvement: 35%**
