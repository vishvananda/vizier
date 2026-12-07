use super::fragments::{TokenBuilder, ability_activation_prefix, activation_suffix};
use super::token::{RulesTextErrorKind, RulesTextToken, TermCase};
use crate::{
    AbilityDefinition, AbilitySource, DefinitionCatalog, GrantedKeyword, StaticOperation,
    decode_static_operation,
};
use vizier_rules::{DurationKind, ObjectRelationKind, Operation, ProgramKind};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid =
        || RulesTextErrorKind::InvalidProgramShape("attached creature type keyword grant");
    let activation = ability.activation.as_ref().ok_or_else(invalid)?;
    if !ability.targets.is_empty() {
        return Err(invalid());
    }
    let resolution = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    let Some(Operation::ForEach { operations, .. }) = resolution.operations.get(2) else {
        return Err(invalid());
    };
    let Some(Operation::ConstInt { value, .. }) = operations.get(1) else {
        return Err(invalid());
    };
    let keyword = GrantedKeyword::from_runtime_tag(*value).ok_or_else(invalid)?;
    if *resolution
        != crate::attached_type_grant::resolution(
            keyword,
            ObjectRelationKind::SharesCreatureType,
            &DurationKind::UntilEndOfTurn,
            ProgramKind::Resolution,
        )
    {
        return Err(invalid());
    }
    let [contribution] = ability.programs.continuous.as_slice() else {
        return Err(invalid());
    };
    if decode_static_operation(catalog.program(*contribution).ok_or_else(invalid)?)
        != Ok(StaticOperation::GrantCapturedKeyword {
            target_capture: 0,
            keyword_capture: 1,
        })
    {
        return Err(invalid());
    }
    let keyword = catalog
        .registries
        .keywords
        .id_for(keyword.oracle_name())
        .ok_or_else(invalid)?;
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.text("Enchanted creature and other creatures that share a creature type with it gain ");
    output.token(RulesTextToken::Keyword(keyword, TermCase::Lowercase));
    output.text(" until end of turn.");
    output.extend(activation_suffix(catalog, face, activation));
    Ok(output.finish())
}
