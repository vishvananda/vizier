//! Render attributed damage from controlled subtype sets.

use crate::filtered_source_damage::{self, SourceFilter};
use crate::{
    AbilityDefinition, AbilityKind, AbilitySource, AbilityZone, CardTypeId, DefinitionCatalog,
    TargetControllerRelation, TargetOwnerRelation, TargetPredicate, TriggerEventKind,
    TriggerSubject,
};

use super::fragments::{TokenBuilder, indefinite_article_for_text};
use super::token::{RulesTextErrorKind, RulesTextToken};

const INVALID: RulesTextErrorKind =
    RulesTextErrorKind::InvalidProgramShape("damage from controlled battlefield subtypes");

pub(super) fn render(
    catalog: &DefinitionCatalog,
    source: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let creature = catalog
        .registries
        .card_types
        .id_for("Creature")
        .ok_or(INVALID)?;
    let [target] = ability.targets.as_slice() else {
        return Err(INVALID);
    };
    if target.minimum != 1 || target.maximum != 1 || target.maximum_source_counter.is_some() {
        return Err(INVALID);
    }
    let program = super::misc_render::resolution_program(catalog, ability)?;
    let mut output = TokenBuilder::default();
    match filtered_source_damage::decode(program).ok_or(INVALID)? {
        SourceFilter::ControlledCreatureSubtypes { first, second }
            if ability.kind == AbilityKind::Spell
                && target_is_creature_not_controlled(&target.predicate, creature) =>
        {
            output.text(
                "Choose target creature you don't control. Each creature you control that's ",
            );
            output.text(indefinite_article_for_text(&first));
            output.text(first);
            output.text(" or ");
            output.text(indefinite_article_for_text(&second));
            output.text(second);
            output.text(" deals damage equal to its power to that creature.");
        }
        SourceFilter::OtherControlledSubtype { subtype }
            if target.predicate == TargetPredicate::OpponentPermanentTypes(vec![creature])
                && is_source_entry(ability, creature) =>
        {
            output.text("When ");
            output.token(RulesTextToken::CardName(source.name));
            output.text(" enters, each other ");
            output.text(subtype);
            output.text(" you control deals damage equal to its power to target creature an opponent controls.");
        }
        _ => return Err(INVALID),
    }
    Ok(output.finish())
}

fn target_is_creature_not_controlled(predicate: &TargetPredicate, creature: CardTypeId) -> bool {
    matches!(
        predicate,
        TargetPredicate::PermanentCharacteristics {
            required_types,
            required_supertypes,
            required_subtypes,
            required_keywords,
            required_colors,
            excluded_types,
            excluded_colors,
            excluded_supertypes,
            excluded_subtypes,
            excluded_keywords,
            controller: TargetControllerRelation::NotSourceController,
            owner: TargetOwnerRelation::Any,
            nontoken: false,
            attacking: None,
            exclude_source: false,
            comparisons,
        } if required_types.as_slice() == [creature]
            && required_supertypes.is_empty() && required_subtypes.is_empty()
            && required_keywords.is_empty() && required_colors.is_empty()
            && excluded_types.is_empty() && excluded_colors.is_empty()
            && excluded_supertypes.is_empty() && excluded_subtypes.is_empty()
            && excluded_keywords.is_empty() && comparisons.is_empty()
    )
}

fn is_source_entry(ability: &AbilityDefinition, creature: CardTypeId) -> bool {
    ability.kind == AbilityKind::Triggered
        && ability.trigger.as_ref().is_some_and(|trigger| {
            trigger.event == TriggerEventKind::ZoneChange
                && trigger.subject == TriggerSubject::Source
                && trigger.from_zone.is_none()
                && trigger.to_zone == Some(AbilityZone::Battlefield)
                && trigger.intervening_condition.is_none()
                && trigger.condition_program.is_none()
                && matches!(&trigger.object_filter, Some(TargetPredicate::PermanentTypes(values)) if values.as_slice() == [creature])
        })
}
