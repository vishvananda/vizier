//! Plot special actions and effect-created plotted cards share typed actions.
use crate::{
    ActionContract, ActionKind, ActionSuspension, ActionVisibility, Capability, ProgramKind,
    ValueType,
};
pub(crate) const fn contract(kind: ActionKind) -> ActionContract {
    ActionContract {
        inputs: match kind {
            ActionKind::PlotCard => &[ValueType::Target, ValueType::Player],
            ActionKind::PlotLibraryTop => &[ValueType::Player, ValueType::Int],
            _ => unreachable!(),
        },
        required_capabilities: match kind {
            ActionKind::PlotLibraryTop => {
                &[Capability::ZoneMoveProposal, Capability::PlayerDecision]
            }
            _ => &[Capability::ZoneMoveProposal],
        },
        allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
        visibility: ActionVisibility::RulesAuthority,
        suspension: match kind {
            ActionKind::PlotLibraryTop => ActionSuspension::TypedContinuation,
            _ => ActionSuspension::Never,
        },
        base_work: 2,
        per_item_work: 1,
    }
}
