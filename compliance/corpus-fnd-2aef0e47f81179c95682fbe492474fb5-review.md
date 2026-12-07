# Source combat damage counter foundation

Base: `a9543c364d1a1a6bf4eb6f79d4d83c115d757a54`.

Reviewed predecessor: `6518b13e60b5fd6fa466835c5c8d735cdc2eec7c`.

The compiler composes the existing `Damage` event,
`TriggerSubject::SourceCombatDamage`, `Player` recipient filter, and
`ChangeObjectCounters` effect on `Source`. The existing counter lowering,
damage observer, trigger parameter binder, and counter-change evaluator remain
the canonical runtime owners. The source receives one counter per positive
combat damage event to a player, independent of the damage amount or ownership.
The new renderer validates those typed trigger and program shapes.

Positive proof: `foundation.source_combat_counter.unblocked`,
`foundation.source_combat_counter.larger_counter`,
`foundation.source_combat_counter.unequal_counter`, and
`foundation.source_combat_counter.double_strike`. The double-strike proof
checks that the first counter resolves before the second damage step.
Negative proof: `foundation.source_combat_counter.blocked`,
`foundation.source_combat_counter.noncombat`,
`foundation.source_combat_counter.zero_damage`, and
`foundation.source_combat_counter.other_source`.
All subjects are controlled by a player other than their owner.

Canonical exemplar cases prove the printed trigger together with immediate
attacks for the haste exemplars. Slith Ascendant grows in combat and then
survives a spell that can target only creatures with flying.

Recipient impact: this adds Oracle recognition and a rules-text rendering
shape while reusing existing trigger capture, source binding, and counter
state. It introduces no new representation, visibility, continuation, cost,
action, or serialized boundary. On this rebased base, all eight foundation cases listed above and the four
canonical exemplar cases (`set.ISD.stromkirk-patrol`,
`set.MRD.slith-firewalker`, `set.DKA.erdwal-ripper`, and
`set.MRD.slith-ascendant`) passed in both native and `--player-view` modes:
12 passed, zero failed, unsupported, or engine faults in each mode. Both
passes used the same materialized corpus, prepared canonical catalogs, and
compiled adapter. The recipient adapter wire-round-trips both players' views
and executes the issued action handles without a native fallback.

Source-bound report (2026-10-10):
`/tmp/vizier-2aef0e47-recipient-report.log`.
Prepared-source fingerprint:
`f0f32d5099992ac36cfa2d65fd22d14b97cd88c08edbf9b157f0fd1cdcf01b5f`.
Adapter SHA-256:
`4da80b61b7fa7246ab259509dcab7efa91a4426d886bfe5613cd0149d2e20ecc`.
The report records the base, complete case selection, and all three prepared
catalog hashes. This establishes recipient support for this packet's cases;
the integration checkout owns broader product certification.
