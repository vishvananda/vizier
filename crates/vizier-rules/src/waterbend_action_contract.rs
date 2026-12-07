//! A resolution-time waterbend cost with a conditional discard.
use crate::{
    ActionContract, ActionSuspension, ActionVisibility, Capability, ProgramKind, ValueType,
};

pub(crate) const fn contract() -> ActionContract {
    ActionContract {
        inputs: &[ValueType::Player, ValueType::Int, ValueType::Int],
        required_capabilities: &[Capability::PlayerDecision],
        allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::TypedContinuation,
        base_work: 2,
        per_item_work: 1,
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    pub(crate) fn waterbend_action_has_one_stable_tag_and_a_payment_continuation() {
        let kind = crate::ActionKind::WaterbendOrDiscard;
        assert_eq!(kind.tag(), 178);
        assert_eq!(crate::ActionKind::from_tag(178), Some(kind));
        assert_eq!(
            kind.contract().inputs,
            [ValueType::Player, ValueType::Int, ValueType::Int]
        );
        assert_eq!(
            kind.contract().suspension,
            ActionSuspension::TypedContinuation
        );
    }
}
