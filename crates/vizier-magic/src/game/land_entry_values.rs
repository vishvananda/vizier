//! Land plays share the ordered, fenced as-entry value decision with spells.
use super::command::faulted;
use super::in_flight::{InFlightAction, InFlightStage, InFlightSubject};
use super::{EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::cardpack::EntryValueChoice;
use crate::state::DesignationState;
use vizier_content_magic::FaceDefId;
use vizier_core::{ObjectId, PlayerId};

pub(super) fn choices(
    engine: &MagicEngine,
    object: ObjectId,
    face: Option<FaceDefId>,
    player: PlayerId,
) -> Option<Vec<EntryValueChoice>> {
    let definition = engine.card_definition(object)?;
    if let Some(face) = face {
        let card = engine.pack.catalog().card(definition)?;
        if card.layout != vizier_content_magic::Layout::ModalDfc
            || !card.faces.contains(&face)
            || !engine.pack.is_land_face(face)
        {
            return None;
        }
    } else if !engine.pack.is_land(definition) {
        return None;
    }
    let abilities = engine
        .rules_query()
        .land_entry_abilities(object, player, face)
        .ok()?;
    Some(engine.pack.entry_value_choices(&abilities))
}

pub(super) fn valid(engine: &MagicEngine, cursor: &InFlightAction) -> bool {
    let InFlightSubject::PlayLand(object) = cursor.subject else {
        return false;
    };
    let player = cursor.decision_player;
    let authorized = if cursor.evaluation.is_some() {
        super::resolution_evaluation::exile_play::land_entry_parent(engine, cursor, object)
            .is_some()
    } else if super::controlled_play::land::entry_context(engine, cursor).is_some() {
        true
    } else {
        cursor.meta.player == player
            && engine.priority_holder() == Some(player)
            && engine.sorcery_timing(player)
            && engine.can_play_card_from_hand_or_exile(object, player)
    };
    matches!(cursor.stage, InFlightStage::EntryValues(_))
        && authorized
        && engine.card_definition(object).is_some_and(|definition| {
            engine.original_expansion_action_allowed(definition) == Ok(true)
        })
        && engine.land_play_allowed(player)
        && engine.players_can_play_lands() == Ok(true)
        && engine.lands_can_enter_battlefield() == Ok(true)
        && choices(engine, object, cursor.cast_face, player).is_some()
}

pub(super) fn start(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    face: Option<FaceDefId>,
) -> MagicOutcome {
    let Some(choices) = choices(engine, object, face, meta.player) else {
        return faulted(EngineFault::AbilityDefinition);
    };
    let cursor =
        match InFlightAction::for_land_entry_values(&engine.state, meta, meta.player, object, face)
        {
            Ok(cursor) => cursor,
            Err(error) => return faulted(error),
        };
    super::entry_values::advance(engine, meta, cursor, Vec::new(), &choices)
}

pub(super) fn commit(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    face: Option<FaceDefId>,
    designations: Vec<DesignationState>,
) -> MagicOutcome {
    engine.commit_land_entry(meta, object, face, designations)
}

pub(super) fn validate_cursor(
    engine: &MagicEngine,
    cursor: &InFlightAction,
) -> Result<(), EngineFault> {
    valid(engine, cursor)
        .then_some(())
        .ok_or(EngineFault::InvalidInFlightCast)
}

/// A land play publicly announces just its source, never the rest of its hand.
pub(super) fn announced(engine: &MagicEngine) -> Option<ObjectId> {
    let cursor = engine.in_flight.as_ref()?;
    let InFlightSubject::PlayLand(object) = cursor.subject else {
        return None;
    };
    (cursor.address == engine.rules_query().address()
        && matches!(cursor.stage, InFlightStage::EntryValues(_)))
    .then_some(object)
}
