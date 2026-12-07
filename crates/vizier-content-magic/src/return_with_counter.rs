//! Typed return of the captured graveyard incarnation with an entry counter.
use crate::CounterKind;
use std::collections::BTreeSet;
use vizier_rules::{
    ActionKind, Capability, Operation, Program, ProgramKind, QueryKind, RegionKind, Register,
    ValueType,
};

/// The object parameter must name the exact successor captured by the zone trigger.
#[must_use]
pub fn program(counter_kind: CounterKind, count_value: u16) -> Program {
    controlled_program(counter_kind, count_value, false)
}

/// Return under the resolving ability controller instead of the card owner.
#[must_use]
pub fn controlled_program(
    counter_kind: CounterKind,
    count_value: u16,
    source_control: bool,
) -> Program {
    let object = Register::new(0, ValueType::Object);
    let controller = Register::new(1, ValueType::Player);
    let ability = Register::new(2, ValueType::Ability);
    let target = Register::new(3, ValueType::Target);
    let owner = Register::new(4, ValueType::Player);
    let graveyard = Register::new(5, ValueType::Region);
    let in_graveyard = Register::new(6, ValueType::Bool);
    let battlefield = Register::new(7, ValueType::Region);
    let ordinal = Register::new(8, ValueType::Int);
    let disabled = Register::new(9, ValueType::Bool);
    let counter = Register::new(10, ValueType::Int);
    let count = Register::new(11, ValueType::Int);
    let enabled = Register::new(12, ValueType::Bool);
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![object, controller, ability],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::StateQuery,
            Capability::OwnerQuery,
            Capability::RegionQuery,
            Capability::ZoneMoveProposal,
            Capability::CounterChangeProposal,
            Capability::CoreAction(ActionKind::CounteredObjectRelocation),
        ]),
        operations: vec![
            Operation::Query {
                out: owner,
                kind: QueryKind::ObjectOwner,
                inputs: vec![object],
            },
            Operation::ResolveRegion {
                out: graveyard,
                kind: RegionKind::Graveyard,
                owner: Some(owner),
            },
            Operation::Query {
                out: in_graveyard,
                kind: QueryKind::ObjectInRegion,
                inputs: vec![object, graveyard],
            },
            Operation::If {
                condition: in_graveyard,
                then_operations: vec![
                    Operation::AsTarget {
                        out: target,
                        input: object,
                    },
                    Operation::ResolveRegion {
                        out: battlefield,
                        kind: RegionKind::Battlefield,
                        owner: None,
                    },
                    Operation::ConstInt {
                        out: ordinal,
                        value: 0,
                    },
                    Operation::ConstBool {
                        out: disabled,
                        value: false,
                    },
                    Operation::ConstInt {
                        out: counter,
                        value: counter_kind.runtime_tag(),
                    },
                    Operation::ConstInt {
                        out: count,
                        value: i64::from(count_value),
                    },
                    Operation::ConstBool {
                        out: enabled,
                        value: true,
                    },
                    Operation::ApplyAction {
                        kind: ActionKind::CounteredObjectRelocation,
                        inputs: vec![
                            target,
                            battlefield,
                            if source_control { controller } else { owner },
                            ability,
                            ordinal,
                            disabled,
                            disabled,
                            counter,
                            count,
                            enabled,
                        ],
                        continuation_slot: None,
                        item_bound: 1,
                    },
                ],
                else_operations: Vec::new(),
            },
            Operation::Return,
        ],
    }
}
