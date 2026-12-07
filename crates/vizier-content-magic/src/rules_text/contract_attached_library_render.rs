use vizier_rules::{
    ActionKind, Operation, ProgramKind, ProposalKind, QueryKind, RegionKind, ValueType,
};

use crate::{AbilityDefinition, AbilityKind, AbilitySource, DefinitionCatalog, RulesTextToken};

use super::{ProgramDecoder, RulesTextErrorKind, TokenBuilder, ability_activation_prefix};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    decoder: &ProgramDecoder<'_>,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let [attached] = decoder.program.parameters.as_slice() else {
        return invalid();
    };
    let [
        Operation::Query {
            out: owner,
            kind: QueryKind::Owner,
            inputs: owner_inputs,
        },
        Operation::ResolveRegion {
            out: library,
            kind: RegionKind::Library,
            owner: Some(library_owner),
        },
        Operation::ProposeEvent {
            kind: ProposalKind::ZoneMove,
            inputs: move_inputs,
        },
        Operation::ApplyAction {
            kind: ActionKind::ShuffleLibrary,
            inputs: shuffle_inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ] = decoder.program.operations.as_slice()
    else {
        return invalid();
    };
    if ability.kind != AbilityKind::Activated
        || ability.activation.is_none()
        || !ability.targets.is_empty()
        || decoder.program.kind != ProgramKind::Resolution
        || !ability
            .traits
            .contains(&crate::AbilityTrait::UsesAttachedObject)
        || attached.value_type != ValueType::Target
        || owner.value_type != ValueType::Player
        || library.value_type != ValueType::Region
        || owner_inputs.as_slice() != [*attached]
        || library_owner != owner
        || move_inputs.as_slice() != [*attached, *library, *owner]
        || shuffle_inputs.as_slice() != [*owner]
    {
        return invalid();
    }
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.text("Shuffle enchanted creature into its owner's library.");
    Ok(output.finish())
}

fn invalid<T>() -> Result<T, RulesTextErrorKind> {
    Err(RulesTextErrorKind::InvalidProgramShape(
        "attached creature owner-library shuffle",
    ))
}
