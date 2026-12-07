use super::{
    ActionKind, MAXIMUM_BOUNDED_ITEMS, Operation, Program, ProgramKind, SelectorKind, ValueType,
};
use crate::ResourceSequenceKind;

impl Program {
    /// Decode a complete resource sequence over all players in turn order.
    #[must_use]
    pub fn all_players_resource_sequence(&self) -> Option<ResourceSequenceKind<i64>> {
        let [controller] = self.parameters.as_slice() else {
            return None;
        };
        if self.kind != ProgramKind::Resolution
            || controller.value_type != ValueType::Player
            || !self.captures.is_empty()
        {
            return None;
        }
        let [
            Operation::Select {
                out: players,
                selector: SelectorKind::PlayersInTurnOrder,
                inputs: selector_inputs,
                maximum: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::ConstInt {
                out: mode,
                value: mode_value,
            },
            Operation::ConstInt {
                out: parameter,
                value: parameter_value,
            },
            Operation::ApplyAction {
                kind: ActionKind::EachPlayerResourceSequence,
                inputs,
                continuation_slot: Some(0),
                item_bound: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Return,
        ] = self.operations.as_slice()
        else {
            return None;
        };
        if !selector_inputs.is_empty()
            || inputs.as_slice() != [*players, *mode, *parameter, *controller]
        {
            return None;
        }
        ResourceSequenceKind::from_operands(*mode_value, *parameter_value)
    }
}
