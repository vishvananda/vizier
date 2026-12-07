use crate::{
    BasicLandType, CardTypeChangeMode, DefinitionCatalog, PermanentType, StaticObjectRelation,
    StaticOperation, StaticSelectorDefinition,
};

use super::super::fragments::TokenBuilder;
use super::super::static_render::static_subject;
use super::super::token::{RulesTextErrorKind, RulesTextToken, TermCase};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    selector: &StaticSelectorDefinition,
    operations: &[StaticOperation],
) -> Result<Option<Vec<RulesTextToken>>, RulesTextErrorKind> {
    let [
        StaticOperation::ChangeSelectedCardTypes {
            card_types: [Some(PermanentType::Land), None, None, None],
            subtype: Some(subtype),
            type_change: CardTypeChangeMode::Replace,
        },
        StaticOperation::SetColorSet(0),
    ] = operations
    else {
        return Ok(None);
    };
    if selector.object_relation != StaticObjectRelation::AttachedToSource
        || !BasicLandType::ALL
            .into_iter()
            .any(|land_type| land_type.oracle_name() == *subtype)
    {
        return Ok(None);
    }
    let subtype = catalog.registries.subtypes.id_for(subtype).ok_or(
        RulesTextErrorKind::InvalidProgramShape("attached basic land subtype registry"),
    )?;
    let (subject, _) = static_subject(catalog, Some(selector), true)?;
    let mut output = TokenBuilder::default();
    output.extend(subject);
    output.text(" is a colorless ");
    output.token(RulesTextToken::Subtype(subtype, TermCase::Canonical));
    output.text(" land.");
    Ok(Some(output.finish()))
}
