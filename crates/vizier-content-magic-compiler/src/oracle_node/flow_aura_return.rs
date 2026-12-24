use oracle_ir_grammar::model::ir;

/// Preserve the receipt tested by a branch and lower each branch separately.
pub(in super::super) fn aura_return_fact(
    instruction: &ir::Instruction,
) -> Option<super::super::bindings::AuraReturnFact> {
    let ir::Instruction::If {
        condition,
        then,
        otherwise,
    } = instruction
    else {
        return None;
    };
    Some(super::super::bindings::AuraReturnFact::SelectedBranch {
        selected: super::super::condition::selected_nonempty(condition)?,
        then: super::super::body::aura_return_facts(then)?,
        otherwise: super::super::body::aura_return_facts(otherwise)?,
    })
}
