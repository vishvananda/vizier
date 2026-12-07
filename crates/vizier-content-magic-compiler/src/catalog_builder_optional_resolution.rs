//! Optional resolution is derived from the typed effect, never its printed text.
use crate::{AbilitySpec, EffectSpec};

pub(super) fn has_optional_resolution(spec: &AbilitySpec) -> bool {
    crate::compiler_combat_partition::is_attached_blocked_power_damage(spec)
        || crate::compiler_combat_partition::unblocked_damage_amount(spec).is_some()
        || (spec.kind == crate::AbilityKind::Triggered
            && spec.trigger.as_ref().is_some_and(|trigger| {
                trigger.event == crate::TriggerEventKind::AttackerUnblocked
                    && trigger.subject == crate::TriggerSubject::CombatAttacker
            })
            && spec.effects == [EffectSpec::DealPowerDamageToTargetAndPreventCombatDamage])
        || crate::compiler_triggers::lowering::is_unblocked_assignment_and_discard(spec)
        || spec
            .effects
            .iter()
            .any(crate::compiler_converge_entry_draw::is_effect)
        || crate::compiler_triggers::provoke::is_effects(&spec.effects)
        || matches!(
            spec.effects.as_slice(),
            [EffectSpec::SelectedLibraryEffects { optional: true, .. }]
        )
        || matches!(
            spec.effects.as_slice(),
            [EffectSpec::Primitive(
                crate::EffectPrimitive::SearchRegion { optional: true, .. }
                    | crate::EffectPrimitive::ChangeObjectCounters { optional: true, .. }
                    | crate::EffectPrimitive::TransferCounters { optional: true, .. }
            )]
        )
        || crate::compiler_delayed_life_gain::is_delayed_effects(&spec.effects)
        || spec.effects.as_slice() == [EffectSpec::ControlTargetForgoingCombatDamage]
        || matches!(
            spec.effects.as_slice(),
            [EffectSpec::Primitive(crate::EffectPrimitive::Optional {
                chooser: None,
                ..
            })]
        )
        || spec.effects.iter().any(|effect| {
            matches!(
                effect,
                EffectSpec::TriggerPlayerChange {
                    effect: crate::TriggerEffect::MayAddManaForSnowLand { .. },
                }
            )
        })
        || matches!(
            spec.effects.as_slice(),
            [EffectSpec::Primitive(
                crate::EffectPrimitive::ManageLinkedExile {
                    kind: crate::LinkedExileProcedureKind::SacrificeSourceAndReturn,
                    ..
                }
            )]
        )
        || matches!(
            spec.effects.as_slice(),
            [EffectSpec::ScalarValueChoice(choice)] if choice.optional
        )
        || matches!(
            spec.effects.as_slice(),
            [EffectSpec::ThisTurnDrawnCardsLifeSettlement { .. }]
        )
        || matches!(
            spec.effects.as_slice(),
            [
                EffectSpec::SetTapped {
                    tapped: false,
                    recipient: crate::EffectRecipient::Target,
                },
                EffectSpec::SetTapped {
                    tapped: false,
                    recipient: crate::EffectRecipient::Source,
                },
            ]
        )
}
