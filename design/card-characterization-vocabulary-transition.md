# Catalog vocabulary transition proof

Status: active

Progress: transition proof proposed; diagnostic export implemented separately.
The existing characterization and compatibility gates remain unchanged.

The separate `diagnose-vocabulary` staging operation exports the exact semantic
descriptors, native signatures and capabilities from both immutable catalogs.
It binds artifacts to the sealed batch and retained failed validation, and
records diagnostic history without changing status, grants or acceptance. It
does not execute gameplay or implement the transition proof proposed below.

Offline development also exports full production replays and every committed
boundary snapshot. The constrained comparator anchors the base to all 24 retained
cases, checks each original replay's derived hashes, and requires exact event
and state payloads apart from the bound catalog headers and recomputed hash
witnesses. Unknown fields remain in the comparison. It reports the first
unexplained payload difference and does not remap IDs. This subset does not
replace the old-catalog execution leg, compiled-content embedding, or checked
compatibility authority. It is not connected to live validation or publication.

The separate offline old-catalog leg now passes for all 24 cases: the proposed
engine loads the accepted catalog/ruleset sections through normal runtime
admission, reproduces every retained command/event/state hash, and produces
byte-identical complete replays and final snapshots. The transport uses isolated
diagnostic codec hooks and raw sections, never fabricated coverage or a
publishable cardpack. This establishes old-data execution only. It does not
establish the new catalog's linked-definition embedding or live authority.

Paired card-graph exports now retain every card and linked face, ability, token,
cost, program, component and printing record for all 24 cases. Five Python
regressions and both real Rust exports pass. Oracle identity proposals explain
which card IDs correspond, but their linked record bodies also differ. These
raw Debug exports are evidence, not a portable proof or authorization to remap
payloads. Complete typed linked-record normalization remains the next step.

The offline wire comparator accepts separate injective maps for exact catalog
ID wrapper types. It preserves all other payload bytes and rejects unknown
changes, malformed wrappers and numeric substitutions across ID domains.
Six regressions pass. Applying only the proposed card-ID correspondence to
492 retained snapshot/batch comparisons rejects additional face, ability,
program and card-name ID changes. Passing this diagnostic would still require
the independent complete graph proof, header/hash bindings and authority.

The strict Debug parser now parses all 24 paired cases (103,602 base records,
103,914 source records). Eight regressions cover syntax, limits, field retention
and erased ID contexts. The linked comparator seeds registry identities from
exact descriptors, follows owning-record links, and compares every non-ID value.
Ten regressions include swapped self IDs, ambiguous ability identities and changed
program bodies. All old exported records compare in all 24 cases. Unprinted
ability candidates require owner, ordinal, kind and mechanic, then full body
comparison; unused costs/programs require a unique exact body.

Applying these typed maps to all 492 retained snapshot/batch payload comparisons
accounts for 5,962 ID changes with no unexplained payload differences. The only
non-catalog program value is the unchanged `CORE_SPELL_PROGRAM` sentinel; its
identity is bound to identical source bytes at both commits. This remains offline
evidence: private derived indexes, original header/hash/receipt binding and
checked compatibility authority are outstanding.

The full retained ruleset comparison now passes all 24 cases. It checks every
old semantic descriptor including content hashes and required capabilities,
preserves their order, and requires exact native registry, capability and version
structures. Hash fields must match their original exports. The only additions
are the Flash Counter and Xira Arien card-name descriptors, matching the exact
registry additions. Five regressions reject changed native/capability fields,
unknown fields, duplicate descriptors, removals, changed descriptor bodies and
unbound hashes. This structural check does not itself establish production hash
provenance or acquire compatibility authority.

Private lookup indexes are now exported from the complete `DefinitionCatalog`
Debug body in isolated paired Rust probes. Both probes pass. Each export must
match every previously retained public table, registry and catalog identity;
all four private lookup maps preserve their old results through the typed maps
in all 24 cases. The two-job probe used a checked shared validator reservation,
released only after its owned systemd unit and process group stopped.

The offline trace comparator now accepts explicit typed maps while retaining
its original artifact-digest, protected-source, wire-schema, baseline, header,
footer and independently replayed hash checks. The bound check passes all 24
cases. It still cannot issue a refresh or acceptance receipt. The prospective
adapter must bind the complete trusted exporter/schema and case inventory,
validate source-only definitions and ranges, tie every proof to the exact sealed
proposal/candidate lineage, and obtain checked compatibility authority. Empty
or synthetic graph inputs and self-reported success flags are not authority.

The structural input prerequisite now passes both retained 24-case exports.
It extracts exact root record fields from bound Rust source, checks the complete
ordered baseline case inventory, rejects empty catalogs and incomplete Debug
records, and validates every old and added record's dense-ID domain and range.
Registry lookup maps must cover their exact entries. Six regressions cover
minimal/empty evidence, unknown domains, out-of-range references, unsupported
source layouts and changed case inventories. These checks remain offline; the
live adapter must still bind trusted execution provenance and exact sealed
candidate lineage before it may acquire compatibility authority.

The real paired offline export passed both production replay checks, but the
constrained comparison rejected the cohort: Animate Dead's initial card
definition ID changes from 468 to 470, with the same change in its first event.
The exact protobuf type is `CardDefinitionId` inside `snapshot.components`;
the container name must not be mistaken for `ComponentDefinitionId`.
All 24 cases contain event payload differences. A verified catalog card-ID
embedding is therefore required; changing only header/hash handling is unsound.

## Observed stopping condition

Comparing `base-probe.json` and `source-probe.json` shows all 24 command traces
unchanged, but all 24 ruleset hashes, event chain hashes, cardpack hashes and
normalized wire states differ. The first case's ruleset hash changes from
`afb4bb19091dbcc14d10945536dcf569819e63f9bb818bf4553aaa83952f1e77`
to `fe5c5b0d8232c16d057a922ffb740d22b0241f39f2b784ce9a3106ecad204ab0`.

The content compiler derives rules vocabulary from compiled cards, including
card names, subtypes and mechanic descriptors. Supporting additional cards can
therefore change this catalog-wide hash. This is a plausible explanation for
the mismatch, not an equivalence proof: these exports do not contain the exact
vocabulary descriptors or complete event stream. The exact additive descriptor
delta has not been established. Changed event hashes must not be attributed to
the ruleset change without inspecting the event payloads.

## Existing authority boundary

The v1 proof normalizes only `match_header.cardpack_hash`. It requires identical
ruleset hashes, event chain hashes and complete normalized wire state bytes.
Keep that contract and issued receipts unchanged. An old-catalog run of the new
engine would establish compatibility with old data only; it cannot certify the
new catalog or its different event stream.

The existing codec-transition authority permits a separately admitted, single
state-codec increment with unchanged event codec and hash profile. Its proof
also requires unchanged ruleset and event chain hashes. It does not cover this
transition. Do not relabel a vocabulary change as a codec migration.

The canary reservation helper excludes schema claims; validation and handoff
also reject any serialized-boundary claim. See
[the cutover gates](card-optimistic-cutover.md). A scope amendment for additional
card cases cannot authorize a change to those gates.

## Smallest safe prospective operation

Build a separate, versioned transition-proof operation and a checked authority
adapter before attempting recovery through a changed characterization baseline.
The adapter must bind the exact original cohort, candidate bundles, base and
proposal commits, prior failed receipt and retained compatibility decision.
It must acquire `serialization:semantic-hash` through the existing coordinator
ownership checks. An existing owner or intentional pause blocks admission;
card reservations do not confer ownership of this boundary. The authority
decision must state whether artifact or version-migration boundaries also apply
after examining the actual descriptor and artifact delta. Preserve all original
packet claims and histories; represent supplemental authority explicitly.

The September 10 live read-only check found both `serialization:semantic-hash`
and `serialization:snapshot-codec` owned by legacy B repair
`repair-c6edd47e4e9eaf215c15e6691ed23c83`. Its current lint repair must continue
under that ownership. A clean staging merge cannot release or transfer it.

The new proof requires three retained runs: the accepted base with its catalog,
the proposed engine with the exact old catalog, and the proposed engine with its
real new catalog. The old-catalog run must reproduce every retained production
command and event hash and full state bytes under the existing permitted
cardpack normalization. It is necessary but insufficient.

Export canonical vocabulary descriptors, native registry, capabilities and
compiled content from both catalogs. Prove an injective mapping by namespace
and external identity: every prior descriptor retains its schema, content hash
and capabilities; every prior native definition and compiled card retains its
meaning. Explain every addition using the owned candidate lineage. Replacing,
removing or reinterpreting an old definition fails this additive contract.
Compiler or linker identifiers may need mapping, but arbitrary hash or integer
substitution is not such a mapping.

For all 24 real-catalog executions, compare every committed event and every
authoritative state section through that proven mapping, including intermediate
states. Verify that changed hashes are exactly recomputed from the checked
mapped payloads. Retain both original byte streams and both actual production
hashes. Any unexplained field, event, identifier or state difference fails.

Only this complete proof could produce a new-contract refresh containing the
actual new event and state hashes, together with original baseline, paired
exports, descriptor map, authority digest and exact trusted exporter provenance.
Publisher and handoff verification must independently recheck those bindings.
The normal full gate and independent Astra review of the exact final tree remain
required; no proof export or authority record supplies their acceptance.

## Required regression coverage

Reject changed old descriptors, non-additive native/capability changes, an
unmapped event field, changed trace, changed old-card behavior, stale proposal,
altered exports, missing authority and occupied serialization reservations.
Exercise legitimate added vocabulary with a real Rust probe integration test,
then rerun the affected cohort's full validation. Keep v1 and prior codec proof
fixtures passing without changing their accepted normalization.

The checked admission and refresh adapter is implemented below; live canary
acceptance remains pending. Re-running the same proposal or clearing a retry
budget is not a substitute for the proof or its exclusive authority.

## Offline composition

`card_agent_vocabulary_composition.py` recomputes graph structure, linked old
records, full rulesets, private indexes, mapped production traces and old-catalog
execution against separately retained receipt digests and reviewed exporter Git
blobs. It binds exact base/source trees and requires the normalized source to
descend from the named proposal. Historical evidence for a predecessor cannot
authorize a scope successor. The output has no acceptance authority. A checked
adapter must still acquire execution anchors from trusted history, bind all
added definitions to the union grant, and obtain unoccupied compatibility
authority before fresh exact-target validation and independent review.

`prepare-vocabulary BATCH --expected-receipt-digest DIGEST --directory NEW
--reason TEXT` prepares the current sealed proposal in a separate retained
worktree. It checks original bundles, grants, reservations and seal history,
meters the existing diagnostic resource class, and runs only publication metadata
and test-inventory generation. It records a three-attempt allowance per exact
receipt, preserves failed sources and logs, and leaves batch acceptance unchanged.
The normal validation path still runs characterization. `verify-vocabulary-source
BATCH --event-id ID` rechecks the coordinator-recorded artifact, logs and exact
source tree for later exports; a file supplied by a candidate is not an anchor.
Neither operation grants schema compatibility, full validation or publication.
Install these commands only through a drained executor upgrade before live use.

A sealed scope witness must also be linked from its owned card's support shard
before coverage generation. The normalization wrapper checks the amendment's
exact fixture pair and parsed identity, the original support-shard grant and
card identity, then adds only the declared `set_cases` link. It preserves prior
links and every other field, including verification status. This records an
obligation, not a test result. Independent validation still executes the fixture.
Missing grants, malformed pairs and mismatched identities stop normalization.

## Checked compatibility admission

After `prepare-vocabulary-authority`, use `vocabulary-plan BATCH
--legacy-database PATH --request-event ID` to recompute the complete retained
proof and produce an immutable plan. `vocabulary-admit PLAN.json DECISION.json`
requires the plan digest, current authority, approver, reason, and strategy
`additive-card-vocabulary-retain-pinned-engine`. The repair supervisor may make
this decision; no human approval is required. It must wait for an unoccupied
`serialization:semantic-hash` reservation and an idle, unpaused sealed batch.

Admission reserves compatibility authority in the legacy ledger. It grants no
card acceptance or retry allowance. Normal validation then starts at the exact
prepared source and updates only the 24 baseline state/event hashes from the
recomputed trace proof. Case identities and command hashes cannot change.
Focused tests, inventory, consolidation checks, the full gate, independent
review and publication still run. Handoff resolves authority from host history
and rechecks the refresh bytes and exact tree. Verified settlement releases the
supplemental reservation alongside the existing Oracle reservations.

If main advances, retarget and regenerate source/export/composition evidence;
the old admission cannot authorize a new target. Do not upgrade active legacy
executors to install this path. Drain, back up and use checked pin upgrades.
