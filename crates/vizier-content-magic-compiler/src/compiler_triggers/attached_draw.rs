use std::collections::BTreeSet;

use crate::{
    AbilityAst, AbilityZone, EffectSpec, PermanentType, SourceTapCondition, TargetSpecPredicate,
    TriggerActivationCostFilter, TriggerActivationKindFilter, TriggerControllerScope,
    TriggerEffect, TriggerEventKind, TriggerPlayer, TriggerSpec, TriggerStep, TriggerSubject,
    ZoneChangeReasonFilter,
};
use vizier_rules::{
    CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind, ProposalKind,
    QueryKind, Register, ValueType,
};

pub(crate) fn tap() -> (AbilityAst, &'static str, &'static str) {
    (
        trigger(
            TriggerEventKind::PermanentTapped,
            None,
            TriggerControllerScope::Any,
            TriggerSubject::AttachedObject,
            Some(creature_filter()),
            vec![EffectSpec::TriggerPlayerDraw {
                player: TriggerPlayer::AbilityController,
                count: 1,
            }],
        ),
        "trigger.attached_creature_tap_controller_draw",
        "trigger.attached_tap_draw",
    )
}

pub(crate) fn fixed_death_draw(
    count: u32,
    explicit_you: bool,
) -> (AbilityAst, &'static str, &'static str) {
    // "you draw" and the imperative "draw" are one rule; the mechanic keeps
    // the printed phrasing for rules text.
    let (syntax, mechanic) = if explicit_you {
        (
            "trigger.attached_creature_death_controller_draw",
            "trigger.attached_death_draw",
        )
    } else {
        (
            "trigger.attached_creature_dies_draw",
            "trigger.attached_creature_dies_draw",
        )
    };
    (
        death_trigger(vec![EffectSpec::TriggerPlayerDraw {
            player: TriggerPlayer::AbilityController,
            count,
        }]),
        syntax,
        mechanic,
    )
}

pub(crate) fn controller_upkeep_draw() -> (AbilityAst, &'static str, &'static str) {
    (
        trigger(
            TriggerEventKind::StepOrPhase,
            Some(TriggerStep::Upkeep),
            TriggerControllerScope::AttachedController,
            TriggerSubject::Any,
            None,
            vec![EffectSpec::TriggerPlayerDraw {
                player: TriggerPlayer::ActivePlayer,
                count: 1,
            }],
        ),
        "trigger.attached_creature_controller_upkeep_draw",
        "trigger.attached_controller_upkeep_draw",
    )
}

pub(crate) fn death_toughness_life_draw() -> (AbilityAst, &'static str, &'static str) {
    (
        death_trigger(vec![EffectSpec::TriggerPlayerChange {
            effect: TriggerEffect::GainLifeAndDrawEqualToSubjectToughness,
        }]),
        "trigger.attached_creature_death_controller_toughness_life_draw",
        "trigger.attached_death_toughness_life_draw",
    )
}

fn creature_filter() -> TargetSpecPredicate {
    TargetSpecPredicate::PermanentTypes(vec![PermanentType::Creature])
}

fn trigger(
    event: TriggerEventKind,
    step: Option<TriggerStep>,
    controller_scope: TriggerControllerScope,
    subject: TriggerSubject,
    object_filter: Option<TargetSpecPredicate>,
    effects: Vec<EffectSpec>,
) -> AbilityAst {
    crate::ability_spec::trigger_ast(
        TriggerSpec {
            event,
            step,
            source_tap_condition: SourceTapCondition::Any,
            additional_events: Vec::new(),
            activation_cost_filter: TriggerActivationCostFilter::Any,
            activation_kind_filter: TriggerActivationKindFilter::Any,
            observation_condition: None,
            intervening_condition: None,
            from_zone: None,
            to_zone: None,
            zone_change_reason: ZoneChangeReasonFilter::Any,
            object_filter,
            controller_scope,
            exclude_source: false,
            subject,
            resolution_payment: None,
            resolution_sacrifice: None,
        },
        effects,
    )
}

fn death_trigger(effects: Vec<EffectSpec>) -> AbilityAst {
    let mut ast = trigger(
        TriggerEventKind::ZoneChange,
        None,
        TriggerControllerScope::Any,
        TriggerSubject::AttachedObject,
        Some(creature_filter()),
        effects,
    );
    let AbilityAst::TriggeredEffects { trigger, .. } = &mut ast else {
        unreachable!("trigger_ast creates triggered effects")
    };
    trigger.from_zone = Some(AbilityZone::Battlefield);
    trigger.to_zone = Some(AbilityZone::Graveyard);
    ast
}

pub(crate) fn subject_toughness_life_draw_program() -> Program {
    let controller = Register::new(0, ValueType::Player);
    let subject = Register::new(1, ValueType::Object);
    let toughness = Register::new(2, ValueType::Int);
    let zero = Register::new(3, ValueType::Int);
    let amount = Register::new(4, ValueType::Int);
    let mut program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![controller, subject],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::StateQuery,
            Capability::LifeChangeProposal,
            Capability::DrawProposal,
        ]),
        operations: vec![
            Operation::Query {
                out: toughness,
                kind: QueryKind::ObjectToughness,
                inputs: vec![subject],
            },
            Operation::ConstInt {
                out: zero,
                value: 0,
            },
            Operation::CheckedSubtractFloorZero {
                out: amount,
                left: toughness,
                right: zero,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::LifeChange,
                inputs: vec![controller, amount],
            },
            Operation::ProposeEvent {
                kind: ProposalKind::Draw,
                inputs: vec![controller, amount],
            },
            Operation::Return,
        ],
    };
    crate::compiler_trigger_controller_binding::bind(&mut program, controller);
    program
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn attached_draw_compiles_tap_death_and_attached_controller_upkeep() {
        let cases = [
            (
                "Whenever enchanted creature becomes tapped, you draw a card.",
                TriggerEventKind::PermanentTapped,
                TriggerControllerScope::Any,
                TriggerSubject::AttachedObject,
                TriggerPlayer::AbilityController,
                1,
            ),
            (
                "When enchanted creature dies, you draw two cards.",
                TriggerEventKind::ZoneChange,
                TriggerControllerScope::Any,
                TriggerSubject::AttachedObject,
                TriggerPlayer::AbilityController,
                2,
            ),
            (
                "At the beginning of the upkeep of enchanted creature's controller, that player draws a card.",
                TriggerEventKind::StepOrPhase,
                TriggerControllerScope::AttachedController,
                TriggerSubject::Any,
                TriggerPlayer::ActivePlayer,
                1,
            ),
        ];
        for (clause, event, scope, subject, player, count) in cases {
            let ability = crate::compiler_aura::compile_attached_fixture("creature", clause);
            let trigger = ability
                .spec
                .trigger
                .as_ref()
                .expect("attached draw trigger");
            assert_eq!(trigger.event, event);
            assert_eq!(trigger.controller_scope, scope);
            assert_eq!(trigger.subject, subject);
            assert_eq!(
                ability.spec.effects,
                [EffectSpec::TriggerPlayerDraw { player, count }]
            );
        }
    }

    pub(crate) fn toughness_life_draw_program_queries_subject_and_proposes_both_effects() {
        let ability = crate::compiler_aura::compile_attached_fixture(
            "creature",
            "When enchanted creature dies, you gain X life and draw X cards, where X is its toughness.",
        );
        let program = &ability.program;
        assert_eq!(
            program.parameters,
            [
                Register::new(0, ValueType::Player),
                Register::new(1, ValueType::Object),
            ]
        );
        assert!(program.operations.iter().any(|operation| matches!(
            operation,
            Operation::Query { kind: QueryKind::ObjectToughness, inputs, .. }
                if inputs == &[Register::new(1, ValueType::Object)]
        )));
        assert_eq!(
            program
                .operations
                .iter()
                .filter_map(|operation| match operation {
                    Operation::ProposeEvent { kind, .. } => Some(*kind),
                    _ => None,
                })
                .collect::<Vec<_>>(),
            [ProposalKind::LifeChange, ProposalKind::Draw]
        );
        assert!(
            !program
                .operations
                .iter()
                .any(|operation| matches!(operation, Operation::NativeCall { .. }))
        );
    }
}
