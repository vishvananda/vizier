use vizier_content_magic::{
    AbilityZone, ColorSet, ManaColor, StaticControllerScope, StaticObjectRelation,
    StaticSelectorDefinition, TypeLine,
};
use vizier_rules::ObjectStateFact;

pub(super) fn color_matches(color: Option<ManaColor>, negated: bool, current: ColorSet) -> bool {
    color.is_none_or(|color| current.contains(color) != negated)
}

fn token_relation_matches(other: bool, is_source: bool, token: Option<bool>) -> bool {
    (!other || !is_source) && token == Some(true)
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
        && selector.object_filter.is_none()
        && selector.predicate.is_none()
        && !selector.attacking
        && !selector.blocking
        && selector.object_relation == StaticObjectRelation::Any
}

#[cfg(any(test, feature = "test-support"))]
#[path = "static_selector_tests.rs"]
pub mod tests;

use super::{
    CharacteristicError, CharacteristicRules, CurrentCharacteristics, DefinitionCatalog,
    MagicState, ObjectRole, combat_state, object_is_attacking, static_controller_scope,
};
use crate::state::{RelationEndpoint, RelationKind};
use vizier_core::{ObjectId, PlayerId};

/// Inspect only the supplied layer snapshot. Re-deriving the object here
/// would re-enter the selector, and the printed face omits grants and tokens.
pub(super) fn has_toxic(catalog: &DefinitionCatalog, current: &CurrentCharacteristics) -> bool {
    current
        .abilities
        .iter()
        .filter_map(|id| catalog.ability(*id))
        .any(|ability| catalog.toxic_values(ability).next().is_some())
}

/// The atoms of a selector that read only types and colors. A recipient reads
/// the same atoms of a card outside the battlefield.
pub(super) fn settled_atoms_match(
    selector: &StaticSelectorDefinition,
    type_line: &TypeLine,
    colors: ColorSet,
) -> bool {
    !selector
        .excluded_permanent_types
        .iter()
        .any(|card_type| type_line.card_types.contains(card_type))
        && (selector.subtypes.is_empty()
            || selector
                .subtypes
                .iter()
                .any(|subtype| type_line.subtypes.contains(subtype)))
        && selector
            .supertype
            .is_none_or(|supertype| type_line.supertypes.contains(&supertype))
        && color_matches(selector.color, selector.color_negated, colors)
}

pub fn static_selector_matches(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    (object, current): (ObjectId, &CurrentCharacteristics),
    (source, source_controller): (ObjectId, PlayerId),
    selector: &StaticSelectorDefinition,
) -> Result<bool, CharacteristicError> {
    use vizier_content_magic::StaticObjectFilter;

    let target = state
        .objects()
        .get(object)
        .and_then(|object| match &object.role {
            ObjectRole::Permanent(permanent) => Some(permanent),
            _ => None,
        });
    let matches = ((selector.permanent_types.is_empty()
        && (matches!(
            selector.object_relation,
            vizier_content_magic::StaticObjectRelation::Any
                | vizier_content_magic::StaticObjectRelation::Source
                | vizier_content_magic::StaticObjectRelation::AttachedToSource
                | vizier_content_magic::StaticObjectRelation::Token
                | vizier_content_magic::StaticObjectRelation::OtherTokenThanSource
                | vizier_content_magic::StaticObjectRelation::Nontoken
                | vizier_content_magic::StaticObjectRelation::OtherNontokenThanSource
                | vizier_content_magic::StaticObjectRelation::SpellsCastBySourceController(_)
                | vizier_content_magic::StaticObjectRelation::InZones(_)
        ) || !selector.subtypes.is_empty()
            || (selector.object_relation == StaticObjectRelation::OtherThanSource
                && target.is_some())))
        || selector
            .matches_permanent_types(&current.type_line.card_types))
        && settled_atoms_match(selector, &current.type_line, current.colors)
        && static_controller_scope::matches(
            state,
            selector.controller,
            source,
            source_controller,
            current.controller,
        )
        && selector.tapped.is_none_or(|tapped| {
            crate::state::note_read(crate::state::MemoReads::TAP_DAMAGE);
            target.is_some_and(|target| target.tapped == tapped)
        })
        && selector.source_tapped.is_none_or(|tapped| {
            crate::state::note_read(crate::state::MemoReads::TAP_DAMAGE);
            state.objects().get(source).is_some_and(|source| {
                matches!(&source.role, ObjectRole::Permanent(permanent) if permanent.tapped == tapped)
            })
        })
        && (!selector.attacking || {
            crate::state::note_read(crate::state::MemoReads::COMBAT);
            object_is_attacking(state, object)
        })
        && (!selector.blocking || {
            crate::state::note_read(crate::state::MemoReads::COMBAT);
            combat_state::object_is_blocking(state, object)
        })
        && match selector.object_relation {
            StaticObjectRelation::InZones(domain) => {
                super::static_zones::describes(state, object, source, domain)
            }
            vizier_content_magic::StaticObjectRelation::CardsInSourceControllerGraveyard => {
                state.objects().get(object).is_some_and(|target| {
                    matches!(target.role, ObjectRole::ZoneCard)
                        && !target.is_token()
                        && state.objects().get(source).is_some_and(|source| {
                            // A plane and an emblem give it from the command
                            // zone (rules 113.6 and 114.4).
                            source.game == target.game
                                && super::static_matching::source_scope(state, source)
                                    .is_some_and(|(zone, _)| {
                                        matches!(
                                            zone,
                                            AbilityZone::Battlefield | AbilityZone::Command
                                        )
                                    })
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
            vizier_content_magic::StaticObjectRelation::ChosenObject =>
                state.objects().get(source)
                    .and_then(|source| super::permanent_condition::entry_choice(state, source, vizier_rules::EntryValueKind::OtherCreature))
                    .is_some_and(|value| matches!(value, crate::state::TypedValue::Object(crate::state::ObjectReference::Live(chosen))
                        if *chosen == object)),
            vizier_content_magic::StaticObjectRelation::Any => true,
            vizier_content_magic::StaticObjectRelation::ChosenCreatureType =>
                state.objects().get(source)
                    .and_then(|source| super::permanent_condition::entry_choice(state, source, vizier_rules::EntryValueKind::CreatureType))
                    .is_some_and(|value| matches!(value, crate::state::TypedValue::CreatureType(subtype)
                        if current.type_line.subtypes.contains(subtype))),
            vizier_content_magic::StaticObjectRelation::ChosenColor =>
                state.objects().get(source)
                    .and_then(|source| super::permanent_condition::entry_choice(state, source, vizier_rules::EntryValueKind::Color))
                    .is_some_and(|value| matches!(value, crate::state::TypedValue::Color(color)
                        if current.colors.contains(super::runtime_color_to_mana(*color)))),
            vizier_content_magic::StaticObjectRelation::Source => object == source,
            vizier_content_magic::StaticObjectRelation::OtherThanSource => object != source,
            vizier_content_magic::StaticObjectRelation::Token => {
                target.is_some() && token_relation_matches(false, object == source, state.objects().get(object).map(crate::state::ObjectState::is_token))
            }
            vizier_content_magic::StaticObjectRelation::OtherTokenThanSource => {
                target.is_some() && token_relation_matches(true, object == source, state.objects().get(object).map(crate::state::ObjectState::is_token))
            }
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
            vizier_content_magic::StaticObjectRelation::EnchantedByAnyAura => {
                is_enchanted_by_any_aura(state, catalog, rules, object)?
            },
            vizier_content_magic::StaticObjectRelation::EquippedByAnyEquipment => {
                target.is_some_and(|permanent| !permanent.phased_out)
                    && is_equipped(state, catalog, rules, object)?
            },
        };
    if !matches {
        return Ok(false);
    }
    if let Some(definition) = selector.predicate.as_deref()
        && !rules
            .rule_host()
            .ok_or(CharacteristicError::ConditionProgram)?
            .selector_predicate_holds(
                state,
                catalog,
                rules,
                (object, current),
                (source, source_controller),
                definition,
            )?
    {
        return Ok(false);
    }
    Ok(match selector.object_filter {
        None => true,
        Some(StaticObjectFilter::AnyCounter) => state
            .objects()
            .get(object)
            .is_some_and(|o| o.counters.values().any(|v| v.get() > 0)),
        Some(StaticObjectFilter::Counter(kind)) => state
            .objects()
            .get(object)
            .is_some_and(|o| crate::primitives::has_counter(o, kind)),
        Some(StaticObjectFilter::AttackingLastChosenPlayer) => {
            crate::state::note_read(crate::state::MemoReads::COMBAT);
            matches!(
                super::permanent_condition::chosen_value(
                    state,
                    source,
                    crate::state::LAST_CHOSEN_PLAYER,
                    0,
                ),
                Some(crate::state::TypedValue::Player(player))
                    if super::combat_membership::attacking_player(state, object, *player)
            )
        }
        Some(StaticObjectFilter::HasToxic) => has_toxic(catalog, current),
        Some(StaticObjectFilter::HasKeyword(keyword)) => catalog
            .registries
            .keywords
            .id_for(keyword.oracle_name())
            .is_some_and(|keyword| current.keywords.contains(&keyword)),
        Some(StaticObjectFilter::Modified) => is_modified(state, catalog, rules, object, current)?,
        // Only a rule selects by power and toughness, and its reader passes
        // the characteristics after every layer (rule 613.11). A partial
        // derivation on the way has neither value and selects nothing.
        Some(StaticObjectFilter::State(
            fact @ (ObjectStateFact::PowerBelowToughness | ObjectStateFact::PowerEqualsToughness),
        )) => current
            .power
            .zip(current.toughness)
            .is_some_and(|(power, toughness)| {
                if fact == ObjectStateFact::PowerBelowToughness {
                    power.get() < toughness.get()
                } else {
                    power.get() == toughness.get()
                }
            }),
        // Only a rule or a layer-7 modifier reads the absence of abilities,
        // after layer 6 has settled them (rules 613.1f and 613.1g).
        // `static_matching` also excludes direct protection grants.
        Some(StaticObjectFilter::State(ObjectStateFact::NoAbilities)) => {
            current.abilities.is_empty() && current.keywords.is_empty()
        }
        // Catalog validation admits only facts that layers 1 to 5 settle.
        Some(StaticObjectFilter::State(fact)) => {
            super::object_state::settled_object_state(state, catalog, rules, object, fact)?
                .ok_or(CharacteristicError::ConditionProgram)?
        }
    })
}

/// CR 700.9. Only the Aura has a controller restriction. Read attachment
/// types and controllers through layer 5, before applying keyword grants.
pub fn is_modified(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    object: ObjectId,
    current: &CurrentCharacteristics,
) -> Result<bool, CharacteristicError> {
    let Some(candidate) = state.objects().get(object) else {
        return Err(CharacteristicError::UnknownObject);
    };
    if !matches!(&candidate.role, ObjectRole::Permanent(p) if !p.phased_out) {
        return Ok(false);
    }
    if candidate.counters.values().any(|v| v.get() > 0) {
        return Ok(true);
    }
    let equipment = catalog.registries.subtypes.id_for("Equipment");
    let aura = catalog.registries.subtypes.id_for("Aura");
    if equipment.is_none() && aura.is_none() {
        return Ok(false);
    }
    for attachment in attachments(state, object)? {
        let attached = super::derive_before_abilities(state, catalog, rules, attachment)?;
        if equipment.is_some_and(|id| attached.type_line.subtypes.contains(&id))
            || (aura.is_some_and(|id| attached.type_line.subtypes.contains(&id))
                && current.controller.is_some()
                && attached.controller == current.controller)
        {
            return Ok(true);
        }
    }
    Ok(false)
}

pub fn is_enchanted_by_any_aura(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    object: ObjectId,
) -> Result<bool, CharacteristicError> {
    has_attached_subtype(state, catalog, rules, object, "Aura")
}

pub(super) fn is_equipped(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    object: ObjectId,
) -> Result<bool, CharacteristicError> {
    has_attached_subtype(state, catalog, rules, object, "Equipment")
}

fn has_attached_subtype(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    object: ObjectId,
    subtype: &str,
) -> Result<bool, CharacteristicError> {
    let Some(subtype) = catalog.registries.subtypes.id_for(subtype) else {
        return Ok(false);
    };
    for attachment in attachments(state, object)? {
        // The type is fixed in layer 4. Looking through layer 6 here
        // could ask for the grants whose subjects we are determining.
        let characteristics = super::derive_before_abilities(state, catalog, rules, attachment)?;
        if characteristics.type_line.subtypes.contains(&subtype) {
            return Ok(true);
        }
    }
    Ok(false)
}

fn attachments(
    state: &MagicState,
    object: ObjectId,
) -> Result<impl Iterator<Item = ObjectId> + '_, CharacteristicError> {
    let game = state
        .objects()
        .get(object)
        .ok_or(CharacteristicError::UnknownObject)?
        .game;
    Ok(state
        .attachment_sources(game, object)?
        .iter()
        .copied()
        .filter(|attachment| {
            matches!(state.objects().get(*attachment).map(|value| &value.role),
            Some(ObjectRole::Permanent(permanent)) if !permanent.phased_out)
        }))
}
