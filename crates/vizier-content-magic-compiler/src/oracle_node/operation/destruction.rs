use super::{ir, players};
pub(in crate::oracle_node) fn destruction_replacement_fact(
    operation: &ir::Operation,
) -> Option<super::super::bindings::DestructionReplacementFact> {
    use super::super::bindings::DestructionReplacementFact as Fact;
    if matches!(
        operation,
        ir::Operation::ModifyEvent {
            change: ir::EventChange::Cancel
        }
    ) {
        Some(Fact::Cancel)
    } else if let ir::Operation::Keyword { actor, action } = operation {
        if players::is_controller(actor) {
            super::super::keyword_action::destruction_replacement_fact(action)
        } else {
            None
        }
    } else {
        None
    }
}
