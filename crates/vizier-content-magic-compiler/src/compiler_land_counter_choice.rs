use vizier_rules::Program;

use crate::{
    AbilityAst, AbilityZone, EffectSpec, PermanentType, SourceTapCondition, TargetSpecPredicate,
    TriggerControllerScope, TriggerEffect, TriggerEventKind, TriggerPlayer, TriggerSpec,
    TriggerSubject,
};

pub(crate) fn land_entry_counter_or_damage(
    subtype: &str,
    amount: i64,
    neutral_pronoun: bool,
) -> (AbilityAst, &'static str, &'static str) {
    let trigger = TriggerSpec {
        event: TriggerEventKind::ZoneChange,
        additional_events: Vec::new(),
        step: None,
        source_tap_condition: SourceTapCondition::Any,
        activation_cost_filter: crate::TriggerActivationCostFilter::Any,
        activation_kind_filter: crate::TriggerActivationKindFilter::Any,
        observation_condition: None,
        intervening_condition: None,
        from_zone: None,
        to_zone: Some(AbilityZone::Battlefield),
        zone_change_reason: crate::ZoneChangeReasonFilter::Any,
        object_filter: Some(TargetSpecPredicate::PermanentSubtype(subtype.to_owned())),
        controller_scope: TriggerControllerScope::Any,
        exclude_source: false,
        subject: TriggerSubject::Any,
        resolution_payment: None,
        resolution_sacrifice: None,
    };
    (
        crate::ability_spec::trigger_ast(
            trigger,
            vec![EffectSpec::TriggerPlayerChange {
                effect: TriggerEffect::DealDamage {
                    player: TriggerPlayer::EventActor,
                    amount,
                },
            }],
        ),
        "trigger.player_subtype_entry_damage_or_counter",
        if neutral_pronoun {
            "trigger.resolution_optional_counter_or_damage_they"
        } else {
            "trigger.resolution_optional_counter_or_damage"
        },
    )
}

pub(super) fn lower_effect(spec: &crate::AbilitySpec) -> Option<Program> {
    damage_unless_counter_amount(spec).map(vizier_content_magic::land_entry_counter_choice::program)
}

pub(super) fn requires_resolution_object_choice(ast: &AbilityAst) -> bool {
    let AbilityAst::TriggeredEffects {
        trigger, effects, ..
    } = ast
    else {
        return false;
    };
    damage_unless_counter_amount_parts(trigger, effects).is_some()
}

pub(crate) fn damage_unless_counter_amount(spec: &crate::AbilitySpec) -> Option<i64> {
    if spec.kind != crate::AbilityKind::Triggered {
        return None;
    }
    damage_unless_counter_amount_parts(spec.trigger.as_ref()?, &spec.effects)
}

fn damage_unless_counter_amount_parts(
    trigger: &TriggerSpec,
    effects: &[EffectSpec],
) -> Option<i64> {
    let [
        EffectSpec::TriggerPlayerChange {
            effect:
                TriggerEffect::DealDamage {
                    player: TriggerPlayer::EventActor,
                    amount,
                },
        },
    ] = effects
    else {
        return None;
    };
    (trigger.event == TriggerEventKind::ZoneChange
        && trigger.subject == TriggerSubject::Any
        && trigger.to_zone == Some(AbilityZone::Battlefield)
        && matches!(
            trigger.object_filter.as_ref(),
            Some(TargetSpecPredicate::PermanentSubtype(_))
        ))
    .then_some(*amount)
}

pub(super) fn resolution_object_choice() -> crate::ResolutionObjectChoiceSpec {
    crate::ResolutionObjectChoiceSpec {
        predicate: TargetSpecPredicate::SourceControllerPermanentTypes(vec![
            PermanentType::Creature,
        ]),
        source_player: TriggerPlayer::EventActor,
        chooser: TriggerPlayer::EventActor,
        minimum: 0,
        maximum: 1,
        reveal: false,
    }
}
