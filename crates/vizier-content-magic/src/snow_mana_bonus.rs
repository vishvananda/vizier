//! Verified mana reward programs with a second amount for a snow mana source.

use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, IntegerComparison, Operation,
    Program, ProgramKind, QueryKind, Register, ValueType,
};

/// A conditional optional reward with the same mana kind at both amounts.
#[derive(Clone, Copy)]
pub struct SnowManaBonus {
    pub resource: i64,
    pub normal: u32,
    pub extra: u32,
}

impl SnowManaBonus {
    /// The optional choice supplies an amount. A zero input selects the
    /// maximum when forecasting production for automatic payments.
    #[must_use]
    pub fn program(self) -> Program {
        let player = Register::new(0, ValueType::Player);
        let object = Register::new(1, ValueType::Object);
        let chosen = Register::new(2, ValueType::Int);
        let resource = Register::new(3, ValueType::Int);
        let normal = Register::new(4, ValueType::Int);
        let extra = Register::new(5, ValueType::Int);
        let is_snow = Register::new(6, ValueType::Bool);
        let use_normal = Register::new(7, ValueType::Bool);
        let add = |amount| Operation::ApplyAction {
            kind: ActionKind::AddResource,
            inputs: vec![player, resource, amount],
            continuation_slot: None,
            item_bound: 1,
        };
        Program {
            version: IR_VERSION,
            continuation_version: CONTINUATION_VERSION,
            kind: ProgramKind::TriggerResolution,
            parameters: vec![player, object, chosen],
            captures: Vec::new(),
            required_capabilities: BTreeSet::from([
                Capability::StateQuery,
                Capability::CoreAction(ActionKind::AddResource),
            ]),
            operations: vec![
                Operation::ConstInt {
                    out: resource,
                    value: self.resource,
                },
                Operation::ConstInt {
                    out: normal,
                    value: i64::from(self.normal),
                },
                Operation::ConstInt {
                    out: extra,
                    value: i64::from(self.extra),
                },
                Operation::Query {
                    out: is_snow,
                    kind: QueryKind::ObjectIsSnow,
                    inputs: vec![object],
                },
                Operation::CompareInt {
                    out: use_normal,
                    left: normal,
                    right: chosen,
                    comparison: IntegerComparison::Equal,
                },
                Operation::If {
                    condition: is_snow,
                    then_operations: vec![Operation::If {
                        condition: use_normal,
                        then_operations: vec![add(normal)],
                        else_operations: vec![add(extra)],
                    }],
                    else_operations: vec![add(normal)],
                },
                Operation::Return,
            ],
        }
    }

    #[must_use]
    pub fn decode(program: &Program) -> Option<Self> {
        let [
            Operation::ConstInt {
                value: resource, ..
            },
            Operation::ConstInt { value: normal, .. },
            Operation::ConstInt { value: extra, .. },
            Operation::Query {
                kind: QueryKind::ObjectIsSnow,
                ..
            },
            Operation::CompareInt { .. },
            Operation::If { .. },
            Operation::Return,
        ] = program.operations.as_slice()
        else {
            return None;
        };
        let bonus = Self {
            resource: *resource,
            normal: u32::try_from(*normal).ok()?,
            extra: u32::try_from(*extra).ok()?,
        };
        (bonus.normal > 0 && bonus.normal < bonus.extra && *program == bonus.program())
            .then_some(bonus)
    }
}
