use super::{CommandRejection, EngineFault, MagicCommandMeta, MagicOutcome};

pub(in crate::game) fn same_transaction(left: MagicCommandMeta, right: MagicCommandMeta) -> bool {
    left.match_id == right.match_id
        && left.command_id == right.command_id
        && left.actor == right.actor
        && left.player == right.player
        && left.base_revision == right.base_revision
        && left.origin == right.origin
}

pub(in crate::game) const fn rejected(error: CommandRejection) -> MagicOutcome {
    MagicOutcome::Rejected(error)
}

#[track_caller]
pub(in crate::game) fn faulted(error: EngineFault) -> MagicOutcome {
    // Free unless a diagnostic run armed the recorder.
    crate::game::analysis::fault_capture::note_conversion(std::panic::Location::caller());
    MagicOutcome::Faulted(error)
}
