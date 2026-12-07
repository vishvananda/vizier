use vizier_content_magic::{AbilityDefinition, AbilityKind, ProgramId};
use vizier_rules::{Program, ProgramInvocations};

pub(super) fn supports(
    definition: &AbilityDefinition,
    id: ProgramId,
    program: &Program,
    invocations: &ProgramInvocations,
) -> bool {
    definition.kind == AbilityKind::Activated
        && definition.programs.resolution == Some(id)
        && definition.resolution_sacrifice.is_none()
        && definition.resolution_object_choice.is_none()
        && definition.resolution_number_choice.is_none()
        && definition.resolution_subgame.is_none()
        && definition.resolution_payment.is_none()
        && supports_program(program, invocations)
}

fn supports_program(program: &Program, invocations: &ProgramInvocations) -> bool {
    !invocations.chooses
        && !invocations.actions_are_isolated
        && invocations.actions.len() == 1
        && program == &vizier_content_magic::attached_owner_hand_return_program(true)
}
