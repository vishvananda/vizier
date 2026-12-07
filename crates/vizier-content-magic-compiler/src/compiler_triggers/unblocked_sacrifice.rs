use crate::{
    AbilityAst, EffectRecipient, EffectSpec, ResolutionSacrificeChooser,
    ResolutionSacrificeOutcome, ResolutionSacrificeSpec, SourceTapCondition, TargetSpecPredicate,
    TriggerActivationCostFilter, TriggerActivationKindFilter, TriggerControllerScope,
    TriggerPlayer, TriggerSpec, TriggerSubject,
};
use vizier_rules::{ActionKind, Program, ProgramKind};

type ParsedTrigger = (AbilityAst, &'static str, &'static str);

pub(crate) fn destroy() -> ParsedTrigger {
    (
        crate::ability_spec::trigger_ast_with_targets(
            unblocked_source_trigger(),
            vec![crate::ability_spec::one(
                TargetSpecPredicate::DefendingPlayerCreature,
            )],
            vec![EffectSpec::DestroyObject {
                recipient: EffectRecipient::Target,
                regeneration_allowed: false,
            }],
        ),
        "trigger.unblocked_sacrifice_destroy",
        "trigger.unblocked_sacrifice_destroy",
    )
}

pub(crate) fn discard(count: u32) -> ParsedTrigger {
    (
        crate::ability_spec::trigger_ast_with_targets(
            unblocked_source_trigger(),
            Vec::new(),
            vec![EffectSpec::Primitive(
                crate::EffectPrimitive::ChosenDiscard {
                    count: crate::NumberExpr::Constant(i64::from(count)),
                    player: EffectRecipient::TriggerEventPlayer,
                    chooser: EffectRecipient::TriggerEventPlayer,
                },
            )],
        ),
        "trigger.unblocked_sacrifice_discard",
        "trigger.unblocked_sacrifice_discard",
    )
}

fn unblocked_source_trigger() -> TriggerSpec {
    TriggerSpec {
        observation_condition: None,
        event: crate::TriggerEventKind::AttackerUnblocked,
        additional_events: Vec::new(),
        step: None,
        source_tap_condition: SourceTapCondition::Any,
        activation_cost_filter: TriggerActivationCostFilter::Any,
        activation_kind_filter: TriggerActivationKindFilter::Any,
        intervening_condition: None,
        from_zone: None,
        to_zone: None,
        zone_change_reason: crate::ZoneChangeReasonFilter::Any,
        object_filter: None,
        controller_scope: TriggerControllerScope::Any,
        exclude_source: false,
        subject: TriggerSubject::Source,
        resolution_payment: None,
        resolution_sacrifice: Some(ResolutionSacrificeSpec {
            unless_opponent_counters: None,
            // The cost identifies the source, which can lose its creature type after attacking.
            predicate: TargetSpecPredicate::Permanent,
            controller: TriggerPlayer::AbilityController,
            chooser: ResolutionSacrificeChooser::Controller,
            exclude_source: false,
            source_only: true,
            minimum: 0,
            effect_on: ResolutionSacrificeOutcome::Sacrificed,
        }),
    }
}

pub(super) fn lower_effects(spec: &crate::AbilitySpec) -> Option<Program> {
    if spec.kind != crate::AbilityKind::Triggered
        || !spec.trigger.as_ref().is_some_and(|trigger| {
            trigger.event == crate::TriggerEventKind::AttackerUnblocked
                && trigger.additional_events.is_empty()
                && trigger.subject == TriggerSubject::Source
                && trigger.controller_scope == TriggerControllerScope::Any
        })
        || !spec.resolution_sacrifice.as_ref().is_some_and(|sacrifice| {
            sacrifice.predicate == TargetSpecPredicate::Permanent
                && sacrifice.controller == TriggerPlayer::AbilityController
                && sacrifice.chooser == ResolutionSacrificeChooser::Controller
                && !sacrifice.exclude_source
                && sacrifice.source_only
                && sacrifice.minimum == 0
                && sacrifice.effect_on == ResolutionSacrificeOutcome::Sacrificed
        })
    {
        return None;
    }
    let [target] = spec.targets.as_slice() else {
        return None;
    };
    if target.minimum != 1
        || target.maximum != 1
        || !target.distinct
        || target.predicate != TargetSpecPredicate::DefendingPlayerCreature
        || spec.effects.as_slice()
            != [EffectSpec::DestroyObject {
                recipient: EffectRecipient::Target,
                regeneration_allowed: false,
            }]
    {
        return None;
    }
    Some(crate::compiler_effects::target_bool_action_program(
        ActionKind::DestroyObject,
        false,
        ProgramKind::TriggerResolution,
    ))
}
