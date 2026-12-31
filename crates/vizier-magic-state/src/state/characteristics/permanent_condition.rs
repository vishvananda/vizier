use vizier_content_magic::{
    CounterKind, DefinitionCatalog, ManaColor, PermanentSetColor, PermanentSetCondition,
    PermanentSetController, PermanentSetPredicate, PermanentSetQuantifier,
    SourceControllerTurnScope,
};
use vizier_core::{ObjectId, PlayerId};

use super::{
    CharacteristicError, CharacteristicRules, PermanentSetCharacteristics,
    permanent_set::derive_before_abilities,
};
use crate::state::{
    CHOSEN_COLOR_DESIGNATION, CHOSEN_PLAYER_DESIGNATION, DesignationKindId, MagicState, ObjectRole,
    RegionScope, RelationEndpoint, RelationKind, TypedValue, ZoneKind, duration_active,
};
use vizier_rules::EntryValueKind;

#[path = "graveyard_count.rs"]
pub mod graveyard_count;

#[path = "permanent_condition/attached_aura.rs"]
mod attached_aura;
#[path = "permanent_condition/attached_controller.rs"]
mod attached_controller;
#[path = "permanent_condition/attached_type.rs"]
mod attached_type;
#[path = "permanent_count.rs"]
mod permanent_count;
#[path = "permanent_condition/player_hand.rs"]
mod player_hand;
#[path = "permanent_condition/player_life.rs"]
mod player_life;
#[cfg(feature = "test-support")]
pub use player_hand::controller_hand_empty;
#[cfg(feature = "test-support")]
pub use player_life::controller_life_at_most;

/// "You" of a condition. A card that no player controls has its owner in
/// that place (rule 108.4a).
///
/// Control is layer 2, so this derives no later layer (rule 613.1b). A
/// condition that gives types to its own source would otherwise ask itself.
pub(super) fn source_player(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    source: ObjectId,
) -> Result<Option<PlayerId>, CharacteristicError> {
    Ok(super::derive_controller(state, catalog, rules, source)?
        .or_else(|| super::card_owner(state, source)))
}

pub fn evaluate_condition(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    source: ObjectId,
    condition: &PermanentSetCondition,
) -> Result<bool, CharacteristicError> {
    let set_holds = match condition.quantifier {
        PermanentSetQuantifier::Program(program) => {
            crate::state::note_board_read();
            rules
                .rule_host()
                .ok_or(CharacteristicError::ConditionProgram)?
                .guard_holds(state, rules, source, program)?
        }
        PermanentSetQuantifier::OpponentCountersAtLeast(condition) => {
            crate::state::note_board_read();
            let object = state
                .objects()
                .get(source)
                .ok_or(CharacteristicError::UnknownObject)?;
            let game = state
                .instances
                .get(object.game)
                .ok_or(CharacteristicError::UnknownObject)?;
            source_player(state, catalog, rules, source)?.is_some_and(|controller| {
                crate::state::opponent_counter_condition::holds(game, controller, condition)
            })
        }
        PermanentSetQuantifier::SourceControllerControlsOwnCommander => {
            crate::state::note_read(crate::state::MemoReads::STRUCTURE);
            let object = state
                .objects()
                .get(source)
                .ok_or(CharacteristicError::UnknownObject)?;
            match super::derive_controller(state, catalog, rules, source)?
                .or_else(|| super::card_owner(state, source))
            {
                Some(player) => crate::state::commander::controls_own_commander(
                    state,
                    catalog,
                    rules,
                    object.game,
                    player,
                )?,
                None => false,
            }
        }
        PermanentSetQuantifier::SourceControllerCardsDrawnThisTurnAtLeast(minimum)
        | PermanentSetQuantifier::SourceControllerSpellsCastThisTurnAtLeast(_, minimum) => {
            // Control can change after the event. Use the source's game and
            // current layer-two controller, including on another player's turn.
            crate::state::note_board_read();
            let object = state
                .objects()
                .get(source)
                .ok_or(CharacteristicError::UnknownObject)?;
            let game = state
                .instances
                .get(object.game)
                .ok_or(CharacteristicError::UnknownObject)?;
            source_player(state, catalog, rules, source)?
                .and_then(|player| game.players.get(&player))
                .is_some_and(|player| {
                    let usage = &player.turn_usage;
                    let count =
                        if let PermanentSetQuantifier::SourceControllerSpellsCastThisTurnAtLeast(
                            qualifier,
                            _,
                        ) = condition.quantifier
                        {
                            if state
                                .active_or_enclosing_flow(object.game)
                                .is_none_or(|context| context.flow().turn.turn != usage.turn)
                            {
                                return false;
                            }
                            qualifier.map_or(usage.spells_cast, |kind| {
                                usage.qualified_spells_cast[kind.index()]
                            })
                        } else {
                            usage.cards_drawn
                        };
                    count.get() >= i64::from(minimum)
                })
        }
        PermanentSetQuantifier::SourceControllerGainedLifeThisTurn => {
            crate::state::note_board_read();
            let object = state
                .objects()
                .get(source)
                .ok_or(CharacteristicError::UnknownObject)?;
            let controller = source_player(state, catalog, rules, source)?;
            controller.is_some_and(|player| {
                crate::primitives::infusion_state_active(state, object.game, player)
            })
        }
        PermanentSetQuantifier::SourceControllerCelebration => {
            crate::state::note_read(
                crate::state::MemoReads::TURN_FLOW.union(crate::state::MemoReads::PLAYER_STATE),
            );
            let object = state
                .objects()
                .get(source)
                .ok_or(CharacteristicError::UnknownObject)?;
            source_player(state, catalog, rules, source)?.is_some_and(|controller| {
                crate::state::celebration::active(state, object.game, controller)
            })
        }
        PermanentSetQuantifier::SourceControllerLifeAtMost(threshold) => {
            player_life::controller_life_at_most(state, catalog, rules, source, threshold)?
        }
        PermanentSetQuantifier::SourceControllerHandEmpty => {
            player_hand::controller_hand_empty(state, catalog, rules, source)?
        }
        PermanentSetQuantifier::SourceEquipped => {
            crate::state::note_read(crate::state::MemoReads::STRUCTURE);
            super::static_selector::is_equipped(state, catalog, rules, source)?
        }
        PermanentSetQuantifier::SourceControllerHandSizeAtLeast(minimum) => {
            player_hand::controller_hand_at_least(state, catalog, rules, source, minimum)?
        }
        PermanentSetQuantifier::SourceControllerMaxSpeed => {
            super::max_speed::controller_has_max_speed(state, catalog, rules, source)?
        }
        PermanentSetQuantifier::SourceControllerHasEnduringStory => {
            crate::state::note_read(crate::state::MemoReads::PLAYER_STATE);
            let object = state
                .objects()
                .get(source)
                .ok_or(CharacteristicError::UnknownObject)?;
            let controller = source_player(state, catalog, rules, source)?;
            controller.is_some_and(|player| {
                crate::state::enduring_story::has_story(state, object.game, player)
            })
        }
        PermanentSetQuantifier::SourceControllerHasCitysBlessing => {
            crate::state::note_read(crate::state::MemoReads::PLAYER_STATE);
            let object = state
                .objects()
                .get(source)
                .ok_or(CharacteristicError::UnknownObject)?;
            let controller = source_player(state, catalog, rules, source)?;
            controller.is_some_and(|player| {
                crate::state::citys_blessing::has_blessing(state, object.game, player)
            })
        }
        PermanentSetQuantifier::AnyPermanent
            if condition.predicate.source_controller_turn.is_some()
                && !condition.predicate.constrains_permanents() =>
        {
            true
        }
        PermanentSetQuantifier::AnyPermanent => {
            permanent_set_nonempty(state, catalog, rules, source, &condition.predicate)?
        }
        PermanentSetQuantifier::AttachedObjectHasColor(color) => {
            attached_type::has_color(state, catalog, rules, source, color)?
        }
        PermanentSetQuantifier::AttachedObjectControllerControlsAnother(kind) => {
            attached_type::controller_controls_another(state, catalog, rules, source, kind)?
        }
        PermanentSetQuantifier::AttachedObjectHasCardType(card_type) => {
            attached_type::has_card_type(state, catalog, rules, source, card_type)?
        }
        PermanentSetQuantifier::AttachedObjectHasOtherAura => {
            attached_aura::has_other_aura(state, catalog, rules, source)?
        }
        PermanentSetQuantifier::CountAtLeast(count) => {
            permanent_count::at_least(state, catalog, rules, source, &condition.predicate, count)?
        }
        PermanentSetQuantifier::UniqueMostCommonColor => {
            unique_most_common_color(state, catalog, rules, source, &condition.predicate)?
        }
        PermanentSetQuantifier::SourceCounterCountExact { counter, count } => {
            source_counter_count(state, source, counter)? == i64::from(count)
        }
        PermanentSetQuantifier::SourceCounterCountAtLeast { counter, count } => {
            source_counter_count(state, source, counter)? >= i64::from(count)
        }
        PermanentSetQuantifier::SourceControllerGraveyardCardCountAtLeast(count) => {
            graveyard_count::count(state, catalog, rules, source, Some(&condition.predicate))?
                >= usize::try_from(count).unwrap_or(usize::MAX)
        }
        PermanentSetQuantifier::SourceControllerGraveyardPermanentCardCountAtLeast(count) => {
            graveyard_count::count(state, catalog, rules, source, None)?
                >= usize::try_from(count).unwrap_or(usize::MAX)
        }
        PermanentSetQuantifier::SourceControllerGraveyardCardTypesAtLeast(count) => {
            graveyard_card_types_at_least(state, catalog, rules, source, count)?
        }
    };
    let holds = source_controller_turn_holds(state, catalog, rules, source, &condition.predicate)?
        && set_holds;
    Ok(holds != condition.negated)
}

fn graveyard_card_types_at_least(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    source: ObjectId,
    count: u32,
) -> Result<bool, CharacteristicError> {
    crate::state::note_read(crate::state::MemoReads::STRUCTURE);
    let source_state = state
        .objects()
        .get(source)
        .ok_or(CharacteristicError::UnknownObject)?;
    let controller = source_player(state, catalog, rules, source)?;
    let Some(controller) = controller else {
        return Ok(false);
    };
    let game = state
        .instances
        .get(source_state.game)
        .ok_or(CharacteristicError::UnknownObject)?;
    let mut types = std::collections::BTreeSet::new();
    for (candidate_id, candidate) in state.objects().iter() {
        if candidate.game != source_state.game || !matches!(candidate.role, ObjectRole::ZoneCard) {
            continue;
        }
        let region = game
            .regions
            .get(candidate.location.region)
            .ok_or(CharacteristicError::UnknownObject)?;
        if region.kind != ZoneKind::Graveyard || region.scope != RegionScope::Player(controller) {
            continue;
        }
        let characteristics = derive_before_abilities(state, catalog, rules, candidate_id)?;
        types.extend(characteristics.type_line.card_types);
        if types.len() >= usize::try_from(count).unwrap_or(usize::MAX) {
            return Ok(true);
        }
    }
    Ok(types.len() >= usize::try_from(count).unwrap_or(usize::MAX))
}

fn source_counter_count(
    state: &MagicState,
    source: ObjectId,
    counter: CounterKind,
) -> Result<i64, CharacteristicError> {
    let object = state
        .objects()
        .get(source)
        .ok_or(CharacteristicError::UnknownObject)?;
    if matches!(&object.role, ObjectRole::Permanent(permanent) if permanent.phased_out) {
        return Ok(0);
    }
    Ok(object
        .counters
        .get(&crate::counter_kind::kind_id(counter))
        .copied()
        .map_or(0, vizier_core::CheckedI64::get))
}

fn unique_most_common_color(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    source: ObjectId,
    predicate: &PermanentSetPredicate,
) -> Result<bool, CharacteristicError> {
    let Some(chosen) = predicate.color else {
        return Ok(false);
    };
    let Some(chosen) = color_value(state, source, chosen) else {
        return Ok(false);
    };
    let mut counts = [0_u32; ManaColor::ALL.len()];
    for_each_selected_permanent(state, catalog, rules, source, predicate, |_, current| {
        for (index, color) in ManaColor::ALL.into_iter().enumerate() {
            if current.colors.contains(color) {
                counts[index] += 1;
            }
        }
        Ok(true)
    })?;
    let Some(chosen_index) = ManaColor::ALL
        .into_iter()
        .position(|candidate| candidate == chosen)
    else {
        return Ok(false);
    };
    let chosen_count = counts[chosen_index];
    Ok(chosen_count > 0
        && counts
            .into_iter()
            .enumerate()
            .all(|(index, count)| index == chosen_index || chosen_count > count))
}

/// Whether the predicate's turn scope holds. An absent scope observes no turn.
fn source_controller_turn_holds(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    source: ObjectId,
    predicate: &PermanentSetPredicate,
) -> Result<bool, CharacteristicError> {
    let Some(scope) = predicate.source_controller_turn else {
        return Ok(true);
    };
    crate::state::note_board_read();
    let game = state
        .objects()
        .get(source)
        .ok_or(CharacteristicError::UnknownObject)?
        .game;
    // Turn scope needs layer-two control, before a guarded layer-four type
    // contribution. Deriving through types would ask this guard about itself.
    let controller = super::derive_controller(state, catalog, rules, source)?
        .or_else(|| super::card_owner(state, source));
    let active = state
        .active_or_enclosing_flow(game)
        .ok_or(CharacteristicError::UnknownObject)?
        .flow()
        .turn
        .player
        .active();
    let controller_is_active = controller.is_some() && controller == active;
    Ok(match scope {
        SourceControllerTurnScope::ActivePlayer => controller_is_active,
        SourceControllerTurnScope::NonActivePlayer => !controller_is_active,
    })
}

fn permanent_set_nonempty(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    source: ObjectId,
    predicate: &PermanentSetPredicate,
) -> Result<bool, CharacteristicError> {
    if let Some(land_type) = predicate.attached_basic_land_type {
        return attached_basic_land_holds(state, catalog, rules, source, land_type);
    }
    let colors = match predicate.color {
        Some(value) => {
            let Some(colors) = color_values(state, source, value) else {
                return Ok(false);
            };
            Some(colors)
        }
        None => None,
    };
    let mut found = false;
    for_each_selected_permanent(state, catalog, rules, source, predicate, |_, current| {
        found = colors.is_none_or(|colors| {
            colors
                .into_iter()
                .any(|color| current.colors.contains(color))
        });
        Ok(!found)
    })?;
    Ok(found)
}

fn attached_basic_land_holds(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    source: ObjectId,
    land_type: vizier_content_magic::BasicLandType,
) -> Result<bool, CharacteristicError> {
    let Some(attached) = state.relations().iter().find_map(|(_, relation)| {
        (relation.kind == RelationKind::Attachment
            && relation.from == RelationEndpoint::Object(source))
        .then_some(relation.to)
        .and_then(|endpoint| match endpoint {
            RelationEndpoint::Object(object) => Some(object),
            _ => None,
        })
    }) else {
        return Ok(false);
    };
    let current = derive_before_abilities(state, catalog, rules, attached)?;
    let Some(basic) = catalog.registries.supertypes.id_for("Basic") else {
        return Ok(false);
    };
    let Some(subtype) = catalog.registries.subtypes.id_for(land_type.oracle_name()) else {
        return Ok(false);
    };
    Ok(current.type_line.card_types.contains(
        &catalog
            .registries
            .card_types
            .id_for("Land")
            .ok_or(CharacteristicError::UnknownDefinition)?,
    ) && current.type_line.supertypes.contains(&basic)
        && current.type_line.subtypes.contains(&subtype))
}

pub(super) fn matched_permanent_group(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    source: ObjectId,
    predicate: &PermanentSetPredicate,
) -> Result<Vec<ObjectId>, CharacteristicError> {
    let colors = match predicate.color {
        Some(value) => {
            let Some(colors) = color_values(state, source, value) else {
                return Ok(Vec::new());
            };
            Some(colors)
        }
        None => None,
    };
    let mut members = Vec::new();
    for_each_selected_permanent(
        state,
        catalog,
        rules,
        source,
        predicate,
        |object, current| {
            if colors.is_none_or(|colors| {
                colors
                    .into_iter()
                    .any(|color| current.colors.contains(color))
            }) {
                members.push(object);
            }
            Ok(true)
        },
    )?;
    Ok(members)
}

fn for_each_selected_permanent(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    source: ObjectId,
    predicate: &PermanentSetPredicate,
    mut visit: impl FnMut(ObjectId, &PermanentSetCharacteristics) -> Result<bool, CharacteristicError>,
) -> Result<(), CharacteristicError> {
    let game = state
        .objects()
        .get(source)
        .ok_or(CharacteristicError::UnknownObject)?
        .game;
    let game_state = state
        .instances
        .get(game)
        .ok_or(CharacteristicError::UnknownObject)?;
    let controller = match predicate.controller {
        Some(PermanentSetController::OpponentOfSourceController) | None => None,
        Some(value) => {
            let Some(player) = controller_value(state, catalog, rules, source, value)? else {
                return Ok(());
            };
            Some(player)
        }
    };
    let source_controller =
        if predicate.controller == Some(PermanentSetController::OpponentOfSourceController) {
            source_player(state, catalog, rules, source)?
        } else {
            None
        };
    for (candidate, object) in state.objects().iter() {
        #[cfg(any(test, feature = "runtime-profiling", feature = "test-support"))]
        crate::state::profile::record_permanent_condition_candidate();
        let ObjectRole::Permanent(permanent) = &object.role else {
            continue;
        };
        if object.game != game
            || permanent.phased_out
            || (predicate.exclude_source && candidate == source)
            || (predicate.nontoken
                && object
                    .representation
                    .card_like()
                    .is_some_and(crate::state::CardLikeRepresentation::is_token))
        {
            continue;
        }
        #[cfg(any(test, feature = "runtime-profiling", feature = "test-support"))]
        crate::state::profile::record_permanent_condition_characteristics();
        let current = derive_before_abilities(state, catalog, rules, candidate)?;
        if controller.is_some_and(|player| current.controller != Some(player))
            || source_controller.is_some_and(|player| {
                current.controller.is_none_or(|candidate| {
                    !crate::state::players_are_opponents(game_state, player, candidate)
                })
            })
            || (!predicate.card_types.is_empty()
                && !predicate
                    .card_types
                    .iter()
                    .any(|ty| current.type_line.card_types.contains(ty)))
            || !predicate
                .required_supertypes
                .iter()
                .all(|ty| current.type_line.supertypes.contains(ty))
            || !predicate
                .required_subtypes
                .iter()
                .all(|ty| current.type_line.subtypes.contains(ty))
            || predicate
                .excluded_subtypes
                .iter()
                .any(|ty| current.type_line.subtypes.contains(ty))
        {
            continue;
        }
        if let Some(expansion) = predicate.original_expansion {
            if object
                .representation
                .card_like()
                .is_some_and(|card| card.face.face_down.is_some())
            {
                continue;
            }
            let definition = catalog
                .definition_for_name(current.name)
                .and_then(|definition| catalog.card(definition))
                .ok_or(CharacteristicError::UnknownDefinition)?;
            if definition
                .original_set_codes
                .binary_search(&expansion)
                .is_err()
            {
                continue;
            }
        }
        if !visit(candidate, &current)? {
            return Ok(());
        }
    }
    Ok(())
}

fn controller_value(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    source: ObjectId,
    value: PermanentSetController,
) -> Result<Option<PlayerId>, CharacteristicError> {
    match value {
        PermanentSetController::SourceController => source_player(state, catalog, rules, source),
        PermanentSetController::SourceChosenPlayer { slot } => {
            Ok(chosen_player(state, source, slot))
        }
        PermanentSetController::AttachedObjectController => {
            attached_controller::controller(state, catalog, rules, source)
        }
        PermanentSetController::OpponentOfSourceController => Ok(None),
    }
}

pub fn chosen_player(state: &MagicState, source: ObjectId, slot: u16) -> Option<PlayerId> {
    match chosen_value(state, source, CHOSEN_PLAYER_DESIGNATION, slot)? {
        TypedValue::Player(player) => Some(*player),
        _ => None,
    }
}

pub fn chosen_color(state: &MagicState, source: ObjectId, slot: u16) -> Option<ManaColor> {
    chosen_color_from_object(state, state.objects().get(source)?, slot)
}

pub(super) fn chosen_color_from_object(
    state: &MagicState,
    object: &crate::state::ObjectState,
    slot: u16,
) -> Option<ManaColor> {
    match chosen_value_from_object(state, object, CHOSEN_COLOR_DESIGNATION, slot)? {
        TypedValue::Color(color) => Some(super::runtime_color_to_mana(*color)),
        _ => None,
    }
}

pub(super) fn color_value(
    state: &MagicState,
    source: ObjectId,
    value: PermanentSetColor,
) -> Option<ManaColor> {
    match value {
        PermanentSetColor::Constant(color) => Some(color),
        PermanentSetColor::SourceChosenColor { slot } => chosen_color(state, source, slot),
        PermanentSetColor::AnyOfTwo(_, _) => None,
    }
}

pub(super) fn color_values(
    state: &MagicState,
    source: ObjectId,
    value: PermanentSetColor,
) -> Option<[ManaColor; 2]> {
    match value {
        PermanentSetColor::Constant(color) => Some([color, color]),
        PermanentSetColor::SourceChosenColor { slot } => {
            chosen_color(state, source, slot).map(|color| [color, color])
        }
        PermanentSetColor::AnyOfTwo(first, second) => Some([first, second]),
    }
}

/// The value of this kind that `object` chose as it entered (rule 607.2d).
/// `object` is a live object, or the last-known information of one that left
/// (rule 113.7a). The one choice of a kind is in slot 0.
pub fn entry_choice<'a>(
    state: &MagicState,
    object: &'a crate::state::ObjectState,
    kind: EntryValueKind,
) -> Option<&'a TypedValue> {
    let designation = match kind {
        EntryValueKind::Color
        | EntryValueKind::ColorExceptWhite
        | EntryValueKind::ColorExceptBlue
        | EntryValueKind::ColorExceptBlack
        | EntryValueKind::ColorExceptRed
        | EntryValueKind::ColorExceptGreen
        | EntryValueKind::Listed(vizier_content_magic::ListedTypes::BlackOrRed) => {
            crate::state::CHOSEN_COLOR_DESIGNATION
        }
        EntryValueKind::BasicLandType
        | EntryValueKind::Listed(vizier_content_magic::ListedTypes::IslandOrSwamp) => {
            crate::state::CHOSEN_BASIC_LAND_TYPE_DESIGNATION
        }
        EntryValueKind::CreatureType
        | EntryValueKind::Listed(vizier_content_magic::ListedTypes::Tribes) => {
            crate::state::CHOSEN_CREATURE_TYPE_DESIGNATION
        }
        EntryValueKind::CardType
        | EntryValueKind::Listed(
            vizier_content_magic::ListedTypes::SpellCardTypes
            | vizier_content_magic::ListedTypes::NoncreatureSpellCardTypes
            | vizier_content_magic::ListedTypes::NoncreatureCardTypes,
        ) => crate::state::CHOSEN_CARD_TYPE_DESIGNATION,
        EntryValueKind::CardName(_) => crate::state::CHOSEN_CARD_NAME_DESIGNATION,
        EntryValueKind::Opponent | EntryValueKind::Player | EntryValueKind::LookedAtOpponent => {
            crate::state::CHOSEN_PLAYER_DESIGNATION
        }
        EntryValueKind::AnchorWords { .. } | EntryValueKind::Parity => {
            crate::state::CHOSEN_ANCHOR_WORD_DESIGNATION
        }
        EntryValueKind::OtherCreature => crate::state::CHOSEN_OBJECT_DESIGNATION,
        // The choice gives control and records no value.
        EntryValueKind::ControllingOpponent => return None,
    };
    chosen_value_from_object(state, object, designation, 0)
}

pub(super) fn chosen_value(
    state: &MagicState,
    source: ObjectId,
    kind: DesignationKindId,
    slot: u16,
) -> Option<&TypedValue> {
    chosen_value_from_object(state, state.objects().get(source)?, kind, slot)
}

fn chosen_value_from_object<'a>(
    state: &MagicState,
    object: &'a crate::state::ObjectState,
    kind: DesignationKindId,
    slot: u16,
) -> Option<&'a TypedValue> {
    object.designations.iter().find_map(|designation| {
        (designation.kind == kind
            && designation.slot == slot
            && duration_active(state, &designation.duration))
        .then_some(&designation.value)
    })
}
