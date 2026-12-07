use super::{
    BasicLandType, DefinitionCatalog, RulesTextErrorKind, RulesTextToken, StaticObjectRelation,
    StaticSelectorDefinition, TermCase, TokenBuilder, static_subject,
};

pub(super) fn render_basic_land_type(
    catalog: &DefinitionCatalog,
    selector: Option<&StaticSelectorDefinition>,
    land_type: BasicLandType,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let selector = selector.ok_or(RulesTextErrorKind::InvalidProgramShape(
        "basic-land-type selector",
    ))?;
    let subtype = catalog
        .registries
        .subtypes
        .id_for(land_type.oracle_name())
        .ok_or(RulesTextErrorKind::MissingSemanticToken(
            super::super::SemanticTokenKind::Subtype,
        ))?;
    let mut output = TokenBuilder::default();
    if selector.object_relation != StaticObjectRelation::AttachedToSource
        && selector.subtypes.len() == 1
    {
        output.text("All ");
        output.token(RulesTextToken::Subtype(
            selector.subtypes[0],
            TermCase::Canonical,
        ));
        output.text("s are ");
    } else {
        let (subject, _) = static_subject(catalog, Some(selector), true)?;
        output.extend(subject);
        output.text(match land_type {
            BasicLandType::Island => " is an ",
            BasicLandType::Plains
            | BasicLandType::Swamp
            | BasicLandType::Mountain
            | BasicLandType::Forest => " is a ",
        });
    }
    output.token(RulesTextToken::Subtype(subtype, TermCase::Canonical));
    output.text(".");
    Ok(output.finish())
}

pub(super) fn render_nonbasic(
    catalog: &DefinitionCatalog,
    land_type: BasicLandType,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let subtype = catalog
        .registries
        .subtypes
        .id_for(land_type.oracle_name())
        .ok_or(RulesTextErrorKind::MissingSemanticToken(
            super::super::SemanticTokenKind::Subtype,
        ))?;
    let mut output = TokenBuilder::default();
    output.text("Nonbasic lands are ");
    output.token(RulesTextToken::Subtype(subtype, TermCase::Canonical));
    if land_type != BasicLandType::Plains {
        output.text("s");
    }
    output.text(".");
    Ok(output.finish())
}
