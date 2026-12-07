//! Valid extra-effect programs must not be silently shortened by a renderer.
pub(crate) fn append_life_change(program: &mut vizier_rules::Program) {
    use vizier_rules::{Capability, Operation, ProposalKind, Register, ValueType};
    let player = if let Some(player) = program
        .parameters
        .iter()
        .copied()
        .find(|r| r.value_type == ValueType::Player)
    {
        player
    } else {
        let player = Register::new(60, ValueType::Player);
        program.parameters.push(player);
        player
    };
    let amount = Register::new(61, ValueType::Int);
    let last = program.operations.len() - 1;
    program.operations.insert(
        last,
        Operation::ConstInt {
            out: amount,
            value: 1,
        },
    );
    program.operations.insert(
        last + 1,
        Operation::ProposeEvent {
            kind: ProposalKind::LifeChange,
            inputs: vec![player, amount],
        },
    );
    program
        .required_capabilities
        .insert(Capability::LifeChangeProposal);
}
