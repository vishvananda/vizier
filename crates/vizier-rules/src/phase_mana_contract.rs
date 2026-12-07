//! Phase-lived mana uses the ordinary resource proposal contract.
use crate::{ActionContract, ActionKind, ProgramKind};
pub(crate) const fn contract() -> ActionContract {
    ActionContract {
        allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
        ..ActionKind::AddResource.contract()
    }
}
