//! Typed setup properties; these do not manufacture game-action observations.
use super::{EditorZone, MagicEngine, PositionEditError, SemanticSetup};
use crate::game::effect_creation::ContinuousEffectContext;
use crate::state::RuleTag;
use crate::state::{
    GameInt, MagicEventKind, ObjectReference, ObjectRole, PlayerParticipation, RegionPlacement,
    RulesSource, ZoneKind,
};
use vizier_content_magic::CounterKind;
use vizier_core::{ObjectId, PlayerId};

fn nonnegative(value: GameInt) -> Result<(), PositionEditError> {
    if value.get() < 0 {
        Err(PositionEditError::InvalidProperty)
    } else {
        Ok(())
    }
}

fn playing(engine: &MagicEngine, player: PlayerId) -> Result<(), PositionEditError> {
    let player = engine
        .player(player)
        .ok_or(PositionEditError::MissingPlayer)?;
    if matches!(player.participation, PlayerParticipation::Playing) {
        Ok(())
    } else {
        Err(PositionEditError::InvalidProperty)
    }
}

pub(super) fn counter_event(
    engine: &MagicEngine,
    object: ObjectId,
    counter: CounterKind,
    value: GameInt,
) -> Result<MagicEventKind, PositionEditError> {
    nonnegative(value)?;
    let card = engine
        .state
        .active_object(object)
        .ok_or(PositionEditError::MissingObject)?;
    if !matches!(card.role, ObjectRole::ZoneCard | ObjectRole::Permanent(_))
        || card.representation.card_like().is_none()
    {
        return Err(PositionEditError::UnsupportedObject);
    }
    let kind = crate::counter_kind_id(counter);
    Ok(MagicEventKind::ObjectCounterChanged {
        object,
        kind,
        before: card.counters.get(&kind).copied().unwrap_or(GameInt::ZERO),
        after: value,
        by: None,
    })
}

pub(super) fn player_counter_event(
    engine: &MagicEngine,
    player: PlayerId,
    counter: CounterKind,
    value: GameInt,
) -> Result<MagicEventKind, PositionEditError> {
    nonnegative(value)?;
    playing(engine, player)?;
    let kind = crate::counter_kind_id(counter);
    let before = engine
        .player(player)
        .ok_or(PositionEditError::MissingPlayer)?
        .counters
        .get(&kind)
        .copied()
        .unwrap_or(GameInt::ZERO);
    Ok(MagicEventKind::PlayerCounterChanged {
        game: engine.state.active_game_id(),
        player,
        kind,
        before,
        after: value,
    })
}

pub(super) fn damage_event(
    engine: &MagicEngine,
    object: ObjectId,
    value: GameInt,
) -> Result<MagicEventKind, PositionEditError> {
    nonnegative(value)?;
    let card = engine
        .state
        .active_object(object)
        .ok_or(PositionEditError::MissingObject)?;
    let ObjectRole::Permanent(permanent) = &card.role else {
        return Err(PositionEditError::UnsupportedObject);
    };
    let before = &permanent.damage;
    let mut after = before.clone();
    after.marked = value;
    if value == GameInt::ZERO {
        after.deathtouch_sources.clear();
        after.last_marked_at = None;
    } else if value != before.marked {
        after.last_marked_at = Some(engine.state.next_event);
    }
    Ok(MagicEventKind::DamageChanged {
        object,
        before: before.clone(),
        after,
    })
}

pub(super) fn owner(
    setup: &mut SemanticSetup,
    object: ObjectId,
    player: PlayerId,
) -> Result<(), PositionEditError> {
    let engine = setup.engine();
    playing(engine, player)?;
    let card = super::ordinary_card(engine, object)?;
    let region = engine
        .active_game()
        .regions
        .get(card.location.region)
        .ok_or(PositionEditError::InvalidPosition)?;
    let destination = match region.kind {
        ZoneKind::Library => Some(EditorZone::Library(player)),
        ZoneKind::Hand => Some(EditorZone::Hand(player)),
        ZoneKind::Graveyard => Some(EditorZone::Graveyard(player)),
        ZoneKind::Battlefield | ZoneKind::Exile => None,
        ZoneKind::Stack | ZoneKind::Command | ZoneKind::Ante => {
            return Err(PositionEditError::UnsupportedObject);
        }
    };
    if engine.owner(object) == Some(player) {
        return Ok(());
    }
    let events = crate::game::object_owner::mutations(&engine.state, object, player)
        .ok_or(PositionEditError::UnsupportedObject)?;
    setup
        .stage(events)
        .map_err(|_| PositionEditError::InvalidPosition)?;
    if let Some(destination) = destination {
        let event = super::move_event(setup.engine(), object, destination, RegionPlacement::Top)?;
        setup
            .stage(vec![event])
            .map_err(|_| PositionEditError::InvalidPosition)?;
    }
    Ok(())
}

pub(super) fn controller_event(
    engine: &MagicEngine,
    object: ObjectId,
    player: PlayerId,
) -> Result<MagicEventKind, PositionEditError> {
    playing(engine, player)?;
    let card = engine
        .state
        .active_object(object)
        .ok_or(PositionEditError::MissingObject)?;
    if !matches!(card.role, ObjectRole::Permanent(_)) {
        return Err(PositionEditError::UnsupportedObject);
    }
    let effect_id = engine
        .state
        .effects()
        .next_ids_with_limit(1, crate::game::MAXIMUM_LIVE_ARENA_ENTRIES)
        .map_err(|_| PositionEditError::Bounds)?[0];
    let reference = ObjectReference::Live(object);
    let context = ContinuousEffectContext {
        color_words: None,
        source_object: &reference,
        duration_source: &reference,
        controller: player,
        provenance_program: vizier_content_magic::ProgramId::from_index(u32::MAX),
    };
    let MagicEventKind::EffectCreated(mut effect) = engine
        .rules_query()
        .controller_effect(effect_id, context, object, player)
    else {
        return Err(PositionEditError::InvalidPosition);
    };
    // An authored control effect belongs to setup, not to a fabricated spell
    // or player. It still uses the ordinary control layer and exact incarnation.
    effect.source = RulesSource::Rule(RuleTag(104));
    effect.controller = None;
    Ok(MagicEventKind::EffectCreated(effect))
}
