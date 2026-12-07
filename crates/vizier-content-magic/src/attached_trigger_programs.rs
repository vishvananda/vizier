//! Canonical typed programs for attached-object activation, combat and upkeep clauses.
use std::collections::BTreeSet;
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, CaptureKind, CaptureSpec, DurationKind,
    IR_VERSION, IntegerComparison, Operation, Program, ProgramKind, ProposalKind, QueryKind,
    RegionKind, Register, SelectorKind, ValueType,
};
#[must_use]
pub fn counter_activated_ability() -> Program {
    let player = Register::new(0, ValueType::Player);
    let activated_ability = Register::new(1, ValueType::Object);
    let target = Register::new(2, ValueType::Target);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![player, activated_ability],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::CoreAction(
            ActionKind::CounterStackObject,
        )]),
        operations: vec![
            Operation::AsTarget {
                out: target,
                input: activated_ability,
            },
            Operation::ApplyAction {
                kind: ActionKind::CounterStackObject,
                inputs: vec![target],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}

#[must_use]
pub fn remove_attached_combatant() -> Program {
    let creature = Register::new(0, ValueType::Object);
    let relation = Register::new(1, ValueType::Int);
    let combat_opponents = Register::new(2, ValueType::ObjectSet);
    let only_blocked_by_creature = Register::new(3, ValueType::ObjectSet);
    let target = Register::new(4, ValueType::Target);
    let tapped = Register::new(5, ValueType::Bool);
    let creature_set = Register::new(6, ValueType::ObjectSet);
    let remove = Register::new(7, ValueType::CombatMembership);
    let become_unblocked = Register::new(8, ValueType::CombatMembership);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![creature],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::CoreAction(ActionKind::ChangeCombatMembership),
            Capability::CoreAction(ActionKind::SetObjectTapped),
        ]),
        operations: vec![
            Operation::ConstInt {
                out: relation,
                value: vizier_rules::ObjectRelationKind::CombatOpponent.runtime_tag(),
            },
            Operation::Select {
                out: combat_opponents,
                selector: SelectorKind::RelatedObjectsOfObject,
                inputs: vec![creature, relation],
                maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Select {
                out: only_blocked_by_creature,
                selector: SelectorKind::ObjectsInSetBlockedOnlyByObjectThisCombat,
                inputs: vec![combat_opponents, creature],
                maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::AsTarget {
                out: target,
                input: creature,
            },
            Operation::ConstBool {
                out: tapped,
                value: true,
            },
            Operation::ApplyAction {
                kind: ActionKind::SetObjectTapped,
                inputs: vec![target, tapped],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::AsObjectSet {
                out: creature_set,
                input: creature,
            },
            Operation::ConstCombatMembership {
                out: remove,
                value: vizier_rules::CombatMembershipKind::Remove,
            },
            Operation::ApplyAction {
                kind: ActionKind::ChangeCombatMembership,
                inputs: vec![remove, creature_set],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::ConstCombatMembership {
                out: become_unblocked,
                value: vizier_rules::CombatMembershipKind::BecomeUnblocked,
            },
            Operation::ApplyAction {
                kind: ActionKind::ChangeCombatMembership,
                inputs: vec![become_unblocked, only_blocked_by_creature],
                continuation_slot: None,
                item_bound: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Return,
        ],
    }
}

#[must_use]
pub fn reveal_land_or_modify(power_value: i64, toughness_value: i64) -> Program {
    let creature = Register::new(0, ValueType::Object);
    let ability = Register::new(1, ValueType::Ability);
    let controller = Register::new(2, ValueType::Player);
    let library = Register::new(3, ValueType::Region);
    let one = Register::new(4, ValueType::Int);
    let cards = Register::new(5, ValueType::ObjectSet);
    let zero = Register::new(7, ValueType::Int);
    let viewers = Register::new(9, ValueType::PlayerSet);
    let land_mask = Register::new(10, ValueType::Int);
    let lands = Register::new(11, ValueType::ObjectSet);
    let land_count = Register::new(12, ValueType::Int);
    let is_land = Register::new(13, ValueType::Bool);
    let target = Register::new(14, ValueType::Target);
    let regeneration = Register::new(15, ValueType::Bool);
    let power = Register::new(16, ValueType::Int);
    let toughness = Register::new(17, ValueType::Int);
    let duration = Register::new(18, ValueType::Duration);
    let captures = vec![
        CaptureSpec {
            tag: 0,
            kind: CaptureKind::LockedTarget,
            value_type: ValueType::Target,
        },
        CaptureSpec {
            tag: 1,
            kind: CaptureKind::ChosenValue,
            value_type: ValueType::Int,
        },
        CaptureSpec {
            tag: 2,
            kind: CaptureKind::ChosenValue,
            value_type: ValueType::Int,
        },
    ];
    let reveal_and_branch = vec![
        Operation::Select {
            out: viewers,
            selector: SelectorKind::PlayersInTurnOrder,
            inputs: Vec::new(),
            maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::ProposeEvent {
            kind: ProposalKind::Reveal,
            inputs: vec![cards, viewers],
        },
        Operation::ConstInt {
            out: land_mask,
            value: i64::from(crate::PermanentType::Land.runtime_bit()),
        },
        Operation::Select {
            out: lands,
            selector: SelectorKind::ObjectsInSetByCardType,
            inputs: vec![cards, land_mask],
            maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::Query {
            out: land_count,
            kind: QueryKind::ObjectSetSize,
            inputs: vec![lands],
        },
        Operation::CompareInt {
            out: is_land,
            left: land_count,
            right: zero,
            comparison: IntegerComparison::GreaterThan,
        },
        Operation::If {
            condition: is_land,
            then_operations: vec![
                Operation::AsTarget {
                    out: target,
                    input: creature,
                },
                Operation::ConstBool {
                    out: regeneration,
                    value: true,
                },
                Operation::ApplyAction {
                    kind: ActionKind::DestroyObject,
                    inputs: vec![target, regeneration],
                    continuation_slot: None,
                    item_bound: 1,
                },
                Operation::Return,
            ],
            else_operations: vec![
                Operation::AsTarget {
                    out: target,
                    input: creature,
                },
                Operation::Capture {
                    capture_tag: 0,
                    value: target,
                },
                Operation::ConstInt {
                    out: power,
                    value: power_value,
                },
                Operation::Capture {
                    capture_tag: 1,
                    value: power,
                },
                Operation::ConstInt {
                    out: toughness,
                    value: toughness_value,
                },
                Operation::Capture {
                    capture_tag: 2,
                    value: toughness,
                },
                Operation::ConstDuration {
                    out: duration,
                    value: DurationKind::UntilEndOfTurn,
                },
                Operation::ApplyAction {
                    kind: ActionKind::CreateContinuousEffect,
                    inputs: vec![ability, duration],
                    continuation_slot: None,
                    item_bound: 1,
                },
                Operation::Return,
            ],
        },
    ];
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![creature, controller, ability],
        captures,
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::CoreAction(ActionKind::CreateContinuousEffect),
            Capability::CoreAction(ActionKind::DestroyObject),
            Capability::RegionQuery,
            Capability::RevealProposal,
        ]),
        operations: vec![
            Operation::ResolveRegion {
                out: library,
                kind: RegionKind::Library,
                owner: Some(controller),
            },
            Operation::ConstInt { out: one, value: 1 },
            Operation::ConstInt {
                out: zero,
                value: 0,
            },
            Operation::Select {
                out: cards,
                selector: SelectorKind::TopObjectsInRegion,
                inputs: vec![library, one],
                maximum: 1,
            },
        ]
        .into_iter()
        .chain(reveal_and_branch)
        .collect(),
    }
}

#[must_use]
pub fn related_permanent_exists(relation_kind: i64, type_mask_value: i64) -> Program {
    let target = Register::new(0, ValueType::Target);
    let enchanted = Register::new(1, ValueType::Object);
    let relation = Register::new(2, ValueType::Int);
    let related = Register::new(3, ValueType::ObjectSet);
    let type_mask = Register::new(4, ValueType::Int);
    let matching = Register::new(5, ValueType::ObjectSet);
    let count = Register::new(6, ValueType::Int);
    let zero = Register::new(7, ValueType::Int);
    let exists = Register::new(8, ValueType::Bool);

    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerCondition,
        parameters: vec![target],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::StateQuery,
        ]),
        operations: vec![
            Operation::Query {
                out: enchanted,
                kind: QueryKind::TargetObject,
                inputs: vec![target],
            },
            Operation::ConstInt {
                out: relation,
                value: relation_kind,
            },
            Operation::Select {
                out: related,
                selector: SelectorKind::RelatedObjectsOfObject,
                inputs: vec![enchanted, relation],
                maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::ConstInt {
                out: type_mask,
                value: type_mask_value,
            },
            Operation::Select {
                out: matching,
                selector: SelectorKind::ObjectsInSetByCardType,
                inputs: vec![related, type_mask],
                maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Query {
                out: count,
                kind: QueryKind::ObjectSetSize,
                inputs: vec![matching],
            },
            Operation::ConstInt {
                out: zero,
                value: 0,
            },
            Operation::CompareInt {
                out: exists,
                left: count,
                right: zero,
                comparison: IntegerComparison::GreaterThan,
            },
            Operation::If {
                condition: exists,
                then_operations: vec![Operation::Return],
                else_operations: vec![Operation::Fail { code: 1 }],
            },
        ],
    }
}
