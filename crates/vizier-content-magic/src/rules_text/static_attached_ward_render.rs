use crate::{
    AbilityDefinition, AbilitySource, DefinitionCatalog, StaticContribution, StaticObjectRelation,
    StaticOperation,
};

use super::super::token::{RulesTextErrorKind, RulesTextToken};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    contribution: Option<&StaticContribution>,
    operations: &[StaticOperation],
) -> Result<Option<Vec<RulesTextToken>>, RulesTextErrorKind> {
    let Some(contribution) = contribution else {
        return Ok(None);
    };
    if contribution.condition.is_some()
        || contribution.selector.object_relation != StaticObjectRelation::AttachedToSource
    {
        return Ok(None);
    }
    let [
        StaticOperation::GrantAbility {
            ordinal,
            independent: false,
            only_if_no_rampage: false,
        },
    ] = operations
    else {
        return Ok(None);
    };
    let granted_id = catalog.ability_on_owner(ability.owner, *ordinal).ok_or(
        RulesTextErrorKind::InvalidProgramShape("attached ward ability ordinal"),
    )?;
    let granted = catalog
        .ability(granted_id)
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "attached ward ability",
        ))?;
    if catalog
        .registries
        .mechanics
        .id_for("ward.counter_unless_paid")
        != Some(granted.mechanic)
    {
        return Ok(None);
    }
    let mut ward = super::super::ward_render::render(catalog, face, granted)?;
    let Some(RulesTextToken::Text(ward_text)) = ward.first_mut() else {
        return Ok(None);
    };
    if ward_text != "Ward " {
        return Ok(None);
    }
    "ward ".clone_into(ward_text);
    let (mut subject, _) = super::static_subject(catalog, Some(&contribution.selector), true)?;
    subject.push(RulesTextToken::Text(" has ".to_owned()));
    subject.extend(ward);
    subject.push(RulesTextToken::Text(".".to_owned()));
    Ok(Some(subject))
}
