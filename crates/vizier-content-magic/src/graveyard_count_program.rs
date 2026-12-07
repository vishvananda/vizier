//! Typed count expressions reuse the shared region selection and aggregation IR.
use crate::{CounterKind, PermanentType};
use vizier_rules::{
    ActionKind, Capability, Operation, Program, ProgramKind, ProposalKind, QueryKind, RegionKind,
    Register, SelectorKind, ValueType,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Damage,
    Entry(CounterKind),
}

/// Count at evaluation time, using the ability controller rather than a target's controller.
#[must_use]
pub fn program(card_type: PermanentType, outcome: Outcome, kind: ProgramKind) -> Program {
    let controller = Register::new(0, ValueType::Player);
    let subject = Register::new(1, ValueType::Target);
    let graveyard = Register::new(2, ValueType::Region);
    let mask = Register::new(3, ValueType::Int);
    let cards = Register::new(4, ValueType::ObjectSet);
    let count = Register::new(5, ValueType::Int);
    let counter = Register::new(6, ValueType::Int);
    let mut parameters = vec![controller];
    let mut capabilities = [Capability::RegionQuery, Capability::CandidateSelection]
        .into_iter()
        .collect::<std::collections::BTreeSet<_>>();
    let mut operations = Vec::new();
    if outcome == Outcome::Damage {
        parameters.push(subject);
        capabilities.insert(Capability::TargetValidation);
        operations.push(Operation::ValidateTarget {
            target: subject,
            target_spec: 1,
        });
    } else if matches!(outcome, Outcome::Entry(_)) {
        parameters.push(subject);
    }
    operations.extend([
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
    ]);
    match outcome {
        Outcome::Damage => {
            capabilities.insert(Capability::DamageProposal);
            operations.push(Operation::ProposeEvent {
                kind: ProposalKind::Damage,
                inputs: vec![subject, count],
            });
        }
        Outcome::Entry(counter_kind) => {
            capabilities.insert(Capability::CoreAction(ActionKind::PutEntryCounters));
            operations.extend([
                Operation::ConstInt {
                    out: counter,
                    value: counter_kind.runtime_tag(),
                },
                Operation::ApplyAction {
                    kind: ActionKind::PutEntryCounters,
                    inputs: vec![subject, counter, count],
                    continuation_slot: None,
                    item_bound: 1,
                },
            ]);
        }
    }
    operations.push(Operation::Return);
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind,
        parameters,
        captures: vec![],
        required_capabilities: capabilities,
        operations,
    }
}

/// Strict reconstruction checks every operand and the count's consuming operation.
#[must_use]
pub fn decode(program_value: &Program, outcome: Outcome) -> Option<PermanentType> {
    PermanentType::ALL
        .into_iter()
        .find(|kind| program_value == &program(*kind, outcome, program_value.kind))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    pub(crate) fn count_program_decoding_checks_region_owner_filter_and_consumer() {
        for outcome in [Outcome::Damage, Outcome::Entry(CounterKind::PlusOnePlusOne)] {
            let kind = if matches!(outcome, Outcome::Entry(_)) {
                ProgramKind::Replacement
            } else {
                ProgramKind::TriggerResolution
            };
            let original = program(PermanentType::Creature, outcome, kind);
            assert_eq!(decode(&original, outcome), Some(PermanentType::Creature));
            for index in 0..original.operations.len() {
                let mut mutant = original.clone();
                mutant.operations.remove(index);
                assert_eq!(decode(&mutant, outcome), None);
            }
        }
    }
}
