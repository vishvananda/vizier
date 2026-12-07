use super::{ActionKind, ProgramKind};

pub(super) fn attach_source_action_is_available_during_trigger_resolution() {
    let contract = ActionKind::AttachSourceToTarget.contract();
    assert!(
        contract
            .allowed_program_kinds
            .contains(&ProgramKind::TriggerResolution)
    );
}
