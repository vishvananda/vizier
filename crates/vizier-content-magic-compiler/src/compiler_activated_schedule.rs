//! Parse immediate clauses and a source-bound delayed payload independently.

use crate::{
    AbilityAst, ActivationSpec, AdditionalCostSpec, EffectRecipient, EffectSpec,
    TargetSpecPredicate,
};

pub(crate) fn mana_and_schedule_opponent_control() -> (AbilityAst, &'static str, &'static str) {
    let mut ast = crate::ability_spec::mana_ability(
        None,
        true,
        false,
        vec![
            crate::ManaColor::White,
            crate::ManaColor::Blue,
            crate::ManaColor::Black,
            crate::ManaColor::Red,
            crate::ManaColor::Green,
        ],
        1,
        true,
    );
    let AbilityAst::ActivatedEffects { effects, .. } = &mut ast else {
        unreachable!("mana ability builder returns an activated ability")
    };
    effects.push(EffectSpec::ScheduleEffect {
        unless_paid: None,
        boundary: vizier_rules::ScheduleBoundaryKind::any(vizier_rules::ScheduleStep::End),
        effect: crate::ScheduledPayload::Resolve(Box::new(EffectSpec::SetController {
            recipient: EffectRecipient::Source,
            controller: crate::EffectPlayer::OpponentOfAbilityController,
        })),
    });
    (
        ast,
        "activated.add_mana_and_schedule_control",
        "mana.add_one_color_choice_and_schedule_control",
    )
}

pub(crate) fn ordered_source_schedule(
    activation: ActivationSpec,
    additional_costs: Vec<AdditionalCostSpec>,
    effects: Vec<EffectSpec>,
) -> (AbilityAst, &'static str, &'static str) {
    // Preserve published cold routing aliases. The payload is not inferred
    // from these labels by lowering or rendering.
    let mechanic = match effects.as_slice() {
        [
            EffectSpec::Primitive(crate::EffectPrimitive::DealDamage { .. }),
            EffectSpec::ScheduleEffect {
                effect:
                    crate::ScheduledPayload::CapturedObject {
                        subject: crate::EffectRecipient::Source,
                        action: crate::ScheduledObjectAction::Destroy { condition: None },
                    },
                ..
            },
        ] => "damage.targeted_and_schedule_source_destroy",
        [
            EffectSpec::Primitive(crate::EffectPrimitive::PreventDamage { .. }),
            EffectSpec::ScheduleEffect {
                effect:
                    crate::ScheduledPayload::CapturedObject {
                        subject: crate::EffectRecipient::Source,
                        action: crate::ScheduledObjectAction::Move(_),
                    },
                ..
            },
        ] => "damage.prevention.target_and_schedule_source_owner_hand",
        _ => "effects.ordered",
    };
    (
        AbilityAst::ActivatedEffects {
            activation,
            additional_costs,
            targets: vec![crate::ability_spec::one(TargetSpecPredicate::Any)],
            mode_choice: None,
            effects,
            duration: None,
        },
        "activated.ordered_effects",
        mechanic,
    )
}

pub(crate) fn append_delayed_draw(
    mut ast: AbilityAst,
) -> Option<(AbilityAst, &'static str, &'static str)> {
    let AbilityAst::ActivatedEffects { effects, .. } = &mut ast else {
        return None;
    };
    effects.push(crate::compiler_schedule::delayed_draw_effect());
    Some((
        ast,
        "activated.effect_and_delayed_draw",
        "effects.schedule_controller_draw",
    ))
}
