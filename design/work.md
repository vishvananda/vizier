# Work

Status: active

- Continue the [Oracle lowering reset](oracle-lowering-reset.md). Use the
  [0.27.0 readings](oracle-grammar-cutover.md#oracle-grammar-0270) to
  lower the remaining grammar forms by node and
  migrate shared structured inputs to the Oracle AST or direct IR.
  Earlier IR versions get no compatibility path. Track phases, blockers
  and the vocabulary budget in the [lowering tracker](oracle-lowering-backlog.md).
  Verify shared rules with [printed-card foundation cases](real-card-compliance.md).
  Cards enter the verified pack in a
  [second pass](oracle-lowering-reset.md#second-pass-card-verification)
  with an AST check and card-specific cases.
- Extend [Search measurements](engine-performance.md#live-battlefield-checks)
  to games with active grants, triggers and larger battlefields. Sequential
  Bolt/Bears Search met the 10% Cantrip CPU target on both catalogs with
  the native release profile. Track instruction fetch stalls as well as CPU.
  Measure changed hash sections and forced blocking on large boards.
  Continue profiling [long PlayerView cases](engine-performance.md#recipient-disclosure-and-payment-quotes).
- Maintain [cross-engine compliance](oracle-grammar-cutover.md#cross-engine-integration-preflight)
  and expand [printed-card template coverage](compliance-templates.md).
- Extend the [card pipeline](card-pipeline.md) while preserving the
  [PlayerView admission contract](agents/card-worker.md#playerview-admission-on-the-unified-base)
  and [gate parity](gate-parity.md). Track publication and build latency in
  [validation optimization](card-build-validation-optimization.md).
- Finish the [on-demand card content](on-demand-card-content.md) runtime
  handoff and validate execution parity. Keep
  [serialized boundary admission](serialized-boundary-admission.md)
  explicit for new foundation data.
- Continue [recipient bot search](bot-search-agent.md),
  [private-deck evaluation](private-bot-evaluation.md) and the
  [composition-conditioned learning design](bot-composition-learning.md).
- Keep [development-pack editing](editor-card-authoring.md) and
  [discovery repair](discovery-fix-lane.md) in the engine and card-pipeline
  scope. The hosted service owns browser play and product publication.

## Parked

- [Large-state replay hashing](hash-merkle-benchmark.md).
- [Subgame multiplayer choices](early-expansions/multiplayer-continuations.md)
  and [additional rules work](mtg-data-model/implementation-tracker.md#later-work).
- [Shared effect porting](shared-effect-porting.md),
  [template composition](card-template-composition.md) and
  [zero-card migrations](migration-lane.md).
