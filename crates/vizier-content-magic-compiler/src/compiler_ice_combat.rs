use crate::{
    AbilityAst, CounterChangeAmount, EffectDuration, EffectRecipient, EffectSpec,
    SourceTapCondition, TriggerControllerScope, TriggerStep,
};
use vizier_rules::{ObjectRelationKind, Program, ScheduleBoundaryKind, ScheduleStep};

#[path = "compiler_activated_ice.rs"]
mod snow;
pub(crate) use snow::chosen_snow_landwalk_with_delayed_return;

const END_OF_COMBAT: ScheduleBoundaryKind = ScheduleBoundaryKind {
    step: ScheduleStep::EndOfCombat,
    player: None,
};

pub(super) fn lower(spec: &crate::AbilitySpec) -> Option<Program> {
    if spec.kind != crate::AbilityKind::Triggered
        || spec.active_zones.as_slice() != [crate::AbilityZone::Battlefield]
        || !spec.targets.is_empty()
        || spec.duration.is_some()
    {
        return None;
    }
    let trigger = spec.trigger.as_ref()?;
    if trigger.event != crate::TriggerEventKind::StepOrPhase
        || trigger.step != Some(TriggerStep::EndOfCombat)
        || trigger.controller_scope != TriggerControllerScope::Any
        || trigger.source_tap_condition != SourceTapCondition::Any
        || trigger.subject != crate::TriggerSubject::Any
    {
        return None;
    }
    let [
        EffectSpec::ModifyRelatedObjects { counter, selector },
        EffectSpec::GiveAbility {
            recipient: EffectRecipient::Target,
            ..
        },
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    if selector.subject != EffectRecipient::Source
        || selector.relation != ObjectRelationKind::CombatOpponent
        || !selector.filters.is_empty()
    {
        return None;
    }
    Some(vizier_content_magic::combat_counter_untap_program(*counter))
}

pub(super) fn target_unblockable_then_destroy(
    activation: crate::ActivationSpec,
    target: crate::TargetSpecPredicate,
    destroys_source: bool,
) -> (AbilityAst, &'static str, &'static str) {
    let mut effects = vec![EffectSpec::CantBeBlockedUntilEndOfTurn {
        recipient: crate::EffectRecipient::Target,
    }];
    effects.push(EffectSpec::ScheduleEffect {
        boundary: END_OF_COMBAT,
        unless_paid: None,
        effect: crate::ScheduledPayload::CapturedObject {
            subject: crate::EffectRecipient::Target,
            action: crate::ScheduledObjectAction::Destroy { condition: None },
        },
    });
    if destroys_source {
        effects.push(EffectSpec::ScheduleEffect {
            boundary: END_OF_COMBAT,
            unless_paid: None,
            effect: crate::ScheduledPayload::CapturedObject {
                subject: crate::EffectRecipient::Source,
                action: crate::ScheduledObjectAction::Destroy { condition: None },
            },
        });
    }
    (
        crate::ability_spec::activated_effects(
            activation,
            vec![crate::ability_spec::one(target)],
            effects,
            Some(EffectDuration::UntilEndOfTurn),
        ),
        if destroys_source {
            "activated.target_unblockable_destroy_target_and_source_end_of_combat"
        } else {
            "activated.target_unblockable_destroy_target_end_of_combat"
        },
        if destroys_source {
            "combat.target_unblockable_destroy_target_and_source_end_of_combat"
        } else {
            "combat.target_unblockable_destroy_target_end_of_combat"
        },
    )
}

pub(crate) fn combat_related_counter_untap(
    counter: crate::CounterKind,
    removal_cost: crate::ManaCostExpr,
) -> (AbilityAst, &'static str, &'static str) {
    let granted = crate::ability_spec::activated_effects(
        crate::ability_spec::ordinary_activation(removal_cost, false),
        Vec::new(),
        vec![EffectSpec::Primitive(
            crate::EffectPrimitive::ChangeObjectCounters {
                optional: false,
                counter: Some(counter),
                amount: CounterChangeAmount::Fixed(-1),
                recipient: EffectRecipient::Source,
            },
        )],
        None,
    );
    (
        crate::ability_spec::trigger_ast(
            crate::ability_spec::step_trigger_spec(
                TriggerStep::EndOfCombat,
                TriggerControllerScope::Any,
                SourceTapCondition::Any,
            ),
            vec![
                EffectSpec::ModifyRelatedObjects {
                    counter,
                    selector: crate::RelatedObjectSetSelector {
                        subject: EffectRecipient::Source,
                        relation: ObjectRelationKind::CombatOpponent,
                        filters: Vec::new(),
                    },
                },
                EffectSpec::GiveAbility {
                    recipient: EffectRecipient::Target,
                    granted: Box::new(granted),
                    granted_syntax: "activated.remove_paralyzation_counter",
                    granted_mechanic: "counter.remove_paralyzation",
                    granted_ability_ordinal: 0,
                },
            ],
        ),
        "trigger.end_of_combat_paralyze_combat_objects",
        "trigger.end_of_combat_paralyze_combat_objects",
    )
}

pub(crate) fn end_of_combat_destroy_related() -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::trigger_ast(
            crate::ability_spec::step_trigger_spec(
                TriggerStep::EndOfCombat,
                TriggerControllerScope::Any,
                SourceTapCondition::Any,
            ),
            vec![EffectSpec::DestroyRelatedObjects {
                selector: crate::RelatedObjectSetSelector {
                    subject: EffectRecipient::Source,
                    relation: ObjectRelationKind::CombatOpponent,
                    filters: Vec::new(),
                },
                regeneration_allowed: true,
            }],
        ),
        "trigger.end_of_combat_destroy_combat_opponents",
        "trigger.end_of_combat_destroy_related_combat_objects",
    )
}
