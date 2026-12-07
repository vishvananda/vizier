use vizier_content_magic::{
    ColorSet, ManaColor, StaticControllerScope, StaticObjectRelation, StaticSelectorDefinition,
};

pub(super) fn color_matches(color: Option<ManaColor>, negated: bool, current: ColorSet) -> bool {
    color.is_none_or(|color| current.contains(color) != negated)
}

fn nontoken_relation_matches(other: bool, is_source: bool, token: Option<bool>) -> bool {
    (!other || !is_source) && token == Some(false)
}

pub(super) fn is_unrestricted(selector: &StaticSelectorDefinition) -> bool {
    selector.permanent_types.is_empty()
        && selector.excluded_permanent_types.is_empty()
        && selector.subtypes.is_empty()
        && selector.supertype.is_none()
        && selector.color.is_none()
        && !selector.color_negated
        && selector.controller == StaticControllerScope::Any
        && selector.tapped.is_none()
        && selector.source_tapped.is_none()
        && selector.with_counter.is_none()
        && !selector.attacking
        && !selector.blocking
        && selector.object_relation == StaticObjectRelation::Any
}

#[cfg(test)]
#[path = "static_selector_tests.rs"]
pub(crate) mod tests;

use super::{
    CharacteristicError, CharacteristicRules, CurrentCharacteristics, DefinitionCatalog,
    MagicState, ObjectRole, combat_state, derive_before_power_toughness, object_is_attacking,
    static_controller_scope,
};
use crate::state::{RelationEndpoint, RelationKind};
use vizier_core::{ObjectId, PlayerId};

pub(crate) fn static_selector_matches(
    state: &MagicState,
    object: ObjectId,
    source: ObjectId,
    selector: &StaticSelectorDefinition,
    source_controller: PlayerId,
    current: &CurrentCharacteristics,
    enchanted_by_any_aura: bool,
) -> bool {
    let target = state
        .objects()
        .get(object)
        .and_then(|object| match &object.role {
            ObjectRole::Permanent(permanent) => Some(permanent),
            _ => None,
        });
    ((selector.permanent_types.is_empty()
        && (matches!(
            selector.object_relation,
            vizier_content_magic::StaticObjectRelation::Any
                | vizier_content_magic::StaticObjectRelation::Source
                | vizier_content_magic::StaticObjectRelation::AttachedToSource
                | vizier_content_magic::StaticObjectRelation::Nontoken
                | vizier_content_magic::StaticObjectRelation::OtherNontokenThanSource
                | vizier_content_magic::StaticObjectRelation::SpellsCastBySourceController(_)
        ) || !selector.subtypes.is_empty()
            || (selector.object_relation == StaticObjectRelation::OtherThanSource
                && target.is_some())))
        || selector
            .permanent_types
            .iter()
            .any(|card_type| current.type_line.card_types.contains(card_type)))
        && !selector
            .excluded_permanent_types
            .iter()
            .any(|card_type| current.type_line.card_types.contains(card_type))
        && (selector.subtypes.is_empty()
            || selector
                .subtypes
                .iter()
                .any(|subtype| current.type_line.subtypes.contains(subtype)))
        && selector
            .supertype
            .is_none_or(|supertype| current.type_line.supertypes.contains(&supertype))
        && color_matches(
            selector.color,
            selector.color_negated,
            current.colors,
        )
        && static_controller_scope::matches(
            state,
            selector.controller,
            source,
            source_controller,
            current.controller,
        )
        && selector
            .tapped
            .is_none_or(|tapped| target.is_some_and(|target| target.tapped == tapped))
        && selector.source_tapped.is_none_or(|tapped| {
            state.objects().get(source).is_some_and(|source| {
                matches!(&source.role, ObjectRole::Permanent(permanent) if permanent.tapped == tapped)
            })
        })
        && selector.with_counter.is_none_or(|counter| {
            state.objects().get(object).is_some_and(|object| {
                crate::game::countered_creatures::has_counter(object, counter)
            })
        })
        && (!selector.attacking || object_is_attacking(state, object))
        && (!selector.blocking || combat_state::object_is_blocking(state, object))
        && match selector.object_relation {
            vizier_content_magic::StaticObjectRelation::CardsInSourceControllerGraveyard => {
                state.objects().get(object).is_some_and(|target| {
                    matches!(target.role, ObjectRole::ZoneCard)
                        && !target.is_token()
                        && state.objects().get(source).is_some_and(|source| {
                            source.game == target.game
                                && matches!(&source.role, ObjectRole::Permanent(permanent) if !permanent.phased_out)
                        })
                        && state.instances.get(target.game)
                            .and_then(|game| game.regions.get(target.location.region))
                            .is_some_and(|region| {
                                region.kind == crate::state::ZoneKind::Graveyard
                                    && region.scope == crate::state::RegionScope::Player(source_controller)
                            })
                })
            }
            vizier_content_magic::StaticObjectRelation::SpellsCastBySourceController(_) => {
                state.objects().get(object).is_some_and(|object| matches!(object.role, ObjectRole::Spell(_)))
                    && current.controller == Some(source_controller)
                    && selector.spell_grant_filter().is_some()
            }
            vizier_content_magic::StaticObjectRelation::PairedWithSource => {
                state.relations().iter().any(|(_, relation)| {
                    relation.kind == RelationKind::Paired
                        && ((relation.from == RelationEndpoint::Object(source)
                            && (object == source || relation.to == RelationEndpoint::Object(object)))
                            || (relation.to == RelationEndpoint::Object(source)
                            && (object == source || relation.from == RelationEndpoint::Object(object))))
                })
            }
            vizier_content_magic::StaticObjectRelation::Any => true,
            vizier_content_magic::StaticObjectRelation::ChosenCreatureType =>
                super::permanent_condition::chosen_value(state, source, crate::state::CHOSEN_CREATURE_TYPE_DESIGNATION, 0)
                    .is_some_and(|value| matches!(value, crate::state::TypedValue::CreatureType(subtype)
                        if current.type_line.subtypes.contains(subtype))),
            vizier_content_magic::StaticObjectRelation::Source => object == source,
            vizier_content_magic::StaticObjectRelation::OtherThanSource => object != source,
            vizier_content_magic::StaticObjectRelation::Nontoken => {
                target.is_some() && nontoken_relation_matches(false, object == source, state.objects().get(object).map(crate::state::ObjectState::is_token))
            }
            vizier_content_magic::StaticObjectRelation::OtherNontokenThanSource => {
                target.is_some() && nontoken_relation_matches(true, object == source, state.objects().get(object).map(crate::state::ObjectState::is_token))
            }
            vizier_content_magic::StaticObjectRelation::AttachedToSource => {
                state.relations().iter().any(|(_, relation)| {
                    relation.kind == RelationKind::Attachment
                        && relation.from == RelationEndpoint::Object(source)
                        && relation.to == RelationEndpoint::Object(object)
                })
            }
            vizier_content_magic::StaticObjectRelation::EnchantedByAnyAura => enchanted_by_any_aura,
        }
}

pub(crate) fn is_enchanted_by_any_aura(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    object: ObjectId,
) -> Result<bool, CharacteristicError> {
    let Some(aura_subtype) = catalog.registries.subtypes.id_for("Aura") else {
        return Ok(false);
    };
    for (_, relation) in state.relations().iter() {
        if relation.kind != RelationKind::Attachment
            || relation.to != RelationEndpoint::Object(object)
        {
            continue;
        }
        let RelationEndpoint::Object(aura) = relation.from else {
            continue;
        };
        if !matches!(state.objects().get(aura).map(|value| &value.role),
            Some(ObjectRole::Permanent(permanent)) if !permanent.phased_out)
        {
            continue;
        }
        let characteristics = derive_before_power_toughness(state, catalog, rules, aura)?;
        if characteristics.type_line.subtypes.contains(&aura_subtype) {
            return Ok(true);
        }
    }
    Ok(false)
}
