//! Attached creation with an optional reflexive definition ordinal.
use crate::{
    ActionContract, ActionKind, ActionSuspension, ActionVisibility, Capability, ProgramKind,
    ValueType,
};

pub(crate) const fn contract(kind: ActionKind) -> ActionContract {
    let (inputs, programs): (&'static [ValueType], &'static [ProgramKind]) = match kind {
        ActionKind::ReflexiveAttachedCreation => (
            &[
                ValueType::Target,
                ValueType::Definition,
                ValueType::Player,
                ValueType::Int,
            ],
            &[ProgramKind::Resolution],
        ),
        _ => (
            &[ValueType::Target, ValueType::Definition, ValueType::Player],
            &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
        ),
    };
    ActionContract {
        inputs,
        required_capabilities: &[Capability::CreateTokenProposal],
        allowed_program_kinds: programs,
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::Never,
        base_work: 4,
        per_item_work: 1,
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    pub(crate) fn attached_creation_keeps_its_operands_and_reflexive_creation_adds_an_ordinal() {
        let ordinary = ActionKind::TokenCreationAttached.contract();
        let reflexive = ActionKind::ReflexiveAttachedCreation.contract();
        assert_eq!(ordinary.inputs, &reflexive.inputs[..3]);
        assert_eq!(reflexive.inputs[3], ValueType::Int);
        assert_eq!(
            ordinary.required_capabilities,
            reflexive.required_capabilities
        );
        assert_eq!(reflexive.allowed_program_kinds, [ProgramKind::Resolution]);
        assert_eq!(ActionKind::TokenCreationAttached.tag(), 156);
        assert_eq!(ActionKind::ReflexiveAttachedCreation.tag(), 242);
    }
}
