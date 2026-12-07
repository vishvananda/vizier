//! Damage to the upkeep player using counters on the source Aura.

use std::collections::BTreeSet;
use vizier_rules::{
    CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind, ProposalKind,
    Register, ValueType,
};

pub(super) fn program(counter: crate::CounterKind, targeted: bool) -> Program {
    let recipient = Register::new(
        0,
        if targeted {
            ValueType::Target
        } else {
            ValueType::Player
        },
    );
    let counter_kind = Register::new(1, ValueType::Int);
    let amount = Register::new(2, ValueType::Int);
    let mut capabilities = BTreeSet::from([Capability::StateQuery, Capability::DamageProposal]);
    let mut operations = Vec::new();
    if targeted {
        capabilities.insert(Capability::TargetValidation);
        operations.push(Operation::ValidateTarget {
            target: recipient,
            target_spec: 1,
        });
    }
    operations.extend(crate::compiler_mana::source_counter_amount(
        counter,
        counter_kind,
        amount,
        None,
    ));
    operations.extend([
        Operation::ProposeEvent {
            kind: ProposalKind::Damage,
            inputs: vec![recipient, amount],
        },
        Operation::Return,
    ]);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![recipient],
        captures: Vec::new(),
        required_capabilities: capabilities,
        operations,
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::program;
    use crate::CounterKind;
    use vizier_rules::{Operation, ProposalKind, QueryKind, ValueType};

    pub(crate) fn source_counter_damage_targets_the_attached_controller_upkeep_player() {
        let program = program(CounterKind::Infection, false);
        assert_eq!(
            program
                .parameters
                .iter()
                .map(|parameter| parameter.value_type)
                .collect::<Vec<_>>(),
            [ValueType::Player]
        );
        assert!(matches!(
            program.operations.as_slice(),
            [
                Operation::ConstInt { value, .. },
                Operation::Query {
                    kind: QueryKind::ResolvingSourceCounterCount,
                    inputs,
                    ..
                },
                Operation::ProposeEvent {
                    kind: ProposalKind::Damage,
                    inputs: damage_inputs,
                },
                Operation::Return,
            ] if *value == CounterKind::Infection.runtime_tag()
                && inputs.len() == 1
                && damage_inputs[0] == program.parameters[0]
        ));
    }
}
