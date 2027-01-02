# Dependency and license policy

Status: normative

Vizier prefers the Rust and Python standard libraries and the dependencies
already present in `Cargo.lock`. A new dependency must remove more risk or
complexity than it adds. Runtime dependencies require a design-level reason;
development tools must not leak into the shipped dependency graph.

All Cargo commands that verify or package the repository use `--locked`.
Registry packages must have lockfile checksums. Path dependencies outside this
workspace are not accepted. A Git dependency is accepted only from a source
that `policy/dependencies.json` names in full, with its commit, so that each
new revision is reviewed. Allowed registries and license identifiers are listed
there too; any license exception must identify one exact package version and
its reviewed license expression.

The one Git source is `magic-table`, which is not published to a registry. Its
`magic-table-proto` crate defines the messages that `vizier-table` speaks, and
a copy of them here could drift from the protocol. Its transport crate is used
only behind the `native` feature of `vizier-table`, for the two binaries.

Run `python3 scripts/check-dependencies.py` after changing a manifest or
`Cargo.lock`. Dependency updates should be reviewed at least monthly while the
project is active. Security-advisory scanning is a separate CI lane because it
requires a current external advisory database.

The project source is licensed under Apache-2.0. Upstream MTG research
snapshots are not project source and must not be distributed until
their attribution and redistribution terms have been reviewed separately.
