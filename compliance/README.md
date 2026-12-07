# Magic Rules Compliance Suite

An engine-neutral corpus for testing Magic rules. Each case pairs a game setup
and actions with assertions about the result. Any engine can run the cases by
implementing the [command-line adapter protocol](spec/adapter-protocol.md).
The reference runner needs Python 3.11 or newer and no third-party packages.

## Get a runnable copy

If you already have a prepared `compliance/` directory, skip to the next
section. A fresh Vizier source checkout contains the cases but needs generated
coverage indexes. From the repository root, run:

```sh
python3 scripts/sync_research.py restore comprehensive_rules
python3 scripts/prepare-compliance-corpus.py --output-root target/portable-compliance
```

Copy `target/portable-compliance/compliance/` to your project. That directory
is self-contained. It does not need Vizier, Rust, or the research snapshots.

## Run the suite

Run these commands from the prepared `compliance/` directory:

```sh
# Validate the corpus
python3 run.py check

# Try the protocol without a production engine
python3 run.py test portability --adapter python3 --adapter-arg example_adapter.py

# Test your engine
python3 run.py test foundation --adapter /path/to/engine-adapter
```

| Suite | What it checks |
| --- | --- |
| `portability` | A small protocol smoke test, runnable with the Python example adapter |
| `foundation` | Reusable engine capabilities, ordered by prerequisites |
| `comprehensive` | Coverage mapped to the numbered Comprehensive Rules |
| `set:<CODE>` | Behavior of cards in a set, such as `set:2ED` |
| `all` | Every fixture once, even when suites overlap |

Use `--transport batch` to keep adapter workers warm, `--jobs N` to set
parallelism, or `--json-report PATH` for machine-readable output. Run
`python3 run.py self-test` to test the Python framework itself.

## Implement an adapter or write a case

- [Adapter protocol](spec/adapter-protocol.md) covers commands, version
  negotiation, adapter exit codes, and single and batch transport.
- [Observation facts](spec/observation-facts.md) defines the values an adapter
  reports and the predicates a case can check.
- [Fixture format and actions](spec/fixtures.md) explains the `.mtg` and
  `.check` pair, card references, and decision syntax. See
  [templates](spec/templates.md) for reusing a foundation case with printed cards.
- [Runner and corpus reference](spec/runner.md) covers case selection, Oracle
  IDs, coverage ledgers, replay policy, and timing options.

## License and source data

All Vizier-authored material in this directory, including the compliance
corpus, specifications, and runner, is licensed under the
[Apache License 2.0](LICENSE). Copyright (c) 2026 Vizier contributors.
The corpus records release identities and hashes rather than redistributing
the full Comprehensive Rules or Oracle database. Card names and rule
references identify the external material an adapter must supply.
