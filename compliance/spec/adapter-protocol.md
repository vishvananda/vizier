# Compliance Adapter Protocol

Protocol version 2 defines one-shot execution and a persistent batch transport.
Adapters read UTF-8 source fixtures. Successful execution writes a version-1
typed observation fact stream. No Protobuf runtime or JSON observation codec is
part of the adapter boundary. Adapters write diagnostics to standard error only
when those bytes do not belong to a documented result.

## Commands

An adapter provides these commands:

```text
adapter capabilities
adapter run
adapter batch
adapter expand
adapter abilities CARD_NAME
```

`capabilities` writes one bounded UTF-8 JSON object and exits 0. It includes the
protocol version, grammar versions, default profiles, rules release, Oracle
release, capability keys, and whether batch transport is available.

The legacy concrete source tuple is compliance language 3 with
`isolated_action_v3`. Concrete language 5 adds explicit `oracle` UUID references
in state card declarations and direct casts. These positions require an
explicit UUID in version 5, which also rejects local card bodies. Casts by
object alias and engine-inserted defaults continue to work.
An adapter must advertise both
grammar version 5 and `oracle_id_v1` before a runner sends this form. The
additional `oracle_id_outside_game_v1` capability permits version-5 player
fields `outside_game = [oracle "UUID", ...]` and `companion = oracle "UUID"`.
The chosen companion must resolve to a card in that player's outside-game pool.
A known but unsupported outside-game card is a capability refusal, not an
illegal game action. Version 4
remains template authoring syntax. Oracle IDs identify whole cards, independently
of any face selector. Adapters resolve IDs against their pinned Oracle release;
malformed or unknown IDs and a mismatched Oracle release are fixture errors.
A known card unavailable to an engine is a capability refusal. The portable
[Oracle identity index](../catalog/oracle-ids.txt) records the snapshot release
and digest and contains sorted UUIDs without card text. Its generator validates
the pinned snapshot digest and excludes art, token, emblem and insert layouts.
The [name index](../catalog/oracle-names.tsv) lets the runner resolve readable
fixture names to IDs without a snapshot download. Adapters refuse retired
languages 1 and 2 as unsupported. Reconnect and idempotent resend are tested
through the network scenario protocol, not through compliance source actions.

Before either transport sends a case, the runner may materialize a suite's
execution policy as ordinary source-language runner directives. This happens
only in the execution copy; it does not modify the authored fixture. Adapters
therefore receive the same bounded UTF-8 document in single and batch modes and
need no suite-manifest parser or additional transport fields.

The reserved tag `boundary:recipient-root-order` selects PlayerView execution
and audits a semantic-root round trip after each export. The audit permutes the
recipient hand rows while preserving their handles and definitions, so it
checks that hand-row order carries no identity semantics.
It uses the fixture's actual decoded views at initial export, payment and
resolution boundaries. A private wait must retain its explicit incomplete
knowledge refusal; every executable boundary must rebuild and re-export the
same graph. Hidden-zone truth is supplied only as an offline audit hypothesis.

`expand` reads one source case from standard input and writes ProtoJSON for
`vizier.test.compliance.v1.ComplianceInput`. `abilities` lists the structured
ability references for one canonical card name.

## Single execution

`run` reads one `.mtg` document until EOF. It writes one observation or
diagnostic to standard output and exits with a case-result code:

| Code | Meaning |
|---:|---|
| 0 | Legal execution completed |
| 1 | Game action was illegal |
| 2 | Fixture, syntax, setup, or default error |
| 3 | Unsupported version or capability |
| 4 | Engine or adapter fault |

Only code 0 carries a complete observation beginning with:

```text
observation = 1;
legal;
```

The remaining statements are typed `path = value;` facts from the registry used
by `.check` files, plus `action[INDEX].result` and optional action reasons. Total
facts print false, zero, and empty values. Optional or inapplicable facts are
absent. Unordered collections use stable semantic order. The runner ignores
diagnostic text when a fixture expects code 1.

The normative version-1 paths and presence rules are listed in
[`observation-facts.md`](observation-facts.md).

## Persistent batch execution

The runner starts `batch`, writes `MTCB 2` plus LF, and waits for:

```text
READY 2 <metadata-byte-count>\n
<exact metadata bytes>\n
```

Metadata uses the same JSON object as `capabilities`. The runner then sends:

```text
CASE <request-id> <input-byte-count>\n
<exact input bytes>\n
```

The adapter responds:

```text
RESULT <request-id> <result-code> <output-byte-count>\n
<exact output bytes>\n
```

Counts measure payload bytes and exclude the required trailing LF. Request IDs
are unsigned decimal integers unique within one worker. A clean EOF makes the
batch process exit 0. Any other process exit describes a worker failure, not a
case result.

Parsers bound header and payload lengths before allocation. They handle partial
reads and multiple frames in one read. Standard output contains protocol frames
only. Both sides drain standard error so a full pipe cannot deadlock execution.
