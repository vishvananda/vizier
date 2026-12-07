//! Counted mana is rendered from the same typed count query used at activation.
use super::super::decode_support::decode_mana_kind;
use super::super::fragments::{TokenBuilder, ability_activation_prefix, activation_suffix};
use super::super::token::{RulesTextErrorKind, RulesTextToken};
use crate::{
    AbilityDefinition, AbilityKind, AbilitySource, CharacteristicCount, DefinitionCatalog,
    ManaSymbol,
};
use vizier_rules::{ActionKind, Operation, ProgramKind, QueryKind, ValueType};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("artifact-count mana");
    let activation = ability
        .activation
        .as_ref()
        .filter(|a| a.is_mana_ability)
        .ok_or_else(invalid)?;
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    let [player, source] = program.parameters.as_slice() else {
        return Err(invalid());
    };
    let [
        Operation::ConstInt {
            out: selector,
            value: selector_tag,
        },
        Operation::Query {
            out: count,
            kind: QueryKind::ObjectCharacteristicCount,
            inputs: count_inputs,
        },
        Operation::ConstInt {
            out: resource,
            value: resource_tag,
        },
        Operation::ApplyAction {
            kind: ActionKind::AddResource,
            inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(invalid());
    };
    if ability.kind != AbilityKind::Activated
        || program.kind != ProgramKind::ActivatedCost
        || !program.captures.is_empty()
        || player.value_type != ValueType::Player
        || source.value_type != ValueType::Object
        || [selector, count, resource]
            .into_iter()
            .any(|r| r.value_type != ValueType::Int)
        || *selector_tag != CharacteristicCount::SourceControllerArtifacts.runtime_tag()
        || count_inputs.as_slice() != [*source, *selector]
        || inputs.as_slice() != [*player, *resource, *count]
    {
        return Err(invalid());
    }
    let kind = decode_mana_kind(*resource_tag)?;
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.text("Add ");
    output.token(RulesTextToken::ManaSymbol(ManaSymbol::Kind(kind)));
    output.text(" for each artifact you control.");
    output.extend(activation_suffix(catalog, face, activation));
    Ok(output.finish())
}
