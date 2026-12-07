use crate::{
    AbilityDefId, AbilityDefinition, DefinitionCatalog, StaticOperation, decode_static_operation,
};

use super::{RulesTextBlock, RulesTextBlockSource, RulesTextErrorKind, RulesTextToken};

const ANIMATION: &str = "continuous.noncreature_artifact_animation";
const SUPPRESSION: &str = "continuous.remove_all_abilities";

pub(super) fn composite_group(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
    candidates: &[AbilityDefId],
) -> Option<Vec<AbilityDefId>> {
    if mechanic_name(catalog, ability) != Some(ANIMATION) {
        return None;
    }
    let companion = candidates.iter().copied().find(|candidate| {
        catalog.ability(*candidate).is_some_and(|definition| {
            definition.owner == ability.owner
                && mechanic_name(catalog, definition) == Some(SUPPRESSION)
        })
    })?;
    Some(vec![ability.id, companion])
}

pub(super) fn render_group(
    catalog: &DefinitionCatalog,
    ability_ids: &[AbilityDefId],
) -> Result<Option<RulesTextBlock>, RulesTextErrorKind> {
    let [animation_id, suppression_id] = ability_ids else {
        return Ok(None);
    };
    let animation = catalog
        .ability(*animation_id)
        .ok_or(RulesTextErrorKind::MissingAbility)?;
    let suppression = catalog
        .ability(*suppression_id)
        .ok_or(RulesTextErrorKind::MissingAbility)?;
    if mechanic_name(catalog, animation) != Some(ANIMATION)
        || mechanic_name(catalog, suppression) != Some(SUPPRESSION)
    {
        return Ok(None);
    }
    let operation = |ability: &AbilityDefinition| {
        ability
            .static_contributions
            .first()
            .and_then(|contribution| catalog.program(contribution.program))
            .and_then(|program| decode_static_operation(program).ok())
    };
    let animation_lingers = matches!(
        operation(animation),
        Some(StaticOperation::AnimateNoncreatureArtifactManaValue {
            continues_until_end_of_turn_after_source_leaves: true,
        })
    );
    let suppression_lingers = matches!(
        operation(suppression),
        Some(StaticOperation::RemoveAllAbilities {
            continues_until_end_of_turn_after_source_leaves: true,
        })
    );
    if animation_lingers != suppression_lingers {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "matching artifact-animation persistence",
        ));
    }
    let mut text = "Each noncreature artifact loses all abilities and becomes an artifact creature with power and toughness each equal to its mana value.".to_owned();
    if animation_lingers {
        text.push_str(
            " If this enchantment leaves the battlefield, this effect continues until end of turn.",
        );
    }
    Ok(Some(RulesTextBlock {
        source: RulesTextBlockSource::AbilityGroup(ability_ids.to_vec()),
        tokens: vec![RulesTextToken::Text(text)],
    }))
}

/// The registered mechanic name an ability was compiled under.
pub(super) fn mechanic_name<'a>(
    catalog: &'a DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Option<&'a str> {
    catalog
        .registries
        .mechanics
        .get(ability.mechanic)
        .map(|entry| entry.external_id.as_str())
}
