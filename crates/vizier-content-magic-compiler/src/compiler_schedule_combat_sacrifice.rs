use vizier_rules::{Capability, Operation, Program, ProposalKind, ValueType};

pub(super) fn sacrifice_controlled_source_then_damage(amount_value: i64) -> Program {
    let mut program = super::linked_controlled_sacrifice_program();
    let controller = program.parameters[1];
    let amount = crate::compiler_object_set::RegisterAllocator::after(vizier_rules::Register::new(
        super::plan::maximum_register_index(&program),
        ValueType::Unit,
    ))
    .next(ValueType::Int);
    program
        .required_capabilities
        .insert(Capability::DamageProposal);
    assert!(matches!(program.operations.pop(), Some(Operation::Return)));
    program.operations.extend([
        Operation::ConstInt {
            out: amount,
            value: amount_value,
        },
        Operation::ProposeEvent {
            kind: ProposalKind::Damage,
            inputs: vec![controller, amount],
        },
        Operation::Return,
    ]);
    program
}
