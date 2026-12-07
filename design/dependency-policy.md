# Dependency and license policy

Status: normative

Vizier prefers the Rust and Python standard libraries and the dependencies
already present in `Cargo.lock`. A new dependency must remove more risk or
complexity than it adds. Runtime dependencies require a design-level reason;
development tools must not leak into the shipped dependency graph.

All Cargo commands that verify or package the repository use `--locked`.
Registry packages must have lockfile checksums. Git dependencies and path
dependencies outside this workspace are not accepted. Allowed registries and
license identifiers are listed in `policy/dependencies.json`; any exception
must identify one exact package version and its reviewed license expression.

Run `python3 scripts/check-dependencies.py` after changing a manifest or
`Cargo.lock`. Dependency updates should be reviewed at least monthly while the
project is active. Security-advisory scanning is a separate CI lane because it
requires a current external advisory database.

The project source is available under either Apache-2.0 or MIT. Upstream MTG
research snapshots are not project source and must not be distributed until
their attribution and redistribution terms have been reviewed separately.
