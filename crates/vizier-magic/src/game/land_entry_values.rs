//! Land plays share the ordered, fenced as-entry value decision with spells.
use super::command::faulted;
use super::in_flight::{InFlightAction, InFlightStage, InFlightSubject};
use super::{EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::cardpack::{EntryPayment, EntryValueChoice};
use crate::state::{CopyState, DesignationState, ObjectReference, TypedValue};
use vizier_content_magic::FaceDefId;
use vizier_core::{ObjectId, PlayerId};

/// The questions of a land play, in order: the object that the land copies,
/// then the questions of the abilities that it enters with. `chosen` holds the
/// answers so far.
pub(super) fn choices(
    engine: &MagicEngine,
    object: ObjectId,
    face: Option<FaceDefId>,
    player: PlayerId,
    chosen: &[Option<TypedValue>],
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
    let query = engine.rules_query();
    let abilities = query.land_entry_abilities(object, player, face).ok()?;
    if super::copy_entry::land_candidates(engine, object, player, &abilities)
        .ok()?
        .is_none()
    {
        let mut choices = engine.pack.entry_value_choices(&abilities);
        let last = tap_order(engine, object, face, player, &abilities, &choices, chosen).ok()?;
        choices.extend(last);
        return Some(choices);
    }
    let mut choices = vec![EntryValueChoice::CopySource];
    let copy = chosen_copy(engine, object, face, player, chosen).ok()?;
    let entering = copy
        .as_ref()
        .map_or(&abilities[..], |copy| &copy.copiable.abilities);
    choices.extend(engine.pack.entry_value_choices(entering));
    let last = tap_order(engine, object, face, player, entering, &choices, chosen).ok()?;
    choices.extend(last);
    Some(choices)
}

/// The question which effect applies last to a land that one says untapped
/// and another tapped. `None` asks nothing. A game without such a rule
/// reads the live rules once. The answers so far say which offers of the land
/// were paid: a paid offer leaves no own effect that says tapped.
fn tap_order(
    engine: &MagicEngine,
    object: ObjectId,
    face: Option<FaceDefId>,
    player: PlayerId,
    abilities: &[vizier_content_magic::AbilityDefId],
    choices: &[EntryValueChoice],
    chosen: &[Option<TypedValue>],
) -> Result<Option<EntryValueChoice>, EngineFault> {
    let query = engine.rules_query();
    let entrant = super::entry_restriction::Entrant::Move {
        object,
        copy: None,
        face,
    };
    let open = query.entry_tap_order_open(player, entrant, || {
        let paid = choices
            .iter()
            .enumerate()
            .filter(|(_, choice)| matches!(choice, EntryValueChoice::Payment(_)))
            .map(|(index, _)| chosen.get(index).is_some_and(Option::is_some))
            .collect::<Vec<_>>();
        Ok(
            query.intrinsic_enters_tapped_selected_face(object, face, player)?
                || super::entry_payment::own_tapped(engine, player, abilities, &paid)?,
        )
    })?;
    Ok(open.then_some(EntryValueChoice::Payment(EntryPayment::TappedLast)))
}

/// The copy that the first answer chose.
pub(super) fn chosen_copy(
    engine: &MagicEngine,
    object: ObjectId,
    face: Option<FaceDefId>,
    player: PlayerId,
    chosen: &[Option<TypedValue>],
) -> Result<Option<CopyState>, EngineFault> {
    let Some(Some(TypedValue::Object(ObjectReference::Live(source)))) = chosen.first() else {
        return Ok(None);
    };
    let query = engine.rules_query();
    let abilities = query.land_entry_abilities(object, player, face)?;
    if super::copy_entry::land_candidates(engine, object, player, &abilities)?.is_none() {
        return Ok(None);
    }
    super::copy_entry::land_copy(engine, object, player, &abilities, *source).map(Some)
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
            && super::exile_play_permission::land_origin_allowed(engine, player, object)
    };
    matches!(cursor.stage, InFlightStage::EntryValues(_))
        && authorized
        && engine.card_definition(object).is_some_and(|definition| {
            engine.original_expansion_action_allowed(definition) == Ok(true)
        })
        && engine.land_play_allowed(player)
        && !engine.described_land_prohibited(player, object, cursor.cast_face)
        && engine.players_can_play_lands() == Ok(true)
        && engine.lands_can_enter_battlefield() == Ok(true)
        && choices(engine, object, cursor.cast_face, player, &[]).is_some()
}

pub(super) fn start(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    face: Option<FaceDefId>,
) -> MagicOutcome {
    let Some(choices) = choices(engine, object, face, meta.player, &[]) else {
        return faulted(EngineFault::AbilityDefinition);
    };
    if choices.is_empty() && engine.in_flight.is_none() {
        return commit(engine, meta, object, face, Vec::new(), None);
    }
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
    copy: Option<&CopyState>,
) -> MagicOutcome {
    engine.commit_land_entry(meta, object, face, designations, copy)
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
