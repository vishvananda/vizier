# Conformance Lanes

Status: normative

The repository uses deterministic, dependency-free conformance lanes. Every
randomized sweep prints its fixed seed so a failure can be reproduced exactly.

| Lane | Coverage | Execution |
|---|---|---|
| Known answers | Canonical core hashes, RNG vectors, state hashes, cardpack bytes, and retained transcripts | Root gate |
| Properties | RNG domain, repeatability, and snapshot restoration over a fixed seed sweep | Root gate |
| Malformed vectors | Corrupt schemas, frames, state graphs, checkpoints, replays, and cardpacks | Root gate |
| Mutation fuzz smoke | 4,096 bounded deterministic byte mutations through both public frame decoders | Root gate |
| Cross-target determinism | One retained protocol transcript through native Rust and checked-in WASM | Root gate and scheduled lane |
| Hostile service | Authentication, fencing, bounds, retry, resume, routing, and full-game host tests | Root gate and scheduled release lane |
| Performance | Release property/service elapsed time and WASM initialization, boundary, frame, and output measurements | Scheduled lane |

Run the fast additions with `scripts/run-conformance.sh fast`. Use
`scripts/run-conformance.sh framework` after changing the compliance runner,
grammar, source schema, or adapter protocol; path-filtered CI runs it under the
oldest and newest supported Python versions. CI runs the complete root gate on
each change and `scripts/run-conformance.sh scheduled` weekly and on request.
Performance numbers are observations, not portable pass/fail limits; a stable
budget must name its runner before it becomes a gate.
