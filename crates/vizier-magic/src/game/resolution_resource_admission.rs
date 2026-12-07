//! The resource modes have distinct continuation owners.

use vizier_content_magic::{AbilityDefinition, AbilityKind, ProgramId};
use vizier_rules::{
    ActionKind, Capability, Program, ProgramInvocations, ResourceSequenceKind, ResourceSequenceMode,
};

pub(super) fn supports_invocation(
    definition: &AbilityDefinition,
    id: ProgramId,
    program: &Program,
    invocations: &ProgramInvocations,
) -> bool {
    if !program
        .required_capabilities
        .contains(&Capability::CoreAction(
            ActionKind::EachPlayerResourceSequence,
        ))
    {
        return true;
    }
    let shared = super::super::supports_invocation(definition, program);
    let whole_spell = super::whole::supports_context(definition, id, program, invocations)
        && definition.kind == AbilityKind::Spell
        && definition.resolution_sacrifice.is_none();
    invocations
        .actions
        .iter()
        .filter(|action| action.kind == ActionKind::EachPlayerResourceSequence)
        .all(
            |action| match super::super::requirements::resource_mode(action) {
                Some(ResourceSequenceMode::CoordinatedTapAndLandDestruction) => shared,
                Some(
                    ResourceSequenceMode::FractionalLoss
                    | ResourceSequenceMode::OptionalDiscardThenDamage
                    | ResourceSequenceMode::EachPlayerMayPutPermanentFromHand,
                ) => whole_spell,
                Some(ResourceSequenceMode::OptionalTopCardAnte) => {
                    whole_spell
                        && definition.programs.resolution == Some(id)
                        && matches!(
                            program.all_players_resource_sequence(),
                            Some(ResourceSequenceKind::OptionalTopCardAnte { .. })
                        )
                }
                None => false,
            },
        )
}
