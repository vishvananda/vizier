# Runner and corpus reference

Use the commands here from a prepared `compliance/` directory. The
[quick start](../README.md#get-a-runnable-copy) shows how to prepare one from
a Vizier source checkout.

## Validate fixtures and runner changes

```sh
python3 run.py check       # Validate grammar, manifests, fixture pairs, and coverage.
python3 run.py self-test   # Test the runner without an engine.
```

Run both after changing the runner, grammar, source schema, or adapter
protocol. Vizier's framework CI runs these checks separately from the
production-engine corpus tests.

## Execute a suite

```sh
python3 run.py test all --adapter /path/to/engine-adapter --transport batch
```

Use `--transport single`, `batch`, or `auto`. Batch mode keeps adapter
processes warm. Use `--jobs N` to bound parallelism and `--json-report PATH`
to save the results. The `all` suite selects every fixture once, even when
the foundation, comprehensive, and set suites overlap.

### Run two execution boundaries

To check an engine's native and PlayerView boundaries, pass
`--json-report native.json --also-player-view-report recipient.json`.
An adapter advertising `paired_boundaries_v1` runs each boundary against a
fresh fixture in the same worker and can share immutable compiled content.
Other adapters run separate passes. Each boundary has its own assertions,
timings, and report.

### Test Vizier with another cardpack

From the Vizier source checkout, run:

```sh
scripts/run-conformance.sh fast --player-view --oracle-pack path/to/cardpack.vzc
```

Omit `--oracle-pack` to use the checked-in Oracle Grammar cardpack. The
adapter verifies the compiler pin and admits the pack before running the
corpus. Both transports and budget remeasurement use the same run-local
copy. The `scheduled` lane also accepts `--oracle-pack`.

## Select cases

Use `test SUITE --case CASE_ID` for an exact case. Repeat `--case` to run a
set in one persistent adapter session. The runner rejects IDs outside the
suite and deduplicates the cases in suite order. In `test`, `--case` and
`--filter` are mutually exclusive.

Use `select SUITE --filter PATTERN --case CASE_ID` to print a focused
selection without an adapter. Repeat either option to build a union. A
filter matches IDs or fixture paths. An unmatched literal also tries a
substring match. An exact ID never expands. Vizier's focused gate passes
the selected IDs to `test --case` so it runs shared evidence once.

### Admit a pending set case during development

Vizier's card workers can add a set case before integration rebuilds the
derived tracker. The global flag `--pending-set-case set.SET.case_id`
admits that exact case for `check`, `select`, or `test`. It refuses absent
or already indexed cases and cases owned by another set.
`scripts/check-card-increment.sh` supplies the flag from its `--promote`
declarations. Routine verification and publication omit it.

## Oracle identifiers

Add `--oracle-ids` to `test` for an adapter that supports version 5 and
`oracle_id_v1`. After template expansion, the runner resolves canonical
names to IDs using the bundled index. Version 5 cases pass through. Local
card definitions and ambiguous or unknown names fail during preparation.

Run `check --oracle-ids` to require this identity contract for the whole
prepared corpus. Vizier's migration check instead compares
`catalog/oracle-legacy.json` with the remaining nonportable inputs. It
rejects new ones and edits to listed inputs. Remove an entry when its case
becomes Oracle-ready or moves out of the portable corpus.

## Execution policy

### Checkpoint and replay

Suite manifests can request a final checkpoint round trip and production
replay in their `execution` table. The runner inserts those directives into
the execution copy it sends to either transport. Leave routine
`checkpoint;` and `assert_replay;` directives out of authored fixtures.

An explicit `checkpoint;` is useful when a case needs to prove that a
pending choice, payment, hidden-zone operation, delayed action, or other
continuation survives restoration at that boundary. Put such cases in
foundation persistence coverage. Give each a unique `persistence:<family>`
tag. The corpus rejects unnamed, unpaired, or duplicate families.

### Portability adapter

The independent Python `example_adapter.py` implements just the
`portability` seed suite and imports no Vizier engine code. Framework CI
uses it to check single and persistent-batch transports, capability
negotiation, and typed unsupported results. New card semantics do not
require extending the Python model.

## Coverage and suite ownership

The corpus stores each fixture pair once. Suite descriptors select cases
by header IDs and tags. Small policy suites such as `portability` can use
an explicit list.

Add a regression to the earliest foundation level, numbered rule, or
set behavior it proves. The Comprehensive Rules ledger assigns each
numbered entry a disposition. A set with no distinct functional behavior
uses an `equivalent_to` entry instead of an empty or copied suite.

The set coverage ledgers map collector numbers and Oracle identities to
importer status and evidence. The checker rejects missing cards, duplicate
collector numbers, stale membership hashes, unknown case references, and
verified cards without the required foundation, numbered-rule, and set
evidence.

### Refresh derived indexes in Vizier

In the source checkout, edit fixture headers and card verification records.
Do not edit generated maps. Use `scripts/generate-compliance-indexes.py
--check` to diagnose the derived rule and card indexes. For Unlimited,
`scripts/update-unlimited-increment.sh` refreshes the rule links, audit,
candidate and playtest sources, evidence, cardpack, and playtest manifest.
Use `--check` to verify them without writing them. The command checks the
pinned snapshot and inventory hashes before compiling and writes its ranked
audit to `fixtures/cards/unlimited-audit.json` when refreshing.

## Change the fixture language

Update the [grammar](grammar.ebnf), [fixture reference](fixtures.md),
valid and invalid vectors, Python tests, and adapter tests together.
Existing versions retain their meaning. Adapters must reject unknown
syntax instead of inferring meaning from rules prose.

Language 3 uses the `isolated_action_v3` default profile. Language 4
[templates](templates.md) expand to language 3 before execution.
Language 5 supports explicit Oracle IDs. Languages 1 and 2 are retired.
Version 3 has one attack and block syntax. Network scenario tests own
disconnect and resend behavior.

## Exit status

| Runner exit code | Meaning |
| --- | --- |
| 0 | All selected cases passed |
| 1 | At least one selected case failed |
| 2 | Invalid command or corpus |
| 3 | Adapter could not start or communicate |

Adapter case codes are separate. See the [adapter protocol](adapter-protocol.md).
