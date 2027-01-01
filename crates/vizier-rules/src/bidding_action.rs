//! An ordered auction leaves two typed receipts in its caller.
use crate::{
    ActionContract, ActionSuspension, ActionVisibility, Capability, CaptureKind, CaptureSpec,
    ProgramKind, ValueType,
};

pub const WINNING_BIDDER_CAPTURE: u16 = 65_410;
pub const WINNING_BID_CAPTURE: u16 = 65_411;

pub(crate) const fn contract() -> ActionContract {
    ActionContract {
        // The opening player and whether their opening zero is automatic.
        inputs: &[ValueType::Player, ValueType::Bool],
        required_capabilities: &[Capability::PlayerDecision],
        allowed_program_kinds: &[ProgramKind::Resolution],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::TypedContinuationWithCaptures(&[
            CaptureSpec {
                tag: WINNING_BIDDER_CAPTURE,
                kind: CaptureKind::ChosenValue,
                value_type: ValueType::Player,
            },
            CaptureSpec {
                tag: WINNING_BID_CAPTURE,
                kind: CaptureKind::ChosenValue,
                value_type: ValueType::Int,
            },
        ]),
        base_work: 1,
        per_item_work: 1,
    }
}
