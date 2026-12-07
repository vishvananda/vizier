use vizier_rules::{DurationKind, ValueType};

use crate::{AbilityDefinition, AbilitySource, DefinitionCatalog, StaticOperation};

use super::complex_render;
use super::fragments::{TokenBuilder, ability_activation_prefix, activation_suffix};
use super::token::{RulesTextErrorKind, RulesTextToken, TermCase};

pub(super) fn render_permanent(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let (operation, resolution) = complex_render::continuous_operation(catalog, ability)?;
    let StaticOperation::SetCapturedBasicLandType {
        target_capture,
        land_type_capture,
        until_controller_untap: false,
    } = operation
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "permanent basic-land-type contribution",
        ));
    };
    resolution.require_continuous_effect(&DurationKind::Permanent)?;
    resolution.require_capture(target_capture, ValueType::Target)?;
    let land_type =
        complex_render::basic_land_from_mask(resolution.captured_integer(land_type_capture)?)?;
    let subtype = catalog
        .registries
        .subtypes
        .id_for(land_type.oracle_name())
        .ok_or(super::token::SemanticTokenKind::Subtype)
        .map_err(RulesTextErrorKind::MissingSemanticToken)?;
    let activation = complex_render::activation(ability)?;
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.text("Target land becomes a ");
    output.token(RulesTextToken::Subtype(subtype, TermCase::Canonical));
    output.text(".");
    output.extend(activation_suffix(catalog, face, activation));
    Ok(output.finish())
}
