use super::fragments::{TokenBuilder, indefinite_article_for_text, object_subject};
use super::{RulesTextErrorKind, RulesTextToken};
use crate::inspected_top_placement::{self, Fallback};
use crate::{AbilityDefinition, AbilitySource, DefinitionCatalog, PermanentType};

pub(super) fn append_offer(
    output: &mut TokenBuilder,
    card_type: PermanentType,
    tapped: bool,
    starts_sentence: bool,
) {
    let look = if starts_sentence { "Look" } else { "look" };
    let noun = card_type.oracle_name().to_ascii_lowercase();
    let article = indefinite_article_for_text(&noun);
    let status = if tapped { " tapped" } else { "" };
    output.text(format!(
        "{look} at the top card of your library. If it's {article}{noun} card, you may put it onto the battlefield{status}."
    ));
}

pub(super) fn source_attack(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid =
        RulesTextErrorKind::InvalidProgramShape("source attacks and inspects the top card");
    if !super::trigger_contract_render::is_unqualified_source_attack(ability) {
        return Err(invalid);
    }
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id));
    let Some((card_type, tapped, Fallback::Keep)) =
        program.and_then(inspected_top_placement::decode)
    else {
        return Err(invalid);
    };
    if program.is_none_or(|program| program.kind != vizier_rules::ProgramKind::TriggerResolution) {
        return Err(invalid);
    }
    let mut output = TokenBuilder::default();
    output.text("Whenever ");
    if catalog
        .registries
        .subtypes
        .id_for("Vehicle")
        .is_some_and(|vehicle| face.type_line.subtypes.contains(&vehicle))
    {
        output.text("this Vehicle");
    } else {
        output.extend(object_subject(catalog, face, false));
    }
    output.text(" attacks, ");
    append_offer(&mut output, card_type, tapped, false);
    Ok(output.finish())
}
