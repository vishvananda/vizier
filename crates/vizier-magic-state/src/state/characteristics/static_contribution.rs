use std::collections::BTreeMap;

use super::land_types::apply_basic_land_type;
use vizier_content_magic::{CharacteristicCount, DefinitionCatalog, ManaColor, StaticOperation};
use vizier_core::{CheckedI64, ObjectId, PlayerId};

use super::{
    CharacteristicEffectOperation, CharacteristicError, CharacteristicQuery, CharacteristicRules,
    CurrentCharacteristics, MatchingStaticContribution, PermanentSetCharacteristics,
    PowerToughnessDelta, apply_scaled_delta, card_owner, derive_before_power_toughness,
    matching_static_contributions_for_scope,
    static_matching::{LayersRead, MatchingScope},
};
use crate::state::{CHOSEN_BASIC_LAND_TYPE_DESIGNATION, Timestamp, TypedValue, duration_active};
use crate::state::{MagicState, ObjectRole, RegionScope, StaticContributionSourceScope, ZoneKind};

#[path = "static_ability_layer.rs"]
mod ability_layer;
#[path = "static_contribution_attached_aura_equipment.rs"]
mod attached_aura_equipment;
#[path = "static_grant_sources.rs"]
mod static_grant_sources;
pub use static_grant_sources::{graveyard_materials, sources as grant_sources};
#[path = "static_contribution_bushido.rs"]
mod bushido;
#[path = "static_contribution_color.rs"]
pub(super) mod color;
#[path = "static_contribution_condition.rs"]
mod condition;
#[path = "static_contribution_graveyard_abilities.rs"]
mod graveyard_abilities;
#[path = "static_contribution_graveyard_card_types.rs"]
mod graveyard_card_types;
#[path = "static_contribution_graveyard_cards.rs"]
mod graveyard_cards;
#[path = "static_contribution_hand_size.rs"]
pub(super) mod hand_size;
#[path = "static_contribution_material_abilities.rs"]
mod material_abilities;
#[path = "static_contribution_noops.rs"]
mod noops;
#[path = "static_contribution_opponent_counter.rs"]
mod opponent_counter;
#[path = "static_contribution_selected_characteristics.rs"]
mod selected_characteristics;
#[path = "static_contribution_spell_cards.rs"]
mod spell_cards;
#[path = "static_type_layer.rs"]
mod type_layer;
#[path = "static_value_scaled.rs"]
mod value_scaled;
pub(super) use type_layer::{is_type_operation, paired_constant_base_program};
pub(super) use value_scaled::{counted as scaled_count, define as define_by_value, value_of};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Phase {
    Control,
    Name,
    LandType,
    Animation,
    Color,
    Ability,
    Modifier,
}

pub(super) fn apply_lingering_effect_operation(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    operation: CharacteristicEffectOperation,
    object: ObjectId,
    current: &mut CurrentCharacteristics,
) -> Result<bool, CharacteristicError> {
    match operation {
        CharacteristicEffectOperation::AddCardType { card_type } => {
            if let Err(index) = current.type_line.card_types.binary_search(&card_type) {
                current.type_line.card_types.insert(index, card_type);
            }
        }
        CharacteristicEffectOperation::RemoveAllAbilities => {
            current.abilities.clear();
            current.keywords.clear();
        }
        CharacteristicEffectOperation::SetPowerToughnessToManaValue => {
            let mana_value = permanent_mana_value(state, catalog, object)?;
            current.power = Some(mana_value);
            current.toughness = Some(mana_value);
        }
        _ => return Ok(false),
    }
    Ok(true)
}

#[cfg(feature = "test-support")]
pub fn assert_graveyard_ability_copy_contract() {
    super::static_monarch_control::tests::monarch_control_tracks_the_unique_designated_player();
    graveyard_abilities::assert_copy_filter_contract();
    color::tests::additive_color_preserves_existing_colors_and_reports_changes();
}

pub fn object_characteristic_count(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    source: ObjectId,
    selector: CharacteristicCount,
) -> Result<CheckedI64, CharacteristicError> {
    if selector == CharacteristicCount::AttachedAurasAndEquipment {
        return attached_aura_equipment::count(state, catalog, rules, source);
    }
    if selector == CharacteristicCount::AttachedEquipment {
        return attached_aura_equipment::count_equipment(state, catalog, rules, source);
    }
    match selector {
        CharacteristicCount::OwnBushidoValue => {
            return bushido::count(state, catalog, rules, source);
        }
        CharacteristicCount::OwnColors => {
            // Layer 5 is complete before layer 7 reads it (rule 613.1).
            let own = derive_before_power_toughness(state, catalog, rules, source)?;
            return Ok(CheckedI64::new(i64::from(own.colors.bits().count_ones())));
        }
        CharacteristicCount::OwnManaSymbols(_)
        | CharacteristicCount::ControllerGraveyardManaSymbols(_)
        | CharacteristicCount::ControllerPermanentManaSymbols(_) => {
            return super::mana_symbols::count(state, catalog, rules, source, selector);
        }
        CharacteristicCount::SourceControllerMonocolor(color) => {
            let colors = super::vivid::filtered_colors_for_source(
                state,
                catalog,
                rules,
                source,
                |colors| colors.bits().is_power_of_two(),
            )?;
            return Ok(CheckedI64::new(i64::from(colors.contains(color))));
        }
        CharacteristicCount::SourceControllerColors
        | CharacteristicCount::SourceControllerColor(_) => {
            let colors = super::vivid::colors_for_source(state, catalog, rules, source)?;
            return Ok(CheckedI64::new(match selector {
                CharacteristicCount::SourceControllerColor(color) => {
                    i64::from(colors.contains(color))
                }
                _ => i64::from(colors.bits().count_ones()),
            }));
        }
        CharacteristicCount::CraftedMaterialColors
        | CharacteristicCount::CraftedMaterialColor(_) => {
            let colors = crate::state::craft::colors(state, catalog, rules, source)?;
            return Ok(CheckedI64::new(match selector {
                CharacteristicCount::CraftedMaterialColor(color) => {
                    i64::from(colors.contains(color))
                }
                _ => i64::from(colors.bits().count_ones()),
            }));
        }
        CharacteristicCount::AllGraveyardCreatureCards => {
            return graveyard_cards::count(state, catalog, rules, source, "Creature");
        }
        CharacteristicCount::SourceControllerGraveyardCreatureCards => {
            return spell_cards::count_types(state, catalog, rules, source, &["Creature"]);
        }
        CharacteristicCount::AllGraveyardArtifactCards => {
            return graveyard_cards::count(state, catalog, rules, source, "Artifact");
        }
        CharacteristicCount::AllGraveyardCardTypes => {
            return graveyard_card_types::count(state, catalog, rules, source);
        }
        _ => {}
    }
    if selector == CharacteristicCount::SourceControllerGraveyardCards {
        return spell_cards::count_all(state, catalog, rules, source);
    }
    if selector == CharacteristicCount::SourceControllerGraveyardInstantOrSorceryCards {
        return spell_cards::count(state, catalog, rules, source);
    }
    if selector == CharacteristicCount::AllGraveyardCards {
        return all_graveyard_cards(state, source);
    }
    if selector == CharacteristicCount::SourceControllerBasicLandTypes {
        return super::count_for_source(state, catalog, rules, source);
    }
    let current = derive_before_power_toughness(state, catalog, rules, source)?;
    let source_player = current.controller.or_else(|| card_owner(state, source));
    if !matches!(
        selector,
        CharacteristicCount::BattlefieldCreaturesNamedSource
            | CharacteristicCount::ChosenPlayerCreatures
            | CharacteristicCount::ActivePlayerChosenColorNontokenPermanents
    ) && source_player.is_none()
    {
        return Err(CharacteristicError::UnknownEffectSelector);
    }
    if selector == CharacteristicCount::OpponentsWhiteNontokenPermanentsAndGraveyardCards {
        let game = state
            .objects()
            .get(source)
            .ok_or(CharacteristicError::UnknownObject)?
            .game;
        return opponents_white_count(
            state,
            catalog,
            rules,
            game,
            source_player.ok_or(CharacteristicError::UnknownEffectSelector)?,
        );
    }
    if selector == CharacteristicCount::ActivePlayerChosenColorNontokenPermanents {
        let object = state
            .objects()
            .get(source)
            .ok_or(CharacteristicError::UnknownObject)?;
        return active_player_chosen_color_count(state, catalog, rules, object);
    }
    if selector == CharacteristicCount::SourceControllerHandSize {
        return hand_size::count(state, source, source_player);
    }
    battlefield_characteristic_count(
        state,
        catalog,
        rules,
        source,
        &current,
        source_player,
        selector,
    )
}

pub fn opponents_white_count(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    source_game: crate::state::GameInstanceId,
    source_player: PlayerId,
) -> Result<CheckedI64, CharacteristicError> {
    let game = state
        .instances
        .get(source_game)
        .ok_or(CharacteristicError::UnknownObject)?;
    let mut count = 0_usize;
    for (candidate_id, candidate_state) in state.objects_in_game(source_game) {
        let region = game
            .regions
            .get(candidate_state.location.region)
            .ok_or(CharacteristicError::UnknownObject)?;
        if candidate_state.is_token() {
            continue;
        }
        let candidate = match &candidate_state.role {
            ObjectRole::Permanent(permanent)
                if region.kind == ZoneKind::Battlefield && !permanent.phased_out =>
            {
                let current = derive_before_power_toughness(state, catalog, rules, candidate_id)?;
                if !current.controller.is_some_and(|player| {
                    crate::state::players_are_opponents(game, source_player, player)
                }) {
                    continue;
                }
                current
            }
            ObjectRole::ZoneCard if region.kind == ZoneKind::Graveyard => {
                let RegionScope::Player(player) = region.scope else {
                    continue;
                };
                if !crate::state::players_are_opponents(game, source_player, player) {
                    continue;
                }
                derive_before_power_toughness(state, catalog, rules, candidate_id)?
            }
            ObjectRole::Permanent(_)
            | ObjectRole::ZoneCard
            | ObjectRole::Spell(_)
            | ObjectRole::StackAbility(_)
            | ObjectRole::InherentAbility(_)
            | ObjectRole::Emblem { .. } => continue,
        };
        if candidate.colors.contains(ManaColor::White) {
            count = count
                .checked_add(1)
                .ok_or(CharacteristicError::NumericOverflow)?;
        }
    }
    i64::try_from(count)
        .map(CheckedI64::new)
        .map_err(|_| CharacteristicError::NumericOverflow)
}

pub fn active_player_chosen_color_count(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    source: &crate::state::ObjectState,
) -> Result<CheckedI64, CharacteristicError> {
    let source_game = source.game;
    let active = state
        .active_or_enclosing_flow(source_game)
        .and_then(|flow| flow.flow().turn.player.active())
        .ok_or(CharacteristicError::UnknownObject)?;
    let chosen = super::permanent_condition::chosen_color_from_object(state, source, 0)
        .ok_or(CharacteristicError::UnknownEffectSelector)?;
    let game = state
        .instances
        .get(source_game)
        .ok_or(CharacteristicError::UnknownObject)?;
    let mut count = 0_usize;
    for (candidate_id, candidate_state) in state.objects().iter() {
        if candidate_state.game != source_game {
            continue;
        }
        let region = game
            .regions
            .get(candidate_state.location.region)
            .ok_or(CharacteristicError::UnknownObject)?;
        let ObjectRole::Permanent(permanent) = &candidate_state.role else {
            continue;
        };
        if region.kind != ZoneKind::Battlefield
            || permanent.phased_out
            || candidate_state
                .representation
                .card_like()
                .is_some_and(crate::state::CardLikeRepresentation::is_token)
        {
            continue;
        }
        let candidate = derive_before_power_toughness(state, catalog, rules, candidate_id)?;
        if candidate.controller == Some(active) && candidate.colors.contains(chosen) {
            count = count
                .checked_add(1)
                .ok_or(CharacteristicError::NumericOverflow)?;
        }
    }
    i64::try_from(count)
        .map(CheckedI64::new)
        .map_err(|_| CharacteristicError::NumericOverflow)
}

fn battlefield_characteristic_count(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    source: ObjectId,
    source_current: &PermanentSetCharacteristics,
    source_player: Option<PlayerId>,
    selector: CharacteristicCount,
) -> Result<CheckedI64, CharacteristicError> {
    #[cfg(any(test, feature = "runtime-profiling", feature = "test-support"))]
    crate::state::profile::record_characteristic_count_scan(state.objects().len());
    let creature = catalog.registries.card_types.id_for("Creature");
    let artifact = catalog.registries.card_types.id_for("Artifact");
    let enchantment = catalog.registries.card_types.id_for("Enchantment");
    let wall = catalog.registries.subtypes.id_for("Wall");
    let printed_land_type = match selector {
        CharacteristicCount::SourceControllerSwamps | CharacteristicCount::OpponentsSwamps => {
            Some(vizier_content_magic::BasicLandType::Swamp)
        }
        CharacteristicCount::SourceControllerForests
        | CharacteristicCount::SourceControllerOrAttackingDefenderForests => {
            Some(vizier_content_magic::BasicLandType::Forest)
        }
        _ => None,
    };
    let land_subtype = if let Some(printed) = printed_land_type {
        let source = super::derive_without_static(state, catalog, rules, source)?;
        let effective = super::substitute_basic_land_type(printed, &source.text_substitutions);
        catalog.registries.subtypes.id_for(effective.oracle_name())
    } else {
        None
    };
    let land = catalog.registries.card_types.id_for("Land");
    let snow = catalog.registries.supertypes.id_for("Snow");
    let counted_player = match selector {
        CharacteristicCount::SourceControllerOrAttackingDefenderForests => {
            defending_player_for_attacker(state, source).or(source_player)
        }
        // With no entry choice recorded the source counts nothing, which keeps
        // the definition well-defined outside the battlefield.
        CharacteristicCount::ChosenPlayerCreatures => {
            match crate::state::chosen_player(state, source, 0) {
                Some(chosen) => Some(chosen),
                None => return Ok(CheckedI64::new(0)),
            }
        }
        _ => source_player,
    };
    let mut count = 0_usize;
    let source_game = state
        .objects()
        .get(source)
        .ok_or(CharacteristicError::UnknownObject)?
        .game;
    let game = state
        .instances
        .get(source_game)
        .ok_or(CharacteristicError::UnknownObject)?;
    for (candidate_id, candidate_state) in state.objects().iter() {
        if candidate_state.game != source_game {
            continue;
        }
        let ObjectRole::Permanent(permanent) = &candidate_state.role else {
            continue;
        };
        if permanent.phased_out {
            continue;
        }
        let candidate = derive_before_power_toughness(state, catalog, rules, candidate_id)?;
        let matches = match selector {
            CharacteristicCount::BattlefieldCreaturesNamedSource => {
                candidate_state
                    .representation
                    .card_like()
                    .is_some_and(|card| card.face.face_down.is_none())
                    && creature.is_some_and(|kind| candidate.type_line.card_types.contains(&kind))
                    && candidate.name == source_current.name
            }
            CharacteristicCount::OtherCreaturesSharingCreatureType => {
                let creature_types = rules
                    .rule_host()
                    .map_or(&[][..], crate::StateRuleHost::creature_types);
                candidate_id != source
                    && creature.is_some_and(|kind| candidate.type_line.card_types.contains(&kind))
                    && source_current.type_line.subtypes.iter().any(|subtype| {
                        creature_types.contains(subtype)
                            && candidate.type_line.subtypes.contains(subtype)
                    })
            }
            CharacteristicCount::OtherControlledCreaturesSharingName => {
                let source_face_up = state
                    .objects()
                    .get(source)
                    .and_then(|object| object.representation.card_like())
                    .is_some_and(|card| card.face.face_down.is_none());
                candidate_id != source
                    && source_face_up
                    && candidate.controller == source_player
                    && candidate_state
                        .representation
                        .card_like()
                        .is_some_and(|card| card.face.face_down.is_none())
                    && creature.is_some_and(|kind| candidate.type_line.card_types.contains(&kind))
                    && candidate.name == source_current.name
            }
            CharacteristicCount::SourceControllerCreatures => {
                candidate.controller == source_player
                    && creature.is_some_and(|kind| candidate.type_line.card_types.contains(&kind))
            }
            CharacteristicCount::SourceControllerNonWallCreatures => {
                candidate.controller == source_player
                    && creature.is_some_and(|kind| candidate.type_line.card_types.contains(&kind))
                    && wall.is_none_or(|wall| !candidate.type_line.subtypes.contains(&wall))
            }
            CharacteristicCount::SourceControllerSwamps => {
                candidate.controller == source_player
                    && land_subtype
                        .is_some_and(|subtype| candidate.type_line.subtypes.contains(&subtype))
            }
            CharacteristicCount::SourceControllerLands => {
                candidate.controller == source_player
                    && land.is_some_and(|land| candidate.type_line.card_types.contains(&land))
            }
            CharacteristicCount::SourceControllerForests => {
                candidate.controller == source_player
                    && land_subtype
                        .is_some_and(|subtype| candidate.type_line.subtypes.contains(&subtype))
            }
            CharacteristicCount::SourceControllerSnowLands => {
                candidate.controller == source_player
                    && land.is_some_and(|land| candidate.type_line.card_types.contains(&land))
                    && snow.is_some_and(|snow| candidate.type_line.supertypes.contains(&snow))
            }
            CharacteristicCount::SourceControllerOrAttackingDefenderForests => {
                candidate.controller == counted_player
                    && land_subtype
                        .is_some_and(|subtype| candidate.type_line.subtypes.contains(&subtype))
            }
            CharacteristicCount::ChosenPlayerCreatures => {
                candidate.controller == counted_player
                    && creature.is_some_and(|kind| candidate.type_line.card_types.contains(&kind))
            }
            CharacteristicCount::SourceControllerEnchantments => {
                candidate.controller == source_player
                    && enchantment
                        .is_some_and(|kind| candidate.type_line.card_types.contains(&kind))
            }
            CharacteristicCount::SourceControllerArtifacts => {
                candidate.controller == source_player
                    && artifact.is_some_and(|kind| candidate.type_line.card_types.contains(&kind))
            }
            CharacteristicCount::OpponentsArtifacts => {
                candidate
                    .controller
                    .zip(source_player)
                    .is_some_and(|(candidate, source)| {
                        crate::state::players_are_opponents(game, source, candidate)
                    })
                    && artifact.is_some_and(|kind| candidate.type_line.card_types.contains(&kind))
            }
            CharacteristicCount::OwnManaSymbols(_)
            | CharacteristicCount::ControllerGraveyardManaSymbols(_)
            | CharacteristicCount::ControllerPermanentManaSymbols(_)
            | CharacteristicCount::SourceControllerColors
            | CharacteristicCount::SourceControllerColor(_)
            | CharacteristicCount::SourceControllerMonocolor(_)
            | CharacteristicCount::CraftedMaterialColors
            | CharacteristicCount::CraftedMaterialColor(_)
            | CharacteristicCount::SourceControllerBasicLandTypes
            | CharacteristicCount::SourceControllerHandSize
            | CharacteristicCount::AllGraveyardCreatureCards
            | CharacteristicCount::AllGraveyardArtifactCards
            | CharacteristicCount::AllGraveyardCards
            | CharacteristicCount::AllGraveyardCardTypes
            | CharacteristicCount::SourceControllerGraveyardCreatureCards
            | CharacteristicCount::SourceControllerGraveyardCards
            | CharacteristicCount::AttachedAurasAndEquipment
            | CharacteristicCount::AttachedEquipment
            | CharacteristicCount::OwnColors
            | CharacteristicCount::OwnBushidoValue
            | CharacteristicCount::SourceControllerGraveyardInstantOrSorceryCards => {
                unreachable!("handled above")
            }
            CharacteristicCount::OpponentsSwamps => {
                candidate
                    .controller
                    .zip(source_player)
                    .is_some_and(|(candidate, source)| {
                        crate::state::players_are_opponents(game, source, candidate)
                    })
                    && land_subtype
                        .is_some_and(|subtype| candidate.type_line.subtypes.contains(&subtype))
            }
            CharacteristicCount::OpponentsWhiteNontokenPermanentsAndGraveyardCards
            | CharacteristicCount::ActivePlayerChosenColorNontokenPermanents
            | CharacteristicCount::ManaSpentToCast => false,
        };
        if matches {
            count = count
                .checked_add(1)
                .ok_or(CharacteristicError::NumericOverflow)?;
        }
    }
    i64::try_from(count)
        .map(CheckedI64::new)
        .map_err(|_| CharacteristicError::NumericOverflow)
}

fn all_graveyard_cards(
    state: &MagicState,
    source: ObjectId,
) -> Result<CheckedI64, CharacteristicError> {
    #[cfg(any(test, feature = "runtime-profiling", feature = "test-support"))]
    crate::state::profile::record_characteristic_count_scan(state.objects().len());
    let source_game = state
        .objects()
        .get(source)
        .ok_or(CharacteristicError::UnknownObject)?
        .game;
    let Some(game) = state.instances.get(source_game) else {
        return Err(CharacteristicError::UnknownObject);
    };
    let mut count = 0_usize;
    for (_, candidate) in state.objects().iter() {
        if candidate.game == source_game
            && matches!(&candidate.role, ObjectRole::ZoneCard)
            && game
                .regions
                .get(candidate.location.region)
                .is_some_and(|region| region.kind == ZoneKind::Graveyard)
        {
            count = count
                .checked_add(1)
                .ok_or(CharacteristicError::NumericOverflow)?;
        }
    }
    checked_count(count)
}

pub fn other_battlefield_subtype_count(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    source: ObjectId,
    subtype: &str,
) -> Result<CheckedI64, CharacteristicError> {
    #[cfg(any(test, feature = "runtime-profiling", feature = "test-support"))]
    crate::state::profile::record_characteristic_count_scan(state.objects().len());
    let subtype = catalog
        .registries
        .subtypes
        .id_for(subtype)
        .ok_or(CharacteristicError::UnknownEffectSelector)?;
    let source_game = state
        .objects()
        .get(source)
        .ok_or(CharacteristicError::UnknownObject)?
        .game;
    let mut count = 0_usize;
    for (candidate_id, candidate_state) in state.objects().iter() {
        let ObjectRole::Permanent(permanent) = &candidate_state.role else {
            continue;
        };
        if candidate_state.game != source_game || candidate_id == source || permanent.phased_out {
            continue;
        }
        let candidate = derive_before_power_toughness(state, catalog, rules, candidate_id)?;
        if candidate.type_line.subtypes.contains(&subtype) {
            count = count
                .checked_add(1)
                .ok_or(CharacteristicError::NumericOverflow)?;
        }
    }
    checked_count(count)
}

fn checked_count(count: usize) -> Result<CheckedI64, CharacteristicError> {
    i64::try_from(count)
        .map(CheckedI64::new)
        .map_err(|_| CharacteristicError::NumericOverflow)
}

pub fn defending_player_for_attacker(state: &MagicState, source: ObjectId) -> Option<PlayerId> {
    state
        .instances
        .get(state.objects().get(source)?.game)?
        .flows
        .iter()
        .filter_map(|(_, flow)| flow.combat.as_ref())
        .flat_map(|combat| combat.attackers.iter())
        .find(|attacker| attacker.attacker == source && attacker.current_defender.is_some())
        .map(|attacker| attacker.defending_player)
}

pub(super) fn apply(
    query: &mut CharacteristicQuery<'_>,
    object: ObjectId,
    current: &mut CurrentCharacteristics,
    effects: &[super::layer_order::ApplicableEffectPart<'_>],
    include_retained: bool,
) -> Result<(), CharacteristicError> {
    apply_through_phase(
        query,
        object,
        current,
        Phase::Modifier..=Phase::Modifier,
        None,
        Some(effects),
        include_retained,
    )
    .map(drop)
}

pub(super) fn apply_controller_since(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    object: ObjectId,
    current: &mut CurrentCharacteristics,
    controlled_since: Option<&mut Timestamp>,
) -> Result<(), CharacteristicError> {
    apply_through_phase(
        &mut CharacteristicQuery::reference(state, catalog, rules),
        object,
        current,
        Phase::Control..=Phase::Control,
        controlled_since,
        None,
        true,
    )
    .map(drop)
}

pub(super) fn apply_before_abilities(
    query: &mut CharacteristicQuery<'_>,
    object: ObjectId,
    current: &mut CurrentCharacteristics,
    effects: &[super::layer_order::ApplicableEffectPart<'_>],
) -> Result<(), CharacteristicError> {
    apply_through_phase(
        query,
        object,
        current,
        Phase::Control..=Phase::Color,
        None,
        Some(effects),
        true,
    )
    .map(drop)
}

pub(super) fn apply_earlier<'a>(
    query: &mut CharacteristicQuery<'a>,
    object: ObjectId,
    current: &mut CurrentCharacteristics,
    effects: &[super::layer_order::ApplicableEffectPart<'_>],
    include_retained: bool,
) -> Result<Vec<MatchingStaticContribution<'a>>, CharacteristicError> {
    let game = query
        .state
        .objects()
        .get(object)
        .ok_or(CharacteristicError::UnknownObject)?
        .game;
    if !query.state.has_static_contribution_sources(
        game,
        query.catalog,
        query.rules,
        StaticContributionSourceScope::BeforePowerToughness,
    )? {
        type_layer::apply_resolved(query, object, current, effects)?;
        color::apply_layer(query, object, current, &[], &[], effects)?;
        ability_layer::apply(query, object, current, &[], Some(effects))?;
        return Ok(Vec::new());
    }
    apply_through_phase(
        query,
        object,
        current,
        Phase::Control..=Phase::Ability,
        None,
        Some(effects),
        include_retained,
    )
}

fn apply_through_phase<'a>(
    query: &mut CharacteristicQuery<'a>,
    object: ObjectId,
    current: &mut CurrentCharacteristics,
    phases: std::ops::RangeInclusive<Phase>,
    mut controlled_since: Option<&mut Timestamp>,
    deferred_effects: Option<&[super::layer_order::ApplicableEffectPart<'_>]>,
    include_retained: bool,
) -> Result<Vec<MatchingStaticContribution<'a>>, CharacteristicError> {
    let (state, catalog, rules) = (query.state, query.catalog, query.rules);
    let (first_phase, last_phase) = phases.into_inner();
    let scope = MatchingScope {
        sources: if last_phase == Phase::Modifier {
            StaticContributionSourceScope::All
        } else {
            StaticContributionSourceScope::BeforePowerToughness
        },
        include_retained,
        // A granted ability exists from layer 6 (rule 613.1f).
        granted: last_phase >= Phase::Ability,
        defer_keywords: first_phase <= Phase::Ability && last_phase >= Phase::Ability,
        layers: if last_phase == Phase::Control {
            LayersRead::Control
        } else {
            LayersRead::Any
        },
    };
    let mut contributions =
        matching_static_contributions_for_scope(state, catalog, rules, object, current, scope)?;
    if contributions.is_empty() && deferred_effects.is_none() {
        if first_phase <= Phase::Ability
            && last_phase >= Phase::Ability
            && (super::suspect::timestamp(state, object).is_some()
                || super::rules_grants::riot_timestamp(state, object).is_some()
                || state.objects().get(object).is_some_and(|object| {
                    crate::state::perpetual::ability_changes(&object.designations)
                        .next()
                        .is_some()
                }))
            && state.has_static_contribution_sources(
                query
                    .state
                    .objects()
                    .get(object)
                    .ok_or(CharacteristicError::UnknownObject)?
                    .game,
                catalog,
                rules,
                StaticContributionSourceScope::BeforePowerToughness,
            )?
        {
            ability_layer::apply(query, object, current, &[], None)?;
        }
        return Ok(Vec::new());
    }
    let mut continuations = type_layer::Continuations::default();
    for phase in [
        Phase::Control,
        Phase::Name,
        Phase::LandType,
        Phase::Animation,
        Phase::Color,
        Phase::Ability,
        Phase::Modifier,
    ] {
        if phase < first_phase || phase == Phase::Animation {
            continue;
        }
        if phase == Phase::LandType {
            contributions = type_layer::apply(
                query,
                object,
                current,
                scope,
                contributions,
                &mut continuations,
                deferred_effects.unwrap_or_default(),
            )?;
            continue;
        }
        if phase == Phase::Ability {
            continuations.bind_ability_removals(&mut contributions);
            ability_layer::apply(query, object, current, &contributions, deferred_effects)?;
            if phase == last_phase {
                break;
            }
            // The later layers read the keywords that this one left.
            let after = MatchingScope {
                defer_keywords: false,
                ..scope
            };
            contributions = matching_static_contributions_for_scope(
                state, catalog, rules, object, current, after,
            )?;
            continue;
        }
        let changed = if phase == Phase::Control {
            super::static_monarch_control::apply_in_timestamp_order(
                query,
                object,
                current,
                &contributions,
                controlled_since.as_deref_mut(),
            )?
        } else if phase == Phase::Color {
            color::apply_layer(
                query,
                object,
                current,
                &contributions,
                &continuations.land_colors,
                deferred_effects.unwrap_or_default(),
            )?
        } else {
            let mut changed = false;
            for contribution in &contributions {
                changed |= apply_one(query, object, current, phase, contribution)?;
            }
            changed
        };
        if phase == last_phase {
            break;
        }
        if changed {
            contributions = matching_static_contributions_for_scope(
                state, catalog, rules, object, current, scope,
            )?;
        }
    }
    Ok(continuations.locked_bases)
}

impl MatchingStaticContribution<'_> {
    /// The order in which contributions apply. One printed ability that
    /// takes abilities away and grants one has two abilities with the same
    /// timestamp and ordinal, and the grant applies last (rule 613.1f).
    pub(super) fn order_key(&self) -> (super::Timestamp, ObjectId, (u32, bool, usize, usize)) {
        let (ability, contribution, operation) = self.source_position;
        let grants = matches!(self.operation, StaticOperation::GrantAbility { .. });
        let position = (ability, grants, contribution, operation);
        (self.timestamp, self.source, position)
    }

    pub(super) fn condition_holds(
        &self,
        query: &mut CharacteristicQuery<'_>,
    ) -> Result<bool, CharacteristicError> {
        let Some(condition) = &self.condition else {
            return Ok(true);
        };
        // A change of layers 1 to 5 waits for what its condition depends on.
        if let Some(value) = super::early_conditions::answer(query, self, condition.as_ref())? {
            return Ok(value);
        }
        query.condition_holds(self.source, condition.as_ref())
    }
}

/// Count separate static grants of one ability. Characteristic ability IDs are
/// unique for snapshots, while simultaneous granted triggers retain each source.
pub fn grant_instance_count(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    object: ObjectId,
    ability: vizier_content_magic::AbilityDefId,
) -> Result<usize, CharacteristicError> {
    Ok(grant_sources(state, catalog, rules, object, ability)?.len())
}

fn apply_land_type(
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    current: &mut CurrentCharacteristics,
    land_type: vizier_content_magic::BasicLandType,
) -> Result<bool, CharacteristicError> {
    let (subtype, mana_ability) = rules
        .basic_land_types
        .get(&land_type)
        .copied()
        .ok_or(CharacteristicError::UnknownAbility)?;
    apply_basic_land_type(catalog, current, subtype, mana_ability);
    Ok(true)
}

fn apply_basic_land_mana_replacement(
    catalog: &DefinitionCatalog,
    current: &mut CurrentCharacteristics,
    from: vizier_content_magic::BasicLandType,
    to: vizier_content_magic::ManaColor,
) -> Result<bool, CharacteristicError> {
    let subtype = catalog
        .registries
        .subtypes
        .id_for(from.oracle_name())
        .ok_or(CharacteristicError::UnknownEffectSelector)?;
    if !current.type_line.subtypes.contains(&subtype) {
        return Ok(false);
    }
    current.mana_replacements.push((from, to));
    Ok(true)
}

fn apply_basic_land_animation(
    catalog: &DefinitionCatalog,
    current: &mut CurrentCharacteristics,
) -> Result<bool, CharacteristicError> {
    let creature = catalog
        .registries
        .card_types
        .id_for("Creature")
        .ok_or(CharacteristicError::UnknownEffectSelector)?;
    if let Err(index) = current.type_line.card_types.binary_search(&creature) {
        current.type_line.card_types.insert(index, creature);
    }
    Ok(true)
}

fn apply_noncreature_artifact_animation(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    object: ObjectId,
    current: &mut CurrentCharacteristics,
    defer_base_setting: bool,
) -> Result<bool, CharacteristicError> {
    let creature = catalog
        .registries
        .card_types
        .id_for("Creature")
        .ok_or(CharacteristicError::UnknownEffectSelector)?;
    let Err(index) = current.type_line.card_types.binary_search(&creature) else {
        return Ok(false);
    };
    current.type_line.card_types.insert(index, creature);
    if !defer_base_setting {
        let mana_value = permanent_mana_value(state, catalog, object)?;
        current.power = Some(mana_value);
        current.toughness = Some(mana_value);
    }
    Ok(true)
}

pub(super) fn apply_one(
    query: &mut CharacteristicQuery<'_>,
    object: ObjectId,
    current: &mut CurrentCharacteristics,
    phase: Phase,
    contribution: &MatchingStaticContribution<'_>,
) -> Result<bool, CharacteristicError> {
    if !condition::holds(query, phase, contribution)?
        || phase == Phase::Modifier
            && !super::static_source_abilities::keeps_contribution(query, contribution)?
    {
        return Ok(false);
    }
    apply_active_contribution(query, object, current, phase, contribution)
}

include!("static_active_contribution.rs");

pub(super) fn apply_selected_supertype(
    catalog: &DefinitionCatalog,
    current: &mut CurrentCharacteristics,
    supertype: vizier_content_magic::Supertype,
    add: bool,
) -> Result<bool, CharacteristicError> {
    let supertype = catalog
        .registries
        .supertypes
        .id_for(supertype.oracle_name())
        .ok_or(CharacteristicError::UnknownEffectSelector)?;
    if add {
        if let Err(index) = current.type_line.supertypes.binary_search(&supertype) {
            current.type_line.supertypes.insert(index, supertype);
            return Ok(true);
        }
    } else if let Ok(index) = current.type_line.supertypes.binary_search(&supertype) {
        current.type_line.supertypes.remove(index);
        return Ok(true);
    }
    Ok(false)
}

fn apply_selected_keyword(
    current: &mut CurrentCharacteristics,
    keyword: Option<vizier_content_magic::KeywordAbilityId>,
    add: bool,
) -> Result<bool, CharacteristicError> {
    let keyword = keyword.ok_or(CharacteristicError::UnknownAbility)?;
    match (add, current.keywords.binary_search(&keyword)) {
        (true, Err(index)) => {
            current.keywords.insert(index, keyword);
            Ok(true)
        }
        (false, Ok(index)) => {
            current.keywords.remove(index);
            Ok(true)
        }
        (true, Ok(_)) | (false, Err(_)) => Ok(false),
    }
}

fn apply_source_counter_power_toughness(
    state: &MagicState,
    current: &mut CurrentCharacteristics,
    source: ObjectId,
    operation: &StaticOperation,
) -> Result<bool, CharacteristicError> {
    match operation {
        StaticOperation::ModifyPowerToughnessBySourceCounters {
            counter,
            power,
            toughness,
        } => apply_object_counter_modifier(state, current, source, *counter, *power, *toughness),
        _ => unreachable!("only source-counter modifiers call this helper"),
    }
}

fn apply_nonbasic_land_type(
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    current: &mut CurrentCharacteristics,
    land_type: vizier_content_magic::BasicLandType,
) -> Result<bool, CharacteristicError> {
    let basic = catalog
        .registries
        .supertypes
        .id_for("Basic")
        .ok_or(CharacteristicError::UnknownEffectSelector)?;
    if current.type_line.supertypes.contains(&basic) {
        return Ok(false);
    }
    apply_land_type(catalog, rules, current, land_type)
}

fn apply_defined_power_toughness(
    query: &CharacteristicQuery<'_>,
    current: &mut CurrentCharacteristics,
    contribution: &MatchingStaticContribution<'_>,
    power: Option<&vizier_content_magic::CharacteristicExpression>,
    toughness: Option<&vizier_content_magic::CharacteristicExpression>,
) -> Result<bool, CharacteristicError> {
    let mut values = BTreeMap::new();
    if let Some(power) = power {
        current.power = Some(super::evaluate_characteristic_expression(
            query.state,
            query.catalog,
            query.rules,
            contribution.source,
            power,
            &mut values,
        )?);
    }
    if let Some(toughness) = toughness {
        current.toughness = Some(super::evaluate_characteristic_expression(
            query.state,
            query.catalog,
            query.rules,
            contribution.source,
            toughness,
            &mut values,
        )?);
    }
    Ok(true)
}

fn apply_power_toughness_modifier(
    catalog: &DefinitionCatalog,
    current: &mut CurrentCharacteristics,
    power: i64,
    toughness: i64,
    keyword: Option<vizier_content_magic::GrantedKeyword>,
) -> Result<bool, CharacteristicError> {
    apply_scaled_delta(
        current,
        PowerToughnessDelta {
            power: CheckedI64::new(power),
            toughness: CheckedI64::new(toughness),
        },
        CheckedI64::new(1),
    )?;
    if let Some(keyword) = keyword {
        let keyword = catalog
            .registries
            .keywords
            .id_for(keyword.oracle_name())
            .ok_or(CharacteristicError::UnknownAbility)?;
        if let Err(index) = current.keywords.binary_search(&keyword) {
            current.keywords.insert(index, keyword);
        }
    }
    Ok(true)
}

/// Scale the modifier by the counters of one object: the source of the
/// ability, or the affected object itself.
pub(super) fn apply_object_counter_modifier(
    state: &MagicState,
    current: &mut CurrentCharacteristics,
    holder: ObjectId,
    counter: vizier_content_magic::CounterKind,
    power: i64,
    toughness: i64,
) -> Result<bool, CharacteristicError> {
    let count = state
        .objects()
        .get(holder)
        .ok_or(CharacteristicError::UnknownObject)?
        .counters
        .get(&crate::counter_kind::kind_id(counter))
        .copied()
        .unwrap_or(CheckedI64::ZERO);
    apply_scaled_delta(
        current,
        PowerToughnessDelta {
            power: CheckedI64::new(power),
            toughness: CheckedI64::new(toughness),
        },
        count,
    )?;
    Ok(true)
}

fn apply_attached_basic_land_power_toughness(
    query: &mut CharacteristicQuery<'_>,
    current: &mut CurrentCharacteristics,
    contribution: &MatchingStaticContribution<'_>,
    land_type: vizier_content_magic::BasicLandType,
) -> Result<bool, CharacteristicError> {
    let (state, catalog, rules) = (query.state, query.catalog, query.rules);
    let game = state
        .objects()
        .get(contribution.source)
        .ok_or(CharacteristicError::UnknownObject)?
        .game;
    let count = controller_basic_land_count(
        state,
        catalog,
        rules,
        game,
        contribution.source_controller,
        land_type,
    )?;
    let toughness = count
        .checked_add(1)
        .ok_or(CharacteristicError::NumericOverflow)?
        / 2;
    apply_scaled_delta(
        current,
        PowerToughnessDelta {
            power: CheckedI64::new(count / 2),
            toughness: CheckedI64::new(toughness),
        },
        CheckedI64::new(1),
    )?;
    Ok(true)
}

fn apply_attached_snow_land_power_toughness(
    query: &CharacteristicQuery<'_>,
    object: ObjectId,
    current: &mut CurrentCharacteristics,
) -> Result<bool, CharacteristicError> {
    let (state, catalog, rules) = (query.state, query.catalog, query.rules);
    let controller = current
        .controller
        .ok_or(CharacteristicError::UnknownObject)?;
    let counted_player = defending_player_for_attacker(state, object).unwrap_or(controller);
    let game = state
        .objects()
        .get(object)
        .ok_or(CharacteristicError::UnknownObject)?
        .game;
    let x = controlled_snow_land_count(state, catalog, rules, game, counted_player)?;
    let current_toughness = current.toughness.map_or(0, CheckedI64::get);
    let y = x.min(
        current_toughness
            .checked_sub(1)
            .ok_or(CharacteristicError::NumericOverflow)?,
    );
    let power = x
        .checked_neg()
        .ok_or(CharacteristicError::NumericOverflow)?;
    let toughness = y
        .checked_neg()
        .ok_or(CharacteristicError::NumericOverflow)?;
    apply_scaled_delta(
        current,
        PowerToughnessDelta {
            power: CheckedI64::new(power),
            toughness: CheckedI64::new(toughness),
        },
        CheckedI64::new(1),
    )?;
    Ok(true)
}

pub fn controlled_snow_land_count(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    game: crate::state::GameInstanceId,
    controller: PlayerId,
) -> Result<i64, CharacteristicError> {
    #[cfg(any(test, feature = "runtime-profiling", feature = "test-support"))]
    crate::state::profile::record_characteristic_count_scan(state.objects().len());
    let land = catalog
        .registries
        .card_types
        .id_for("Land")
        .ok_or(CharacteristicError::UnknownEffectSelector)?;
    let snow = catalog
        .registries
        .supertypes
        .id_for("Snow")
        .ok_or(CharacteristicError::UnknownEffectSelector)?;
    let mut count = 0_usize;
    for (candidate_id, candidate_state) in state.objects_in_game(game) {
        let crate::state::ObjectRole::Permanent(permanent) = &candidate_state.role else {
            continue;
        };
        if permanent.phased_out {
            continue;
        }
        let candidate = derive_before_power_toughness(state, catalog, rules, candidate_id)?;
        if candidate.controller == Some(controller)
            && candidate.type_line.card_types.contains(&land)
            && candidate.type_line.supertypes.contains(&snow)
        {
            count = count
                .checked_add(1)
                .ok_or(CharacteristicError::NumericOverflow)?;
        }
    }
    i64::try_from(count).map_err(|_| CharacteristicError::NumericOverflow)
}

fn grant_ability(
    catalog: &DefinitionCatalog,
    current: &mut CurrentCharacteristics,
    contribution: &MatchingStaticContribution<'_>,
    ordinal: u32,
) -> Result<bool, CharacteristicError> {
    let source = catalog
        .ability(contribution.source_ability)
        .ok_or(CharacteristicError::UnknownAbility)?;
    let granted = catalog
        .ability_on_owner(source.owner, ordinal)
        .and_then(|ability| catalog.ability(ability))
        .ok_or(CharacteristicError::UnknownAbility)?;
    if !current.abilities.contains(&granted.id) {
        current.abilities.push(granted.id);
        current.abilities.sort_unstable();
    }
    Ok(true)
}

fn apply_chosen_basic_land_type(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    source: ObjectId,
    current: &mut CurrentCharacteristics,
) -> Result<bool, CharacteristicError> {
    let Some(source) = state.objects().get(source) else {
        return Ok(false);
    };
    let mut chosen = [None, None];
    for designation in &source.designations {
        if designation.kind != CHOSEN_BASIC_LAND_TYPE_DESIGNATION
            || !duration_active(state, &designation.duration)
        {
            continue;
        }
        if let TypedValue::BasicLandType(land_type) = designation.value
            && let Some(slot) = chosen.get_mut(usize::from(designation.slot))
        {
            *slot = Some(land_type);
        }
    }
    let Some(first) = chosen[0] else {
        return Ok(false);
    };
    let Some(second) = chosen[1] else {
        return apply_land_type(catalog, rules, current, first);
    };
    let Some(basic) = catalog.registries.supertypes.id_for("Basic") else {
        return Err(CharacteristicError::UnknownEffectSelector);
    };
    let Some(from_subtype) = catalog.registries.subtypes.id_for(first.oracle_name()) else {
        return Err(CharacteristicError::UnknownEffectSelector);
    };
    if !current.type_line.supertypes.contains(&basic)
        || !current.type_line.subtypes.contains(&from_subtype)
    {
        return Ok(false);
    }
    super::land_types::apply_basic_land_word(catalog, rules, current, first, second);
    current
        .text_substitutions
        .push(super::TextWordSubstitution::BasicLandType {
            from: first,
            to: second,
        });
    Ok(true)
}

/// The mana value of a permanent as the layers read it (rules 202.3a and
/// 202.3b). A copy has the copied cost and a token its own. Work: a constant
/// number of catalog reads.
pub(super) fn permanent_mana_value(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    object: ObjectId,
) -> Result<CheckedI64, CharacteristicError> {
    let card = state
        .objects()
        .get(object)
        .and_then(|object| object.representation.card_like())
        .ok_or(CharacteristicError::NoCardCharacteristics)?;
    if card.face.face_down.is_some() {
        return Ok(CheckedI64::ZERO);
    }
    let unknown = CharacteristicError::UnknownFace;
    let of_cost = |cost| catalog.cost_mana_value(cost, 0).ok_or(unknown);
    let of_face = |face| catalog.face_mana_value(face, 0).ok_or(unknown);
    let value = if let Some(copy) = &card.copy {
        copy.copiable
            .mana_cost
            .map(of_cost)
            .transpose()?
            .unwrap_or(0)
    } else if let crate::state::CardSubstrate::Token { definition, .. } =
        &card.top_component().substrate
    {
        of_cost(catalog.token(*definition).ok_or(unknown)?.mana_cost)?
    } else {
        of_face(card.face.face)?
    };
    Ok(CheckedI64::new(value))
}

fn controller_basic_land_count(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    game: crate::state::GameInstanceId,
    controller: vizier_core::PlayerId,
    land_type: vizier_content_magic::BasicLandType,
) -> Result<i64, CharacteristicError> {
    #[cfg(any(test, feature = "runtime-profiling", feature = "test-support"))]
    crate::state::profile::record_characteristic_count_scan(state.objects().len());
    let land = catalog
        .registries
        .card_types
        .id_for("Land")
        .ok_or(CharacteristicError::UnknownEffectSelector)?;
    let subtype = catalog
        .registries
        .subtypes
        .id_for(land_type.oracle_name())
        .ok_or(CharacteristicError::UnknownEffectSelector)?;
    let mut count = 0_usize;
    for (candidate_id, candidate_state) in state.objects_in_game(game) {
        let crate::state::ObjectRole::Permanent(permanent) = &candidate_state.role else {
            continue;
        };
        if permanent.phased_out {
            continue;
        }
        let candidate = derive_before_power_toughness(state, catalog, rules, candidate_id)?;
        if candidate.controller == Some(controller)
            && candidate.type_line.card_types.contains(&land)
            && candidate.type_line.subtypes.contains(&subtype)
        {
            count = count
                .checked_add(1)
                .ok_or(CharacteristicError::NumericOverflow)?;
        }
    }
    i64::try_from(count).map_err(|_| CharacteristicError::NumericOverflow)
}

fn remove_all_abilities(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    object: ObjectId,
    current: &mut CurrentCharacteristics,
    contribution: &MatchingStaticContribution<'_>,
) -> Result<bool, CharacteristicError> {
    let before_static = super::derive_without_static(state, catalog, rules, object)?;
    let creature = catalog
        .registries
        .card_types
        .id_for("Creature")
        .ok_or(CharacteristicError::UnknownEffectSelector)?;
    if contribution.excludes_creatures && before_static.type_line.card_types.contains(&creature) {
        return Ok(false);
    }
    let changed = !current.abilities.is_empty() || !current.keywords.is_empty();
    current.abilities.clear();
    current.keywords.clear();
    current.landwalk_land_types.clear();
    current.landwalk_snow_land_types.clear();
    Ok(changed)
}
