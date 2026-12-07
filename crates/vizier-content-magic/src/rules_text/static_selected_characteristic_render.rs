use crate::{
    AbilitySource, CardTypeChangeMode, DefinitionCatalog, ManaColor, PermanentType,
    StaticControllerScope, StaticObjectRelation, StaticOperation, StaticSelectorDefinition,
    Supertype,
};

use super::super::fragments::{TokenBuilder, object_subject};
use super::super::static_render::static_subject;
use super::super::token::{RulesTextToken, TermCase};

#[path = "static_selected_added_creature_render.rs"]
mod added_creature;
#[path = "static_selected_aura_animation_render.rs"]
pub(in crate::rules_text) mod animation;
#[path = "static_selected_attached_land_render.rs"]
mod attached_land;
#[cfg(test)]
#[path = "static_selected_attached_land_creature_render.rs"]
pub(crate) mod attached_land_creature;
#[path = "static_selected_aura_characteristic_render.rs"]
pub(crate) mod aura;
#[path = "static_selected_aura_subtype_render.rs"]
pub(crate) mod aura_subtype;
#[path = "static_selected_type_replacement_render.rs"]
mod type_replacement;

#[cfg(test)]
pub(super) fn assert_aura_animation_contract() {
    animation::tests::assert_land_animation_text_keeps_colors_stats_keywords_and_land_type();
}

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    selector: &StaticSelectorDefinition,
    operations: &[StaticOperation],
) -> Option<Vec<RulesTextToken>> {
    if let Some(rendered) = super::fealty_render::render(catalog, selector, operations) {
        return Some(rendered);
    }
    if let Some(rendered) = attached_land::render(catalog, selector, operations) {
        return Some(rendered);
    }
    if let Some(tokens) = super::land_aura::render(catalog, selector, operations) {
        return Some(tokens);
    }
    if let Some(rendered) = aura_subtype::render(catalog, selector, operations) {
        return Some(rendered);
    }
    if let [
        StaticOperation::ChangeSelectedCardTypes {
            card_types,
            subtype: Some(subtype),
            type_change,
        },
    ] = operations
        && selector.object_relation == StaticObjectRelation::AttachedToSource
    {
        let mut output = TokenBuilder::default();
        output.extend(static_subject(catalog, Some(selector), true).ok()?.0);
        output.text(" is ");
        let subtype_id = catalog.registries.subtypes.id_for(subtype)?;
        match (type_change, card_types) {
            (
                CardTypeChangeMode::Replace,
                [
                    Some(PermanentType::Artifact),
                    Some(PermanentType::Creature),
                    None,
                    None,
                ],
            ) => {
                output.text("an ");
                output.token(RulesTextToken::Subtype(subtype_id, TermCase::Canonical));
                output.text(" ");
                for (index, permanent_type) in [PermanentType::Artifact, PermanentType::Creature]
                    .into_iter()
                    .enumerate()
                {
                    if index > 0 {
                        output.text(" ");
                    }
                    let card_type = catalog
                        .registries
                        .card_types
                        .id_for(permanent_type.oracle_name())?;
                    output.token(RulesTextToken::CardType(card_type, TermCase::Lowercase));
                }
                output.text(".");
            }
            (
                CardTypeChangeMode::RetainExisting,
                [Some(PermanentType::Creature) | None, None, None, None],
            ) => {
                output.text(if subtype.starts_with(['A', 'E', 'I', 'O', 'U']) {
                    "an "
                } else {
                    "a "
                });
                output.token(RulesTextToken::Subtype(subtype_id, TermCase::Canonical));
                output.text(" in addition to its other types.");
            }
            _ => return None,
        }
        return Some(output.finish());
    }
    if let Some(rendered) = type_replacement::render(catalog, selector, operations) {
        return Some(rendered);
    }
    if let Some(rendered) = added_creature::render(catalog, selector, operations) {
        return Some(rendered);
    }
    if let Some(rendered) = aura::render(catalog, selector, operations) {
        return Some(rendered);
    }
    if let Some(land) = catalog.registries.card_types.id_for("Land")
        && selector.permanent_types == [land]
        && selector.object_relation == StaticObjectRelation::Any
        && selector.controller == StaticControllerScope::Any
        && operations == [StaticOperation::RemoveSelectedSupertype(Supertype::Snow)]
    {
        return Some(text("All lands are no longer snow."));
    }
    if operations == [StaticOperation::SetColorSet(0)]
        && simple_selector(selector, StaticObjectRelation::Any)
    {
        return Some(text("All permanents are colorless."));
    }
    if let [StaticOperation::AddColorSet(mask)] = operations
        && selector.object_relation == StaticObjectRelation::AttachedToSource
        && let Some(color) = ManaColor::from_runtime_bit(*mask)
    {
        let mut output = TokenBuilder::default();
        output.extend(static_subject(catalog, Some(selector), true).ok()?.0);
        output.text(" is ");
        output.token(RulesTextToken::Color(color, TermCase::Lowercase));
        output.text(" in addition to its other colors.");
        return Some(output.finish());
    }
    if operations == [StaticOperation::AddSourceChosenColor]
        && simple_selector(selector, StaticObjectRelation::Any)
    {
        return Some(text(
            "All cards that aren't on the battlefield, spells, and permanents are the chosen color in addition to their other colors.",
        ));
    }
    if operations == [StaticOperation::SetColorSet(0b1_1111)]
        && simple_selector(selector, StaticObjectRelation::Source)
    {
        let mut output = TokenBuilder::default();
        output.token(RulesTextToken::CardName(face.card_name));
        output.text(" is all colors.");
        return Some(output.finish());
    }
    if operations == [StaticOperation::GrantActivatedAbilitiesFromLandCardsInGraveyards]
        && simple_selector(selector, StaticObjectRelation::Source)
    {
        let mut output = TokenBuilder::default();
        output.text("As long as ");
        output.extend(object_subject(catalog, face, false));
        output.text(" is on the battlefield, it has all activated abilities of all land cards in all graveyards.");
        return Some(output.finish());
    }
    None
}

fn text(value: &str) -> Vec<RulesTextToken> {
    let mut output = TokenBuilder::default();
    output.text(value);
    output.finish()
}

fn simple_selector(selector: &StaticSelectorDefinition, relation: StaticObjectRelation) -> bool {
    selector.permanent_types.is_empty()
        && selector.excluded_permanent_types.is_empty()
        && selector.subtypes.is_empty()
        && selector.supertype.is_none()
        && selector.color.is_none()
        && !selector.color_negated
        && selector.controller == StaticControllerScope::Any
        && selector.tapped.is_none()
        && selector.source_tapped.is_none()
        && !selector.attacking
        && !selector.blocking
        && selector.object_relation == relation
}
