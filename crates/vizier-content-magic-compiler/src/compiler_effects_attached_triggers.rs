//! Resolution lowering for attached-object trigger effects.

use crate::{
    AbilityKind, AbilitySpec, EffectRecipient, EffectSpec, TriggerControllerScope,
    TriggerEventKind, TriggerStep, TriggerSubject,
};
use vizier_rules::Program;

pub(super) fn lower(spec: &AbilitySpec) -> Option<Program> {
    lower_activation_counter(spec)
        .or_else(|| lower_combat_payment(spec))
        .or_else(|| lower_equipment_upkeep_destroy(spec))
}

fn lower_activation_counter(spec: &AbilitySpec) -> Option<Program> {
    let trigger = spec.trigger.as_ref()?;
    if spec.kind != AbilityKind::Triggered
        || !spec.targets.is_empty()
        || trigger.event != TriggerEventKind::AbilityActivated
        || trigger.activation_cost_filter != crate::TriggerActivationCostFilter::TapsSource
        || trigger.activation_kind_filter != crate::TriggerActivationKindFilter::NonMana
        || trigger.controller_scope != TriggerControllerScope::Any
        || trigger.subject != TriggerSubject::AttachedObject
        || spec.effects.as_slice() != [EffectSpec::CounterTarget(crate::EffectRecipient::Target)]
    {
        return None;
    }
    Some(vizier_content_magic::attached_trigger_programs::counter_activated_ability())
}

fn lower_combat_payment(spec: &AbilitySpec) -> Option<Program> {
    let trigger = spec.trigger.as_ref()?;
    let payment = trigger.resolution_payment.as_ref()?;
    if spec.kind != AbilityKind::Triggered
        || !spec.targets.is_empty()
        || spec.mode_choice.is_some()
        || spec.duration.is_some()
        || trigger.event != TriggerEventKind::AttackersDeclared
        || trigger.additional_events != [TriggerEventKind::BecomesBlocking]
        || trigger.controller_scope != TriggerControllerScope::Any
        || trigger.subject != TriggerSubject::AttachedObject
        || !matches!(payment.cost, crate::ResolutionPaymentCostSpec::Fixed(_))
        || payment.payer != crate::TriggerPlayer::AbilityController
        || payment.effect_on != crate::ResolutionPaymentOutcome::Paid
        || payment.repetition != crate::ResolutionPaymentRepetition::Once
        || !payment.preparation_effects.is_empty()
        || !matches!(
            payment.alternate_effects.as_slice(),
            [EffectSpec::DestroyObject {
                recipient: EffectRecipient::Source,
                regeneration_allowed: true,
            }]
        )
    {
        return None;
    }
    let [
        EffectSpec::SetTapped {
            tapped: true,
            recipient: EffectRecipient::AttachedObject,
        },
        EffectSpec::ChangeCombatMembership {
            kind: vizier_rules::CombatMembershipKind::Remove,
            selection: crate::ObjectSetSelection::Single(EffectRecipient::AttachedObject),
        },
        EffectSpec::ChangeCombatMembership {
            kind: vizier_rules::CombatMembershipKind::BecomeUnblocked,
            selection: crate::ObjectSetSelection::Related(selector),
        },
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    if selector.subject != EffectRecipient::AttachedObject
        || selector.relation != crate::ObjectRelationKind::CombatOpponent
        || selector.filters.as_slice()
            != [crate::ObjectSetFilter::BlockedOnlyByThisCombat {
                blocker: EffectRecipient::AttachedObject,
            }]
    {
        return None;
    }

    Some(vizier_content_magic::attached_trigger_programs::remove_attached_combatant())
}

fn lower_equipment_upkeep_destroy(spec: &AbilitySpec) -> Option<Program> {
    if spec.kind != AbilityKind::Triggered
        || !spec.trigger.as_ref().is_some_and(|trigger| {
            trigger.event == TriggerEventKind::StepOrPhase
                && trigger.step == Some(TriggerStep::Upkeep)
                && trigger.subject == TriggerSubject::AttachedObject
        })
    {
        return None;
    }
    let [
        EffectSpec::DestroyRelatedObjects {
            selector,
            regeneration_allowed,
        },
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    let mut program = crate::compiler_triggers::lowering::destroy_related_objects_program(
        selector,
        *regeneration_allowed,
    )?;
    // Enchanted Equipment is determined as this ability resolves, including
    // its Aura's last known attachment after the Aura leaves the battlefield.
    let old = program.parameters[0];
    let target = vizier_rules::Register::new(0, vizier_rules::ValueType::Target);
    let equipment = vizier_rules::Register::new(7, vizier_rules::ValueType::Object);
    crate::compiler_program_remap::operations(
        &mut program.operations,
        &|register| if register == old { equipment } else { register },
        0,
    );
    program.parameters = vec![target];
    program.operations.insert(
        0,
        vizier_rules::Operation::Query {
            out: equipment,
            kind: vizier_rules::QueryKind::TargetObject,
            inputs: vec![target],
        },
    );
    program
        .required_capabilities
        .insert(vizier_rules::Capability::StateQuery);
    Some(program)
}
