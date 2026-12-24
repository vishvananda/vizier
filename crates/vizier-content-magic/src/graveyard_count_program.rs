//! Typed count expressions reuse the shared region selection and aggregation IR.
use crate::PermanentType;
use vizier_rules::{
    Capability, Operation, Program, ProgramKind, ProposalKind, QueryKind, RegionKind, Register,
    SelectorKind, ValueType,
};

/// Count at evaluation time, using the ability controller rather than a target's controller.
#[must_use]
pub fn program(card_type: PermanentType, kind: ProgramKind) -> Program {
    let controller = Register::new(0, ValueType::Player);
    let subject = Register::new(1, ValueType::Target);
    let graveyard = Register::new(2, ValueType::Region);
    let mask = Register::new(3, ValueType::Int);
    let cards = Register::new(4, ValueType::ObjectSet);
    let count = Register::new(5, ValueType::Int);
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind,
        parameters: vec![controller, subject],
        captures: vec![],
        required_capabilities: [
            Capability::RegionQuery,
            Capability::CandidateSelection,
            Capability::TargetValidation,
            Capability::DamageProposal,
        ]
        .into(),
        operations: vec![
            Operation::ValidateTarget {
                target: subject,
                target_spec: 1,
            },
            Operation::ResolveRegion {
                out: graveyard,
                kind: RegionKind::Graveyard,
                owner: Some(controller),
            },
            Operation::ConstInt {
                out: mask,
                value: i64::from(card_type.runtime_bit()),
            },
            Operation::Select {
                out: cards,
                selector: SelectorKind::ObjectsInRegionByCardType,
                inputs: vec![graveyard, mask],
                maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Query {
                out: count,
                kind: QueryKind::ObjectSetSize,
                inputs: vec![cards],
            },
            Operation::ProposeEvent {
                kind: ProposalKind::Damage,
                inputs: vec![subject, count],
            },
            Operation::Return,
        ],
    }
}

/// Strict reconstruction checks every operand and the count's consuming operation.
#[must_use]
pub fn decode(program_value: &Program) -> Option<PermanentType> {
    PermanentType::ALL
        .into_iter()
        .find(|kind| program_value == &program(*kind, program_value.kind))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    pub(crate) fn count_program_decoding_checks_region_owner_filter_and_consumer() {
        let original = program(PermanentType::Creature, ProgramKind::TriggerResolution);
        assert_eq!(decode(&original), Some(PermanentType::Creature));
        for index in 0..original.operations.len() {
            let mut mutant = original.clone();
            mutant.operations.remove(index);
            assert_eq!(decode(&mutant), None);
        }
    }
}
