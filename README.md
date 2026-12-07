# Vizier

Vizier is a deterministic Rust engine for collectible card games. Magic: The
Gathering is its first ruleset. The repository holds the rules engine, the card
content compiler and its checked cardpacks, the wire and client contracts that
hosts build on, the compliance corpus, and the card pipeline that extends
supported cards. The compliance corpus tracks implemented rules and card behavior.

Read `design/spec.md` for the architecture and `design/work.md` for active work.
Run the repository gate from the root:

```sh
scripts/verify.sh
```

The pinned Rust toolchain is installed automatically by rustup. The gate also
expects Python 3.11 or newer and Node 26.0.0. The client WASM contract check
builds `vizier-client-core` for the `wasm32-unknown-unknown` Rust target with
wasm-bindgen 0.2.127.

Vizier has no browser client or server of its own. A host consumes the client
crates, the protocol schemas and a checked cardpack; the hosted service is one
such consumer and pins a vizier commit.

## Cardpacks

The checked artifacts under `fixtures/cardpacks/` are compiled from the card
sources in `fixtures/cards/`; nothing compiles Oracle JSON at startup. Refresh
and verify the Unlimited playtest pack with:

```sh
scripts/update-unlimited-playtest.sh
scripts/update-unlimited-playtest.sh --check
```

Research snapshots are ignored. Restore and verify the pinned corpus with:

```sh
python3 scripts/sync_research.py restore
python3 scripts/sync_research.py verify
```

Use `refresh` only when intentionally selecting new upstream releases.

Vizier is licensed under the [Apache License 2.0](LICENSE).
Copyright (c) 2026 Vizier contributors. Dependency and research-distribution
constraints are in `design/dependency-policy.md`.
