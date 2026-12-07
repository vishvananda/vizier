//! Decode the two independent linked triggers, rather than an exile duration.
use super::super::fragments::{TokenBuilder, object_subject, target_phrase};
use super::super::token::{RulesTextErrorKind, RulesTextToken};
use crate::{AbilityDefinition, AbilityLinkRole, AbilitySource, DefinitionCatalog};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    mechanic: &str,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let entry = mechanic == "trigger.source_enters_linked_target_exile";
    let program = if entry {
        crate::linked_target_exile_program::entry()
    } else {
        crate::champion_program::leave()
    };
    let role = if entry {
        AbilityLinkRole::Exiler
    } else {
        AbilityLinkRole::LinkedReference
    };
    let other_role = if entry {
        AbilityLinkRole::LinkedReference
    } else {
        AbilityLinkRole::Exiler
    };
    if !crate::source_zone_trigger_contract::valid(
        catalog,
        ability,
        entry,
        &program,
        usize::from(entry),
    ) || ability.resolution_object_choice.is_some()
        || ability.link.is_none_or(|link| link.role != role)
        || catalog
            .linked_ability_with_role(ability.id, other_role)
            .is_none()
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "linked target exile trigger",
        ));
    }
    let mut output = TokenBuilder::default();
    output.text("When ");
    output.extend(object_subject(catalog, face, false));
    if entry {
        output.text(" enters, exile target ");
        output.extend(target_phrase(catalog, &ability.targets[0])?);
        output.text(".");
    } else {
        output.text(" leaves the battlefield, return the exiled card to the battlefield under its owner's control.");
    }
    Ok(output.finish())
}
