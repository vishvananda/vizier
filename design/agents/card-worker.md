# Card implementation and review

Status: normative

Use the [lowering tracker](../oracle-lowering-backlog.md) to identify
missing capabilities. Develop the shared rule, add positive and negative
printed-card cases, and review their behavior at both boundaries.

## Rules the gates enforce

Follow the [workspace structure rules](../code-structure.md). Keep compiler
dependencies out of the runtime. Extend the existing typed owner for a
rule. Never select engine behavior by card name or Oracle ID.

### Oracle lowering reset

The [Oracle lowering reset](../oracle-lowering-reset.md) is open while
`policy/serialized-boundaries.json` has a `reset` entry.

- Oracle AST lowering lives in `oracle_node` in the compiler. Each AST type
  has one owner, and the owner matches its enum exhaustively with no wildcard
  arm. An owner lowers a variant or records a typed refusal.
- Do not add a matcher, an `AbilityAst`, `EffectSpec` or `EffectPrimitive`
  variant, a shape-specific renderer, or a card-shaped action, query or
  selector. The reset deletes these types.
- When node lowering refuses your card, return `needs_foundation` and name
  the refusing form and path from the audit
  (`oracle-grammar-audit`'s `node` field).
- When the grammar gives the wrong meaning, include the failing input,
  control, AST path, required operand and references in the handoff. Use
  the [reference bug process](../oracle-grammar-cutover.md#report-a-reference-bug).
  The coordinator checks for duplicates and files the issue.
- The integration change advances each changed serialized boundary once
  under the [reset rules](../oracle-lowering-reset.md#reset-rules).
  Refresh the checked packs together with the required versions.

## Shared owners

Magic runs on a game-neutral engine kernel and rules-text framework that any
game can build on
([code structure](../code-structure.md), [kernel extraction](../kernel-extraction.md)),
so the one-owner rule spans every game. The test for any new procedure or
effect: if another game could call it unchanged, it is shared; if it names a
Magic concept, it is Magic's.

- A game-neutral procedure (zone changes, damage, draws, costs and payments,
  trigger placement, counters and designations, state-based batches,
  decisions, target filtering, query aggregation, prevention) is implemented
  once in `vizier-engine`, as a generic function over the state-access and
  rule-hook traits, with a contract test in `vizier-engine-testkit`.
  `vizier-magic` supplies Magic's hook and vocabulary and keeps its own storage.
  Extend the engine owner that exists before adding one; a second
  implementation of the same procedure in `vizier-magic` is a defect.
- During the [lowering reset](#oracle-lowering-reset) an effect is a node
  lowering owner that emits IR over rule-level actions. `EffectPrimitive`,
  `AdditionalCostSpec`, `NumberExpr` and `ModeSpec` in `vizier-content-text`
  get no new variant: the reset removes that crate.
- Magic's own rules stay in `vizier-magic`, the compiler and `rules_text`:
  combat, mana and autotap, phases and steps, the seven layers, the Magic
  state-based list, keywords, Oracle recognizers and decoders.
- Rules text: `vizier-content-text` owns shapes, envelopes, the selection
  algebra and selector grammar, and gap diagnostics, and holds no phrases.
  During the reset, add no form, selector or dialect row to it: the Oracle
  AST is the parse, and display text comes from
  [templates](../oracle-lowering-reset.md#rules-text).
- The shape of a foundation's edit does not change: leaf modules plus
  insertions into the dispatch hubs. A kernel crate never depends on a game
  crate (`check-dependencies` refuses it) and names no Magic concept; a game
  reaches the kernel only through its public API.
- Run `scripts/check-kernel.sh` after changing kernel code. It checks
  formatting, lints, contract tests and the Magic integration.

## PlayerView admission on the unified base

Identify any change to representation, zone visibility, designation,
trigger capture, pending continuation, cost, action or rules text.
Name the shared owner and the positive and negative cases that exercise
it. Check the initial view and each affected suspension, zone change and
resolution boundary.

A new mechanic's foundation owns its PlayerView support. Its proof must
include both recipients, a serialized view round trip, an independent
recipient root and the issued action or payment continuation. Repair a
missing representation in its shared owner and retain the reproducer.
Reusing an existing effect still requires proof of the new composition.

The PlayerView foundation owner must use exhaustive matches over engine enums
in recipient export, admission, decode and independent-root construction. Ban
`_ =>` and catch-all bindings such as `other =>` at these mappings; name every
handled or rejected variant, including fallback cases for guarded arms. Add
`#![forbid(clippy::wildcard_enum_match_arm)]` to each owned mapping module so
strict lint prevents a catch-all from being restored. A new enum variant must
force a mapping decision on merge rather than silently become a generic
coverage refusal. Do not sidestep that decision with `if let` or `matches!`
chains in an otherwise complete dispatcher. Numeric wire-tag decoding retains
its unknown-tag refusal. Exhaustiveness proves the vocabulary was reviewed;
it does not prove visibility, bindings or continuations, so keep the recipient
cases and foundation proof above.

On the unified base, run every new mechanic or
card behavior fixture through the compliance adapter's `--player-view` mode as
well as its native mode. Use the same compiled adapter and materialized corpus.
The recipient path wire-round-trips both players' permitted views, binds the
issued action handles and uses the recipient payment planner; it has no native
fallback. Include positive and negative fixtures from the declared suite.
Recipient admission may reject before the native rules diagnostic, but missing
knowledge, unsupported vocabulary, export faults and exhausted search budgets
are coverage failures. Keep native cases and replay checks as the reference.
Record the exact base, case selection and source-bound PlayerView report.
Check affected cases during development and the full corpus before
publication.

When a later fixture action needs an untapped mana or convoke source, name the
earlier payment explicitly. Legal autotappers can choose different sources;
fixtures must not depend on alias order or an unspecified payment tie-break.
Keep payment permutations in separate payment-search tests. Privacy twins
should replay the same fixed choices.

Supported typed features need no card-specific projection change. A new
feature must export its permitted facts and current continuation and provide
public UI, bot/action and manual/automatic payment bindings as applicable.
Check both recipients, hidden-state redaction, stale decision/handle refusal
and wire round trips. Repair missing support in the shared owner. Do not add card-name
adapters, hidden IDs, omniscient fallback or a separate Adventure bot.

Backend verification runs primary and required engine analysis tests. Bot
search, planning and learning regressions have their own
[independent lane](../bot-test-lane.md); run relevant bot checks when a new
shape affects bot decisions. Preserve recipient legality, payment, privacy,
checkpoint and replay tests in the backend gate. New tests enter the complete
canonical inventory as usual; a card change must not change the protected
`separate_lanes` ownership policy.
