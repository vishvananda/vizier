//! Typed scheduling program for per-attacker combat payments.

use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, CaptureKind, CaptureSpec, IR_VERSION,
    MAXIMUM_BOUNDED_ITEMS, Operation, Program, ProgramKind, Register, SelectorKind, ValueType,
};

use crate::{AbilityKind, AbilitySpec, EffectSpec, GrantedKeyword};

pub(crate) fn first_strike_payment_program(spec: &AbilitySpec) -> Option<(Program, Vec<Program>)> {
    let [
        EffectSpec::CombatTargetPayment {
            full_payment,
            partial_payment,
            unpaid_blockers_gain_first_strike: true,
        },
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    if spec.kind != AbilityKind::Activated
        || spec.activation.is_none()
        || spec.trigger.is_some()
        || spec.duration.is_some()
        || !spec.targets.is_empty()
        || full_payment != partial_payment
        || !(1..=i64::from(MAXIMUM_BOUNDED_ITEMS)).contains(full_payment)
    {
        return None;
    }
    Some((
        combat_target_first_strike_payment_program(*full_payment),
        vec![
            crate::compiler_continuous_effect::constant_keyword_contribution_for_capture(
                GrantedKeyword::FirstStrike,
                CaptureSpec {
                    tag: 0,
                    kind: CaptureKind::LockedTarget,
                    value_type: ValueType::Target,
                },
            ),
        ],
    ))
}

fn combat_target_first_strike_payment_program(payment: i64) -> Program {
    let ability = Register::new(0, ValueType::Ability);
    let battlefield = Register::new(1, ValueType::Region);
    let creature_type = Register::new(2, ValueType::Int);
    let creatures = Register::new(3, ValueType::ObjectSet);
    let attacking = Register::new(4, ValueType::ObjectSet);
    let flying = Register::new(5, ValueType::Int);
    let without_flying = Register::new(6, ValueType::ObjectSet);
    let targets = Register::new(7, ValueType::TargetSet);
    let full_payment = Register::new(8, ValueType::Int);
    let partial_payment = Register::new(9, ValueType::Int);
    let grant_first_strike = Register::new(10, ValueType::Bool);
    let action = ActionKind::CombatTargetPaymentChoice;
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![ability],
        captures: crate::compiler_continuous_captures::target_effect_captures(),
        required_capabilities: BTreeSet::from([
            Capability::RegionQuery,
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::StateQuery,
            Capability::CoreAction(action),
        ]),
        operations: vec![
            Operation::ResolveRegion {
                out: battlefield,
                kind: vizier_rules::RegionKind::Battlefield,
                owner: None,
            },
            Operation::ConstInt {
                out: creature_type,
                value: i64::from(crate::PermanentType::Creature.runtime_bit()),
            },
            Operation::Select {
                out: creatures,
                selector: SelectorKind::ObjectsInRegionByCardType,
                inputs: vec![battlefield, creature_type],
                maximum: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Select {
                out: attacking,
                selector: SelectorKind::ObjectsInSetAttacking,
                inputs: vec![creatures],
                maximum: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::ConstInt {
                out: flying,
                value: GrantedKeyword::Flying.runtime_tag(),
            },
            Operation::Select {
                out: without_flying,
                selector: SelectorKind::ObjectsInSetWithoutKeyword,
                inputs: vec![attacking, flying],
                maximum: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Select {
                out: targets,
                selector: SelectorKind::TargetsFromObjects,
                inputs: vec![without_flying],
                maximum: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::ConstInt {
                out: full_payment,
                value: payment,
            },
            Operation::ConstInt {
                out: partial_payment,
                value: payment,
            },
            Operation::ConstBool {
                out: grant_first_strike,
                value: true,
            },
            Operation::ApplyAction {
                kind: action,
                inputs: vec![
                    ability,
                    targets,
                    full_payment,
                    partial_payment,
                    grant_first_strike,
                ],
                continuation_slot: Some(0),
                item_bound: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Return,
        ],
    }
}
