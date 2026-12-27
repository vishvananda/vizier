//! Craft operates on the paid source incarnation and public exiled materials.
use crate::{
    ActionContract, ActionKind, ActionSuspension, ActionVisibility, Capability, ProgramKind,
    ValueType,
};

pub(crate) const fn contract(kind: ActionKind) -> ActionContract {
    let (inputs, capabilities): (&[ValueType], &[Capability]) = match kind {
        ActionKind::ReturnCraftedSource => (&[ValueType::Object], &[Capability::ZoneMoveProposal]),
        _ => unreachable!(),
    };
    ActionContract {
        inputs,
        required_capabilities: capabilities,
        allowed_program_kinds: &[ProgramKind::TriggerResolution],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::Never,
        base_work: 2,
        per_item_work: 1,
    }
}

/// Operands: the card, the entry controller and whether it enters tapped. An
/// optional fourth operand names the object or player it enters attached to.
pub(crate) const fn transformed_return() -> ActionContract {
    ActionContract {
        inputs: &[ValueType::Target, ValueType::Player, ValueType::Bool],
        required_capabilities: &[Capability::ZoneMoveProposal],
        allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::Never,
        base_work: 2,
        per_item_work: 1,
    }
}
