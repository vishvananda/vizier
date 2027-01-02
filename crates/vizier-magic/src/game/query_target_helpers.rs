use vizier_core::{ObjectId, PlayerId};

use super::RulesQuery;
use crate::state::{ObjectReference, ObjectRole, TargetRef, ZoneKind};

pub(super) fn different_controller(
    engine: RulesQuery<'_>,
    object: ObjectId,
    source_controller: Option<PlayerId>,
) -> bool {
    source_controller
        .zip(engine.controller(object))
        .is_some_and(|(source, controller)| source != controller)
}

pub(super) fn activated_ability_source_types_match(
    engine: RulesQuery<'_>,
    object: ObjectId,
    required_types: &[vizier_content_magic::CardTypeId],
) -> bool {
    let Some(ObjectRole::StackAbility(ability)) = engine.object(object).map(|value| &value.role)
    else {
        return false;
    };
    if !matches!(ability.kind, crate::state::StackAbilityKind::Activated)
        || engine
            .pack
            .catalog()
            .ability(ability.definition)
            .is_none_or(|definition| {
                definition
                    .traits
                    .contains(&vizier_content_magic::AbilityTrait::ManaAbility)
            })
    {
        return false;
    }
    let Some(source) = engine.reference_object(&ability.source) else {
        return false;
    };
    matches!(source.role, ObjectRole::Permanent(_))
        && reference_characteristics(engine, &ability.source).is_some_and(|characteristics| {
            required_types
                .iter()
                .all(|card_type| characteristics.type_line.card_types.contains(card_type))
        })
}

pub(super) fn spell_characteristics_match(
    engine: RulesQuery<'_>,
    object: ObjectId,
    required_types: &[vizier_content_magic::CardTypeId],
    controller: vizier_content_magic::TargetControllerRelation,
    source_controller: PlayerId,
    source: &ObjectReference,
    excluded_source: Option<vizier_content_magic::TargetingAbilitySource>,
) -> bool {
    if !spell_type_matches(engine, object, required_types)
        || match controller {
            vizier_content_magic::TargetControllerRelation::Any
            | vizier_content_magic::TargetControllerRelation::ControllerControlsBasicLand(_) => {
                false
            }
            vizier_content_magic::TargetControllerRelation::SourceController => {
                engine.controller(object) != Some(source_controller)
            }
            vizier_content_magic::TargetControllerRelation::NotSourceController => {
                !different_controller(engine, object, Some(source_controller))
            }
            vizier_content_magic::TargetControllerRelation::OpponentOfSourceController => {
                engine.controller(object).is_none_or(|controller| {
                    !engine.players_are_opponents(source_controller, controller)
                })
            }
        }
    {
        return false;
    }
    let Some(excluded_source) = excluded_source else {
        return true;
    };
    let excluded_name = if let Some(name) = excluded_source.name {
        name
    } else {
        if engine
            .reference_object(source)
            .and_then(|object| object.representation.card_like())
            .is_some_and(|card| card.face.face_down.is_some())
        {
            return true;
        }
        let Some(characteristics) = reference_characteristics(engine, source) else {
            return false;
        };
        characteristics.name
    };
    !engine.stack_objects().iter().copied().any(|stack_object| {
        let Some(ObjectRole::StackAbility(ability)) =
            engine.object(stack_object).map(|value| &value.role)
        else {
            return false;
        };
        ability.source != *source
            && ability
                .choices
                .targets()
                .any(|target| target == &TargetRef::Object(object))
            && reference_characteristics(engine, &ability.source).is_some_and(|characteristics| {
                characteristics.name == excluded_name
                    && characteristics
                        .type_line
                        .card_types
                        .contains(&excluded_source.card_type)
            })
    })
}

pub(super) fn permanent_colors_match(
    engine: RulesQuery<'_>,
    object: ObjectId,
    colors: &[vizier_content_magic::ManaColor],
) -> bool {
    engine
        .object(object)
        .is_some_and(|value| matches!(value.role, ObjectRole::Permanent(_)))
        && engine
            .current_characteristics(object)
            .is_ok_and(|current| colors.iter().any(|color| current.colors.contains(*color)))
}

pub(in crate::game) fn reference_characteristics(
    engine: RulesQuery<'_>,
    reference: &ObjectReference,
) -> Option<crate::state::CurrentCharacteristics> {
    match reference {
        ObjectReference::Live(object) => engine.current_characteristics(*object).ok(),
        ObjectReference::LastKnown(last_known) => engine
            .last_known(*last_known)
            .map(|value| (*value.characteristics).clone()),
    }
}

pub(in crate::game) fn permanent_characteristics_match(
    engine: RulesQuery<'_>,
    object: ObjectId,
    predicate: &vizier_content_magic::TargetPredicate,
    source_controller: Option<PlayerId>,
    source: Option<&ObjectReference>,
) -> bool {
    if matches!(
        predicate,
        vizier_content_magic::TargetPredicate::WhiteEnchantmentWithoutCumulativeUpkeep
    ) {
        let Some(source_controller) = source_controller else {
            return false;
        };
        return engine.controller(object) == Some(source_controller)
            && engine
                .object(object)
                .is_some_and(|value| matches!(value.role, ObjectRole::Permanent(_)))
            && engine.current_characteristics(object).is_ok_and(|current| {
                current
                    .colors
                    .contains(vizier_content_magic::ManaColor::White)
                    && engine
                        .pack
                        .catalog()
                        .registries
                        .card_types
                        .id_for("Enchantment")
                        .is_some_and(|enchantment| {
                            current.type_line.card_types.contains(&enchantment)
                        })
                    && !current.abilities.iter().any(|ability| {
                        engine
                            .pack
                            .catalog()
                            .ability(*ability)
                            .and_then(|definition| definition.resolution_payment.as_ref())
                            .is_some_and(|payment| {
                                matches!(
                                    payment.cost,
                                    vizier_content_magic::ResolutionPaymentCost::PerSourceCounter {
                                        counter: vizier_content_magic::CounterKind::Age,
                                        ..
                                    }
                                )
                            })
                    })
            });
    }
    let vizier_content_magic::TargetPredicate::PermanentCharacteristics {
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
        controller,
        owner,
        nontoken,
        attacking,
        exclude_source,
        comparisons,
    } = predicate
    else {
        unreachable!("permanent-characteristics predicate")
    };
    match controller {
        vizier_content_magic::TargetControllerRelation::ControllerControlsBasicLand(land_type) => {
            let Some(object_controller) = engine.controller(object) else {
                return false;
            };
            let Some(subtype) = engine
                .pack
                .catalog()
                .registries
                .subtypes
                .id_for(land_type.oracle_name())
            else {
                return false;
            };
            let battlefield = engine.location(crate::state::ZoneKind::Battlefield, None);
            if !engine
                .objects_in(battlefield)
                .iter()
                .copied()
                .any(|candidate| {
                    engine.controller(candidate) == Some(object_controller)
                        && super::object_has_type(engine, candidate, engine.pack.land_type())
                        && engine
                            .current_characteristics_shared(candidate)
                            .is_ok_and(|current| current.type_line.subtypes.contains(&subtype))
                })
            {
                return false;
            }
        }
        vizier_content_magic::TargetControllerRelation::SourceController
            if engine.controller(object) != source_controller =>
        {
            return false;
        }
        vizier_content_magic::TargetControllerRelation::OpponentOfSourceController => {
            let Some(object_controller) = engine.controller(object) else {
                return false;
            };
            let Some(source_controller) = source_controller else {
                return false;
            };
            if !engine.players_are_opponents(source_controller, object_controller) {
                return false;
            }
        }
        vizier_content_magic::TargetControllerRelation::NotSourceController => {
            if !different_controller(engine, object, source_controller) {
                return false;
            }
        }
        vizier_content_magic::TargetControllerRelation::Any
        | vizier_content_magic::TargetControllerRelation::SourceController => {}
    }
    if !owner_and_token_match(engine, object, source_controller, *owner, *nontoken) {
        return false;
    }
    if *exclude_source && source.is_some_and(|source| *source == ObjectReference::Live(object)) {
        return false;
    }
    if let Some(attacking) = attacking {
        let is_attacking = engine.active_flow().combat.as_ref().is_some_and(|combat| {
            combat
                .attackers
                .iter()
                .any(|attacker| attacker.attacker == object)
        });
        if is_attacking != *attacking {
            return false;
        }
    }
    engine
        .object(object)
        .is_some_and(|value| matches!(value.role, ObjectRole::Permanent(_)))
        && engine.current_characteristics(object).is_ok_and(|current| {
            required_types
                .iter()
                .all(|card_type| current.type_line.card_types.contains(card_type))
                && required_supertypes
                    .iter()
                    .all(|supertype| current.type_line.supertypes.contains(supertype))
                && (required_colors.is_empty()
                    || required_colors
                        .iter()
                        .any(|color| current.colors.contains(*color)))
                && required_subtypes
                    .iter()
                    .all(|subtype| current.type_line.subtypes.contains(subtype))
                && required_supertypes
                    .iter()
                    .all(|supertype| current.type_line.supertypes.contains(supertype))
                && required_keywords
                    .iter()
                    .all(|keyword| current.keywords.contains(keyword))
                && !excluded_types
                    .iter()
                    .any(|card_type| current.type_line.card_types.contains(card_type))
                && !excluded_colors
                    .iter()
                    .any(|color| current.colors.contains(*color))
                && !excluded_supertypes
                    .iter()
                    .any(|supertype| current.type_line.supertypes.contains(supertype))
                && !excluded_subtypes
                    .iter()
                    .any(|subtype| current.type_line.subtypes.contains(subtype))
                && !excluded_keywords
                    .iter()
                    .any(|keyword| current.keywords.contains(keyword))
                && comparisons.iter().all(|comparison| {
                    characteristic_comparison_matches(engine, &current, source, *comparison)
                })
        })
}

pub(super) fn permanent_without_keyword_match(
    engine: RulesQuery<'_>,
    object: ObjectId,
    required_types: &[vizier_content_magic::CardTypeId],
    keyword: vizier_content_magic::KeywordAbilityId,
) -> bool {
    engine
        .object(object)
        .is_some_and(|value| matches!(value.role, ObjectRole::Permanent(_)))
        && engine.current_characteristics(object).is_ok_and(|current| {
            required_types
                .iter()
                .all(|card_type| current.type_line.card_types.contains(card_type))
                && !current.keywords.contains(&keyword)
        })
}

pub(super) fn permanent_not_enchanted_match(engine: RulesQuery<'_>, object: ObjectId) -> bool {
    engine
        .object(object)
        .is_some_and(|value| matches!(value.role, ObjectRole::Permanent(_)))
        && engine.attachments(object).into_iter().all(|attachment| {
            engine.card_definition(attachment).map_or_else(
                // A token has no card: a Role or a copy of an Aura.
                || !token_is_aura(engine, attachment),
                |definition| !engine.pack.is_aura(definition),
            )
        })
}

fn token_is_aura(engine: RulesQuery<'_>, object: ObjectId) -> bool {
    let aura = engine.pack.aura_subtype();
    engine
        .current_characteristics_shared(object)
        .is_ok_and(|current| aura.is_some_and(|aura| current.type_line.subtypes.contains(&aura)))
}

fn characteristic_comparison_matches(
    engine: RulesQuery<'_>,
    current: &crate::state::CurrentCharacteristics,
    source: Option<&ObjectReference>,
    comparison: vizier_content_magic::TargetCharacteristicComparison,
) -> bool {
    let target = match comparison.target {
        vizier_content_magic::TargetCharacteristic::Power => current.power,
        vizier_content_magic::TargetCharacteristic::Toughness => current.toughness,
    };
    let source = source.and_then(|source| match source {
        ObjectReference::Live(source) => engine
            .current_characteristics(*source)
            .ok()
            .and_then(|current| characteristic_value(&current, comparison.source)),
        ObjectReference::LastKnown(last_known) => engine
            .last_known(*last_known)
            .and_then(|state| characteristic_value(&state.characteristics, comparison.source)),
    });
    match comparison.comparison {
        vizier_content_magic::TargetComparison::LessThan => {
            target.zip(source).is_some_and(|(left, right)| left < right)
        }
        vizier_content_magic::TargetComparison::LessThanOrEqual => target
            .zip(source)
            .is_some_and(|(left, right)| left <= right),
        vizier_content_magic::TargetComparison::Equal => target
            .zip(source)
            .is_some_and(|(left, right)| left == right),
        vizier_content_magic::TargetComparison::GreaterThanOrEqual => target
            .zip(source)
            .is_some_and(|(left, right)| left >= right),
    }
}

fn characteristic_value(
    current: &crate::state::CurrentCharacteristics,
    characteristic: vizier_content_magic::TargetCharacteristic,
) -> Option<crate::state::GameInt> {
    match characteristic {
        vizier_content_magic::TargetCharacteristic::Power => current.power,
        vizier_content_magic::TargetCharacteristic::Toughness => current.toughness,
    }
}

pub(super) fn owner_and_token_match(
    engine: RulesQuery<'_>,
    object: ObjectId,
    source_controller: Option<PlayerId>,
    owner: vizier_content_magic::TargetOwnerRelation,
    nontoken: bool,
) -> bool {
    let owner_matches = match owner {
        vizier_content_magic::TargetOwnerRelation::Any => true,
        vizier_content_magic::TargetOwnerRelation::SourceController => {
            engine.owner(object) == source_controller
        }
        vizier_content_magic::TargetOwnerRelation::OpponentOfSourceController => engine
            .owner(object)
            .zip(source_controller)
            .is_some_and(|(owner, controller)| engine.players_are_opponents(controller, owner)),
    };
    owner_matches
        && (!nontoken
            || engine.object(object).is_none_or(|state| {
                !matches!(
                    state
                        .representation
                        .card_like()
                        .map(crate::state::CardLikeRepresentation::is_token),
                    Some(true)
                )
            }))
}

pub(super) fn zone_card_matches_for_player(
    engine: RulesQuery<'_>,
    zone: vizier_content_magic::AbilityZone,
    card_types: &[vizier_content_magic::CardTypeId],
    object: ObjectId,
    player: PlayerId,
) -> bool {
    let location = match zone {
        vizier_content_magic::AbilityZone::Library => {
            engine.location(ZoneKind::Library, Some(player))
        }
        vizier_content_magic::AbilityZone::Graveyard => {
            engine.location(ZoneKind::Graveyard, Some(player))
        }
        _ => return false,
    };
    engine
        .object(object)
        .is_some_and(|state| state.location == location)
        && zone_card_matches(engine, zone, card_types, object)
}

pub(super) fn zone_card_matches(
    engine: RulesQuery<'_>,
    zone: vizier_content_magic::AbilityZone,
    card_types: &[vizier_content_magic::CardTypeId],
    object: ObjectId,
) -> bool {
    zone_card_matches_with_subtypes(engine, zone, card_types, &[], &[], object)
}

pub(super) fn zone_card_matches_with_subtypes(
    engine: RulesQuery<'_>,
    zone: vizier_content_magic::AbilityZone,
    card_types: &[vizier_content_magic::CardTypeId],
    required_supertypes: &[vizier_content_magic::SupertypeId],
    required_subtypes: &[vizier_content_magic::SubtypeId],
    object: ObjectId,
) -> bool {
    engine.object(object).is_some_and(|state| {
        let zone_matches = engine
            .active_game()
            .regions
            .get(state.location.region)
            .is_some_and(|region| {
                matches!(
                    (zone, region.kind),
                    (
                        vizier_content_magic::AbilityZone::Library,
                        ZoneKind::Library
                    ) | (
                        vizier_content_magic::AbilityZone::Graveyard,
                        ZoneKind::Graveyard
                    ) | (vizier_content_magic::AbilityZone::Hand, ZoneKind::Hand)
                )
            });
        zone_matches
            && matches!(state.role, ObjectRole::ZoneCard)
            && (card_types.is_empty()
                || card_types
                    .iter()
                    .copied()
                    .any(|card_type| super::object_card_has_type(engine, object, Some(card_type))))
            && required_supertypes.iter().all(|supertype| {
                engine
                    .current_characteristics(object)
                    .is_ok_and(|current| current.type_line.supertypes.contains(supertype))
            })
            && required_subtypes.iter().all(|subtype| {
                engine
                    .current_characteristics(object)
                    .is_ok_and(|current| current.type_line.subtypes.contains(subtype))
            })
    })
}

pub(super) fn spell_type_matches(
    engine: RulesQuery<'_>,
    object: ObjectId,
    card_types: &[vizier_content_magic::CardTypeId],
) -> bool {
    engine
        .object(object)
        .is_some_and(|value| matches!(value.role, ObjectRole::Spell(_)))
        && card_types
            .iter()
            .copied()
            .any(|card_type| super::object_card_has_type(engine, object, Some(card_type)))
}

pub(super) fn spell_targeting_source_controller_permanent_matches(
    engine: RulesQuery<'_>,
    object: ObjectId,
    card_types: &[vizier_content_magic::CardTypeId],
    subtypes: &[vizier_content_magic::SubtypeId],
    source_controller: PlayerId,
) -> bool {
    let Some(ObjectRole::Spell(spell)) = engine.object(object).map(|value| &value.role) else {
        return false;
    };
    let spell_characteristics = engine.current_characteristics_shared(object).ok();
    let spell_kind_matches = card_types
        .iter()
        .copied()
        .any(|card_type| super::object_card_has_type(engine, object, Some(card_type)))
        || spell_characteristics.is_some_and(|current| {
            subtypes
                .iter()
                .any(|subtype| current.type_line.subtypes.contains(subtype))
        });
    spell_kind_matches
        && spell.choices.targets().any(|target| {
            let TargetRef::Object(target) = target else {
                return false;
            };
            engine.object(*target).is_some_and(|value| {
                matches!(value.role, ObjectRole::Permanent(_))
                    && engine.controller(*target) == Some(source_controller)
            })
        })
}

pub(super) fn permanent_types_matching_target_matches(
    engine: RulesQuery<'_>,
    object: ObjectId,
    matching_target: ObjectId,
    matching_types: &[vizier_content_magic::CardTypeId],
) -> bool {
    let Some(ObjectRole::Permanent(_)) = engine.object(object).map(|value| &value.role) else {
        return false;
    };
    let Some(attached_to) = engine.attached_object(matching_target) else {
        return false;
    };
    let (Ok(target), Ok(attached)) = (
        engine.current_characteristics(object),
        engine.current_characteristics(attached_to),
    ) else {
        return false;
    };
    matching_types.iter().any(|card_type| {
        attached.type_line.card_types.contains(card_type)
            && target.type_line.card_types.contains(card_type)
    })
}

pub(super) fn permanent_type_matches(
    engine: RulesQuery<'_>,
    object: ObjectId,
    matching_types: &[vizier_content_magic::CardTypeId],
) -> bool {
    matches!(
        engine.object(object).map(|value| &value.role),
        Some(ObjectRole::Permanent(_))
    ) && matching_types
        .iter()
        .copied()
        .any(|card_type| super::object_card_has_type(engine, object, Some(card_type)))
}

pub(super) fn controlled_type_matches(
    engine: RulesQuery<'_>,
    source_controller: PlayerId,
    target: &TargetRef,
    card_types: &[vizier_content_magic::CardTypeId],
) -> bool {
    let TargetRef::Object(object) = target else {
        return false;
    };
    engine.controller(*object) == Some(source_controller)
        && card_types
            .iter()
            .copied()
            .any(|card_type| super::object_has_type(engine, *object, Some(card_type)))
}

pub(super) fn active_player_continuous_creature_without_subtypes(
    engine: RulesQuery<'_>,
    object: ObjectId,
    excluded_subtypes: &[vizier_content_magic::SubtypeId],
) -> bool {
    let Some(ObjectRole::Permanent(_)) = engine.object(object).map(|state| &state.role) else {
        return false;
    };
    engine
        .active_player()
        .is_some_and(|player| engine.continuously_controlled_since_turn_start(object, player))
        && engine.current_characteristics(object).is_ok_and(|current| {
            current.controller == engine.active_player()
                && engine
                    .pack
                    .creature_type()
                    .is_some_and(|kind| current.type_line.card_types.contains(&kind))
                && !excluded_subtypes
                    .iter()
                    .any(|subtype| current.type_line.subtypes.contains(subtype))
        })
}

pub(super) fn defending_player_creature(
    engine: RulesQuery<'_>,
    object: ObjectId,
    defender: PlayerId,
) -> bool {
    engine
        .object(object)
        .is_some_and(|object| matches!(object.role, ObjectRole::Permanent(_)))
        && engine.controller(object) == Some(defender)
        && super::object_has_type(engine, object, engine.pack.creature_type())
}

pub(super) fn combat_creature_matches(
    engine: RulesQuery<'_>,
    object: ObjectId,
    predicate: &vizier_content_magic::TargetPredicate,
) -> bool {
    use vizier_content_magic::TargetPredicate;
    if !super::object_has_type(engine, object, engine.pack.creature_type()) {
        return false;
    }
    let Some(combat) = engine.active_flow().combat.as_ref() else {
        return false;
    };
    match predicate {
        TargetPredicate::AttackingOrBlockingCreature => {
            combat
                .attackers
                .iter()
                .any(|attacker| attacker.attacker == object)
                || combat
                    .blockers
                    .iter()
                    .any(|assignment| assignment.blocker == object)
        }
        TargetPredicate::BlockingCreature => combat
            .blockers
            .iter()
            .any(|assignment| assignment.blocker == object),
        TargetPredicate::BlockedAttackingCreature => combat.attackers.iter().any(|attacker| {
            attacker.attacker == object
                && matches!(
                    attacker.block_status,
                    crate::state::BlockStatus::BecameBlocked { .. }
                )
        }),
        TargetPredicate::DefendingPlayerCreature => {
            engine
                .object(object)
                .is_some_and(|value| matches!(value.role, ObjectRole::Permanent(_)))
                && engine
                    .controller(object)
                    .is_some_and(|controller| combat.defending_players.contains(&controller))
        }
        _ => false,
    }
}

fn spell_subtypes_match(
    engine: RulesQuery<'_>,
    object: ObjectId,
    subtypes: &[vizier_content_magic::SubtypeId],
) -> bool {
    engine
        .object(object)
        .is_some_and(|state| matches!(state.role, ObjectRole::Spell(_)))
        && engine
            .current_characteristics_shared(object)
            .is_ok_and(|current| {
                subtypes
                    .iter()
                    .any(|subtype| current.type_line.subtypes.contains(subtype))
            })
}

pub(super) fn spell_filter_matches(
    engine: RulesQuery<'_>,
    object: ObjectId,
    filter: &vizier_content_magic::TargetPredicate,
) -> bool {
    match filter {
        vizier_content_magic::TargetPredicate::SpellSubtypes(subtypes) => {
            spell_subtypes_match(engine, object, subtypes)
        }
        vizier_content_magic::TargetPredicate::SpellTypes(types) => {
            spell_type_matches(engine, object, types)
        }
        _ => false,
    }
}

pub(super) fn noncommander_creature_matches(engine: RulesQuery<'_>, object: ObjectId) -> bool {
    !engine.object_is_commander(object)
        && engine
            .pack
            .creature_type()
            .is_some_and(|creature| permanent_type_matches(engine, object, &[creature]))
}
