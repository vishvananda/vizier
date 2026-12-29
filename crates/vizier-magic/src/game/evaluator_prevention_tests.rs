use std::collections::BTreeSet;

use vizier_content_magic::PermanentType;
use vizier_core::{ObjectId, PlayerId};
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, ChosenSourceFilterKind, IR_VERSION, Operation,
    Program, ProgramKind, Register, RulesetBuilder, ValueType,
};

use super::{ChosenSourceFilter, ProgramEffect, RuntimeValue, evaluate, tests::NoQueries};
use crate::state::TargetRef;

fn assert_counter_rider_prevention_action_keeps_typed_counter_and_ability() {
    let target = Register::new(0, ValueType::Target);
    let ability = Register::new(1, ValueType::Ability);
    let amount = Register::new(2, ValueType::Int);
    let counter = Register::new(3, ValueType::Int);
    let per = Register::new(4, ValueType::Int);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target, ability],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::CoreAction(
            ActionKind::PreventionShieldWithCounterRider,
        )]),
        operations: vec![
            Operation::ConstInt {
                out: amount,
                value: 3,
            },
            Operation::ConstInt {
                out: counter,
                value: vizier_content_magic::CounterKind::PlusZeroPlusOne.runtime_tag(),
            },
            Operation::ConstInt { out: per, value: 1 },
            Operation::ApplyAction {
                kind: ActionKind::PreventionShieldWithCounterRider,
                inputs: vec![target, amount, counter, per, ability],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    };
    let mut ruleset = RulesetBuilder::default();
    ruleset.provide_capability(Capability::CoreAction(
        ActionKind::PreventionShieldWithCounterRider,
    ));
    let ruleset = ruleset.freeze().expect("ruleset");
    let object = ObjectId::from_parts(42, 1);
    let definition = vizier_content_magic::AbilityDefId::from_index(7);
    assert_eq!(
        evaluate(
            &NoQueries,
            &ruleset,
            &program,
            vec![
                RuntimeValue::Target(TargetRef::Object(object)),
                RuntimeValue::Ability(definition),
            ],
        ),
        Ok(vec![ProgramEffect::PreventionShieldWithCounterRider {
            target: TargetRef::Object(object),
            amount: 3,
            counter_kind: vizier_content_magic::CounterKind::PlusZeroPlusOne.runtime_tag(),
            ability: definition,
        }])
    );
}

#[test]
fn prevention_effect_actions_emit_generic_runtime_effects() {
    let target = Register::new(0, ValueType::Target);
    let player = Register::new(1, ValueType::Player);
    let cost = Register::new(2, ValueType::Int);
    let amount = Register::new(3, ValueType::Int);
    let red = Register::new(4, ValueType::Int);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target, player],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CoreAction(ActionKind::CreatePreventionShield),
            Capability::CoreAction(ActionKind::CreateObjectCombatDamagePrevention),
            Capability::CoreAction(ActionKind::CreateCombatDamagePrevention),
            Capability::CoreAction(ActionKind::CreateDamageRedirectionToPlayer),
        ]),
        operations: vec![
            Operation::ConstInt {
                out: cost,
                value: 1,
            },
            Operation::ConstInt {
                out: amount,
                value: 3,
            },
            Operation::ApplyAction {
                kind: ActionKind::CreatePreventionShield,
                inputs: vec![target, amount, cost, amount],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::ConstInt { out: red, value: 3 },
            Operation::ApplyAction {
                kind: ActionKind::CreateObjectCombatDamagePrevention,
                inputs: vec![target, cost, red, cost, amount],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::ApplyAction {
                kind: ActionKind::CreateCombatDamagePrevention,
                inputs: Vec::new(),
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::ApplyAction {
                kind: ActionKind::CreateDamageRedirectionToPlayer,
                inputs: vec![target, player, amount],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    };
    let mut ruleset = RulesetBuilder::default();
    for kind in [
        ActionKind::CreatePreventionShield,
        ActionKind::CreateObjectCombatDamagePrevention,
        ActionKind::CreateCombatDamagePrevention,
        ActionKind::CreateDamageRedirectionToPlayer,
    ] {
        ruleset.provide_capability(Capability::CoreAction(kind));
    }
    let ruleset = ruleset.freeze().expect("ruleset");
    let player_id = PlayerId(3);
    let object_id = ObjectId::from_parts(12, 1);

    assert_eq!(
        evaluate(
            &NoQueries,
            &ruleset,
            &program,
            vec![
                RuntimeValue::Target(TargetRef::Object(object_id)),
                RuntimeValue::Player(player_id),
            ],
        ),
        Ok(vec![
            ProgramEffect::CreatePreventionShield {
                target: TargetRef::Object(object_id),
                amount: 3,
            },
            ProgramEffect::CreatePreventionPaymentPermission {
                target: TargetRef::Object(object_id),
                cost: 1,
                color: None,
                colored_cost: 0,
                source_only: false,
                amount: 3,
            },
            ProgramEffect::CreatePreventionPaymentPermission {
                target: TargetRef::Object(object_id),
                cost: 1,
                color: Some(crate::state::ManaKind::Red),
                colored_cost: 1,
                source_only: true,
                amount: 3,
            },
            ProgramEffect::CombatShield,
            ProgramEffect::CreateDamageRedirectionToPlayer {
                target: TargetRef::Object(object_id),
                player: player_id,
                amount: 3,
            },
        ])
    );
    assert_counter_rider_prevention_action_keeps_typed_counter_and_ability();
}

#[test]
fn chosen_source_prevention_actions_emit_typed_decision_effects() {
    crate::game::prevention::filtered_prevention_checks_current_and_last_known_source_properties();
    crate::game::prevention::filtered_prevention_rejects_invalid_operand_tags_and_masks();
    crate::game::resolution_evaluation::source_choices_include_referred_departed_incarnations_without_unrelated_history();
    let target = Register::new(0, ValueType::Target);
    let color_kind = Register::new(1, ValueType::Int);
    let color_mask = Register::new(2, ValueType::Int);
    let no_life = Register::new(3, ValueType::Bool);
    let any_kind = Register::new(4, ValueType::Int);
    let any_mask = Register::new(5, ValueType::Int);
    let gain_life = Register::new(6, ValueType::Bool);
    let permanent_kind = Register::new(7, ValueType::Int);
    let permanent_mask = Register::new(8, ValueType::Int);
    let unprevented = Register::new(9, ValueType::Int);
    let source_kind = Register::new(10, ValueType::Int);
    let source_mask = Register::new(11, ValueType::Int);
    let combined_color_mask = Register::new(12, ValueType::Int);
    let black_or_red = vizier_content_magic::ManaColor::Black.runtime_bit()
        | vizier_content_magic::ManaColor::Red.runtime_bit();
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::CoreAction(ActionKind::CreateChosenSourceDamagePrevention),
            Capability::CoreAction(ActionKind::CreateChosenSourceDamageRedirection),
            Capability::CoreAction(ActionKind::CreateUnblockedCombatDamagePrevention),
        ]),
        operations: vec![
            Operation::ConstInt {
                out: color_kind,
                value: ChosenSourceFilterKind::Color.runtime_tag(),
            },
            Operation::ConstInt {
                out: color_mask,
                value: 8,
            },
            Operation::ConstBool {
                out: no_life,
                value: false,
            },
            Operation::ApplyAction {
                kind: ActionKind::CreateChosenSourceDamagePrevention,
                inputs: vec![color_kind, color_mask, no_life],
                continuation_slot: Some(0),
                item_bound: 1,
            },
            Operation::ConstInt {
                out: combined_color_mask,
                value: i64::from(black_or_red),
            },
            Operation::ApplyAction {
                kind: ActionKind::CreateChosenSourceDamagePrevention,
                inputs: vec![color_kind, combined_color_mask, no_life],
                continuation_slot: Some(6),
                item_bound: 1,
            },
            Operation::ConstInt {
                out: any_kind,
                value: ChosenSourceFilterKind::Any.runtime_tag(),
            },
            Operation::ConstInt {
                out: any_mask,
                value: 0,
            },
            Operation::ConstBool {
                out: gain_life,
                value: true,
            },
            Operation::ApplyAction {
                kind: ActionKind::CreateChosenSourceDamagePrevention,
                inputs: vec![any_kind, any_mask, gain_life],
                continuation_slot: Some(1),
                item_bound: 1,
            },
            Operation::ApplyAction {
                kind: ActionKind::CreateChosenSourceDamageRedirection,
                inputs: vec![target],
                continuation_slot: Some(2),
                item_bound: 1,
            },
            Operation::ConstInt {
                out: permanent_kind,
                value: ChosenSourceFilterKind::PermanentType.runtime_tag(),
            },
            Operation::ConstInt {
                out: permanent_mask,
                value: i64::from(PermanentType::Artifact.runtime_bit()),
            },
            Operation::ApplyAction {
                kind: ActionKind::CreateChosenSourceDamagePrevention,
                inputs: vec![permanent_kind, permanent_mask, no_life],
                continuation_slot: Some(4),
                item_bound: 1,
            },
            Operation::ConstInt {
                out: unprevented,
                value: 1,
            },
            Operation::ApplyAction {
                kind: ActionKind::CreateUnblockedCombatDamagePrevention,
                inputs: vec![unprevented],
                continuation_slot: Some(3),
                item_bound: 1,
            },
            Operation::ConstInt {
                out: source_kind,
                value: ChosenSourceFilterKind::Source.runtime_tag(),
            },
            Operation::ConstInt {
                out: source_mask,
                value: 0,
            },
            Operation::ApplyAction {
                kind: ActionKind::CreateChosenSourceDamagePrevention,
                inputs: vec![source_kind, source_mask, no_life],
                continuation_slot: Some(5),
                item_bound: 1,
            },
            Operation::Return,
        ],
    };
    let mut ruleset = RulesetBuilder::default();
    for capability in &program.required_capabilities {
        ruleset.provide_capability(*capability);
    }
    let ruleset = ruleset.freeze().expect("ruleset");
    let target_id = ObjectId::from_parts(14, 1);

    assert_eq!(
        evaluate(
            &NoQueries,
            &ruleset,
            &program,
            vec![RuntimeValue::Target(TargetRef::Object(target_id))],
        ),
        Ok(vec![
            ProgramEffect::CreateChosenSourcePreventionShield {
                filter: ChosenSourceFilter::Color(8),
            },
            ProgramEffect::CreateChosenSourcePreventionShield {
                filter: ChosenSourceFilter::Color(black_or_red),
            },
            ProgramEffect::CreateChosenSourcePreventionAndLifeShield,
            ProgramEffect::CreateChosenSourceDamageRedirection {
                target: TargetRef::Object(target_id),
            },
            ProgramEffect::CreateChosenSourcePreventionShield {
                filter: ChosenSourceFilter::PermanentTypes(PermanentType::Artifact.runtime_bit(),),
            },
            ProgramEffect::CreateChosenUnblockedCombatPreventionShield { unprevented: 1 },
            ProgramEffect::CreateSourceDamagePreventionShield,
        ])
    );
}

#[test]
fn source_combat_marker_selects_source_shield_only() {
    use crate::state::ObjectReference;
    use vizier_rules::{CaptureKind, CaptureSpec, SOURCE_ONLY_COMBAT_PREVENTION_CAPTURE};
    let source = Register::new(0, ValueType::Object);
    let target = Register::new(1, ValueType::Target);
    let marker = Register::new(2, ValueType::Bool);
    let mut program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![source],
        captures: vec![CaptureSpec {
            tag: SOURCE_ONLY_COMBAT_PREVENTION_CAPTURE,
            kind: CaptureKind::ChosenValue,
            value_type: ValueType::Bool,
        }],
        required_capabilities: BTreeSet::from([Capability::CoreAction(
            ActionKind::CreateObjectCombatDamagePrevention,
        )]),
        operations: vec![
            Operation::ConstBool {
                out: marker,
                value: true,
            },
            Operation::Capture {
                capture_tag: SOURCE_ONLY_COMBAT_PREVENTION_CAPTURE,
                value: marker,
            },
            Operation::AsTarget {
                out: target,
                input: source,
            },
            Operation::ApplyAction {
                kind: ActionKind::CreateObjectCombatDamagePrevention,
                inputs: vec![target],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    };
    let mut builder = RulesetBuilder::default();
    builder.provide_capability(Capability::CoreAction(
        ActionKind::CreateObjectCombatDamagePrevention,
    ));
    let ruleset = builder.freeze().unwrap();
    let object = ObjectId::from_parts(42, 1);
    let inputs = vec![RuntimeValue::Object(ObjectReference::Live(object))];
    assert_eq!(
        evaluate(&NoQueries, &ruleset, &program, inputs.clone()),
        Ok(vec![ProgramEffect::CreateSourceCombatDamagePrevention {
            target: TargetRef::Object(object)
        }])
    );
    program.operations[0] = Operation::ConstBool {
        out: marker,
        value: false,
    };
    assert_eq!(
        evaluate(&NoQueries, &ruleset, &program, inputs),
        Ok(vec![ProgramEffect::CreateObjectCombatDamagePrevention {
            target: TargetRef::Object(object)
        }])
    );
}
