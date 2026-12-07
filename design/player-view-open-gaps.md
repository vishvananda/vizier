# PlayerView gap investigations

Status: active

The [release and admission contracts](player-view-cutover.md) define current
facts, prompts, privacy and payment requirements. See the
[unified card workflow](player-view-card-lane-handoff.md) for admission and
the [private belief design](player-view-private-belief.md) for work on
incomplete search roots.

## Private-default composition sampling

Private views still refuse search while either starting list remains
undisclosed. The [private-belief tracker](player-view-private-belief.md)
records the broad probability owner and tiny conditional-probability tests.
The owner now conditions exact disclosures; test-only weighted roots
re-export the same fresh graph across private-deck twins. Live root
materialization, complete provenance and population mixture normalizers remain
search work after cutover. Private full-game delivery and payment evidence still
block release; do not treat those checks as posterior-calibration evidence.

The provenance review also found a missing knowledge entry for Ring of Ma'rûf's
outside-game card. The source now handles object creation and captures its
event-time disclosure through checked native replay. The [creation-evidence
tracker](player-view-private-belief.md#creation-evidence-27-september-2026)
keeps accumulated connection knowledge and complete provenance open.

## Provisional object-cost preparation

Built-in Adventure v1/v2 use recipient preparation for affordability in the
opt-in local PlayerView profile. V3/v4 also filter spells and abilities by that
readiness. Their legacy whole-match profiles retain their old behavior and
frozen hint-pack fences.

Provisional preparation now walks production object-cost choices before mana
in the shared bounded payment planner. It completes representative modes,
variables and targets as before. The built-in bot uses this same walk at an
open payment, instead of choosing the first legal cost without considering
mana. Manual completion retains the caller's chosen objects and refuses
incomplete costs.

This work exposed two defects: comparison keys omitted the provisional cost
selection, and a selected tap-cost object could also supply mana through a
tap activation. The comparison owner now stages cost identities on its cloned
cursor. The production payment owner rejects the double tap, while permitting
a mana tap before sacrificing that source. Tests rebind a prepared selection
by visible lineage across announcement rather than comparing handle numbers.

The 32-part walk can now commit a complete selection at its bound. Native
cases cover counted tap/sacrifice choices, same-graveyard exile, changed cost
comparison keys, budget exhaustion and a refused host payment's rollback.
The fresh-WASM Hand of Justice test reports ready before announcement, then
commits three tap-cost objects through the client in one Pay. The test starts
the activation; full policy games and remaining cost families still need
verification. See the [provisional cost tracker](player-view-history-reconstruction.md#provisional-object-cost-preparation-27-september-2026).

## Nonacting entry-value view admission

The Manabrew gate's Entry Prism fixture found that the importer rejected a
nonacting seat's public entry continuation because its UI had no decision.
Schema 87 now binds the continuation's subject and answering authority in
`decision_control`. The importer admits a nonacting public entry declaration
with an empty choice prefix, or a public resolution-mode continuation, while
requiring the authority's actionable prompt. The waiting view carries no
answer fence or command parent. Other private continuation families keep
their chooser-only admission.

`manabrew_nonacting_entry_choice_exports_only_a_public_wait` checks wire
export/decode parity and refuses to emit an external prompt for the waiting
seat. Native tests sample roots from each seat's view for color, basic-land
type and opponent declarations, resume their complete choice domains and
compare the resulting graphs. Relic Bind exercises the same path for a public
resolution-ability mode and its subsequent private target wait. Corruption
checks reject missing, foreign and conflicting seat bindings, multiple
continuations and an authority's dropped prompt. A fresh root rederives the
authority through the production query and rejects a forged valid seat.
The hidden-cast wire fixture compares the nonacting seat's bytes across
variable, target and payment stages. A topology-control fixture gives the
answering player a different seat from the subject and checks both exports.
The graph still lacks a constructor for that explicit topology control table;
fresh roots refuse it rather than trust the supplied authority. Retain this
coverage gap when auditing player-control and topology support before cutover.

## Adventure opening permanents in recipient roots

The September 24 deployed backend branch adds cards to the battlefield at
scenario setup without taking them from either starting deck. The player graph
now names the at-most-16 public setup copies by slot, owner and definition;
it binds a current handle only when that physical copy is independently
visible. The sampler adds these copies to the candidate physical pool without
inflating either registered deck. Private-deck lower bounds subtract them,
and fresh roots restore `ComponentOrigin::Scenario` so Adventure cannot treat
them as inventory. Schema 81 and its wire codec carry that provenance.

`opening_permanents_build_a_root_with_setup_provenance` covers the opening
scenario, a public graveyard move, and a concealed library move. Each sampled
root re-exports the full recipient graph and keeps the setup origin. It now
also advances play from each reconstructed position, shuffles the concealed
library, and checks Adventure's original-deck ownership after each step. This
found a root-only defect: removing a scenario copy from the synthetic deck
left a gap in its deck-slot numbering, so `adventure_ownership` rejected the
root with `OriginalPool`. The root now compacts only the remaining deck slots.
The production engine has no restart-game continuation yet; that case still
needs coverage when restart is admitted.

Ralph's `opening.txt` found that adding two setup permanents per seat made
19 of 28 learning games fail at the first searched mulligan-bottom choice.
The hand contained the right seven cards, but its engine object IDs had a
different order from a fresh root's IDs. The graph and UI now publish the
candidate set in recipient-handle order, and the root checks set membership
and count against the production choice without treating hand position or
allocator order as a rule. A scenario regression reconstructs a bottom
choice after a mulligan with a non-ID-ordered hand. The 28-game learning run
still needs a replay after the full player-view changes.

Found on 25 September 2026 while
[self-play moved onto the player view](bot-learned-search.md#self-play-from-the-player-view-25-september-2026),
on `codex/hosted-autotap-projection-20260922` at `e94beac35` and after.
None of these was introduced by that move; each is recorded here for the
[player-view unification](player-view-unification.md) work that owns it.

## Cockatrice's scheduled end-of-combat trigger

Two of 56 full-length view-based roster games stop with
`view: Graph(IncompleteKnowledge)` (woodland-scout against goblin-raider
and against moss-wolf). Both fail at the same check,
`semantic_trigger_payload.rs` `check`: Cockatrice's second ability ("Whenever
this creature blocks or becomes blocked by a non-Wall creature, destroy that
creature at end of combat") is on the stack with one captured value, the
other creature as `Object(Live(..))`, and `trigger_capture_schema::valid`
rejects it; the resolution program matches. So a recipient graph cannot
carry this trigger while it waits to resolve, and the player view refuses
the position rather than exporting a partial one.

Reproduce with
`VIZIER_LEARN_ONLY=woodland-scout:moss-wolf bot_learn probe 3000 2`; it
fails within about five minutes. The fix is to bind that capture's schema
through the export and the root's rebuild, with a fresh-root test that
re-exports the same graph.

The linked combat-block schedule admits its one object capture, but Ralph's
`cockatrice.txt` records that the real game still stopped one step later: its
scheduled end-of-combat `Pair` trigger carried the same live creature and the
capture gate rejected it. The earlier test ended with the block trigger on the
stack, so it could not have established this later path.

The gate admits a single object for a `StepOrPhase` `Pair` tied to a same-card,
same-link-group ability whose resolution schedules a program. The live-combat test advances
to that delayed trigger, builds and re-exports roots for both recipients, then
continues play. The original five-minute woodland-scout versus moss-wolf
reproduction still needs another run; focused tests do not replace it.

## Dragon Whelp's scheduled end-step sacrifice

Ralph's September 25 `bot-view-scenario-gaps.txt` records two keep-wolf games
that stop at turn 11. Dragon Whelp's fourth activation schedules its end-step
sacrifice. The delayed trigger captures the Whelp as one object, but the
capture validator accepted linked schedulers only for combat follow-ups.
Whelp schedules its program inside a conditional branch.

The validator now checks `ScheduleProgram` operations inside `If` branches
and admits the linked `StepOrPhase` follow-up. It still requires one object
capture and a same-owner, same-link-group scheduler. The unit regression
rejects missing or extra captures and an unrelated link group.
`a_root_reexports_dragon_whelps_scheduled_end_step_trigger` pays for four
activations, reaches the delayed trigger, then reconstructs and re-exports
roots for both recipients.

## A retained scenario source returns to a hidden zone

The same Ralph note records a river-scout versus keep-wolf game that stops
after Unsummon returns an opening Dwarven Warriors to its owner's hand.
The recipient still knows the departed ability source through a retained
snapshot. The sampler counted the scenario copy outside the registered deck,
but matched retained snapshots only to current public-zone rows. Neither a
visible hand card nor a sampled hidden hand card could supply that successor.

The sampler now considers recipient-bound private cards and sampled hand or
library slots. `SemanticRootHypothesis::hidden_successors` stores the hidden
links, with owner, zone and hypothesis index; the match player exports no such
links. Root construction binds those slots before moving witnesses, restores
their zone positions and setup provenance, and reinstalls visibility grants
on the final incarnations. It rejects invalid zones, owners or indices and
duplicate physical successors.

The retained-scenario regressions activate Dwarven Warriors, resolve its
ability, and move it to a hidden or revealed hand or library. For each
recipient they sample a fresh root, check the setup origin and retained
ability source, then re-export the view. They also check malformed
hidden-slot hypotheses and the opponent-hand redaction. The player-view wire
schema stays unchanged.

We validated the final code in Ralph's native CoW worktree: 1,490 engine
library tests and 366 wire library tests passed. We also ran
`cargo clippy --workspace --all-targets --offline -- -D warnings`,
`cargo fmt --all -- --check` and `git diff --check`; each passed. The local
and Linux code digests match.

Ralph's full-game Whelp and Unsummon reproductions still need a replay. The
final compatibility run remains deferred until the player-view changes finish.

## A root does not know which card an opponent drew

The rules history records each draw of the turn, and a recipient's graph
names the card only for the drawer: an opponent's draw is exported as
`Drew { card: None }`, as the privacy of their hand requires. A root built
for one player therefore starts with no identity for the other player's
drawn card, and nothing in the root hypothesis supplies one. Counting the
draws is unaffected. A rule that reads which card was drawn -- Sylvan
Library putting back cards drawn this turn, Jandor's Ring discarding the
last one -- reads nothing for that player inside the other player's
worlds.

A root should sample it: the hypothesis that assigns the opponent's hand
can also say which of those cards were drawn this turn, and in what order,
constrained by the draw count the graph carries. Until it does, searches
of positions where an opponent's drawn-card rule matters are wrong in that
player's worlds.

The root hypothesis now assigns redacted draw ordinals to distinct slots in
the sampled current hand, or leaves a draw unbound when the card may have
left it. Reconstruction binds those facts only in the root; the recipient
graph still redacts them. `a_root_can_bind_an_opponents_redacted_draw_to_its_sampled_hand`
checks the last-drawn rule query and rejects an invalid slot. A sampler
test checks sampled roots against the recipient graph. This is a broad
allocation, not a learned likelihood for which cards an opponent retained.
All fourteen `semantic_public` tests, including both new draw-root cases,
pass on Ralph.

`a_root_rebuilds_retained_combat_and_fights_like_its_source` meets this
directly: it builds a root for one player after the other has drawn, then
requires both players' graphs from the root to equal the source's. The
drawer's graph from that root cannot name the card, so the test asks for
something the root cannot know. Either the root samples the draw as above,
or the test compares only what the root's viewer could export.

## Forecast's activation marker on a hidden source

Once forecast's reveal ends, an opponent's graph drops the once-each-turn
activation marker of a card back in a hidden hand; every other designation
on a concealed source still refuses with `IncompleteKnowledge`
(`other_designations_on_a_concealed_source_still_refuse`). The activation was
public, so an opponent's sampled roots may allow a second forecast that
upkeep. A future concealed-source identity would close this.

## Library tests reported before the merge

Nine `vizier-magic` library tests failed at `e94beac35`. All nine pass after
the Ralph merge at `f18d1b2a2a` and again after the Cockatrice and draw
changes at `ed37fce56d`.
These are the original failures:

| test | failure |
| --- | --- |
| `semantic_choices::announcement_choices_roundtrip_paid_fireball_without_repaying` | 74 where 66 was expected |
| `root_audit_tests::pending_targeted_cast_payment_rebuilds_from_chooser_view` | the rebuilt `PlayerView` differs from the source's |
| `simulation_tests::knowledge::simulation_component_tracking_is_not_replaced_with_object_knowledge` | `Complete` where `UnsupportedKnowledgeLifetime` was expected |
| `simulation_tests::knowledge::simulation_temporary_identity_is_explicitly_unavailable` | `Complete` where `UnsupportedKnowledgeLifetime` was expected |
| `simulation_tests::knowledge::simulation_permanent_identity_follows_production_draw_and_shuffle_lifetime` | 0 where 2 was expected |
| `simulation_tests::knowledge::simulation_redundant_temporary_grant_preserves_complete_observation` | `StandardMulliganOnly` where `Unsupported` was expected |
| `knowledge_epoch::region_identity_rotation_revokes_region_grants` | 0 where 4 was expected |
| `semantic_public::a_root_rebuilds_retained_combat_and_fights_like_its_source` | the opponent's drawn card, above |
| `hash_key::the_bench_boards_keys_are_what_they_were` | every pinned bench-board key differs |

A bisect over the older branch is not linear: the failures arrive at different
commits across its merges, the bench keys first among the payment commits
and the Fireball count with the face-down graph rows of schema 31. The four
knowledge tests, region rotation, and bench keys no longer fail on the
merged branch. Passing the retained-combat test alone did not close the
opponent-draw gap: its continuation compares only the constructing
recipient's graph, which is why the dedicated draw-root tests were added.
