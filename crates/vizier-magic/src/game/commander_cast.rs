use super::{MagicEngine, in_flight::InFlightSubject};
use crate::state::{GameInt, ObjectState, ZoneKind, commander};
use vizier_core::{ObjectId, PlayerId};

fn command_card(engine: &MagicEngine, object: ObjectId) -> Option<&ObjectState> {
    let game = engine.state.active_instance();
    let object = engine.state.objects().get(object)?;
    (object.game == game.id
        && object.location.container.is_none()
        && game.regions.get(object.location.region)?.kind == ZoneKind::Command)
        .then_some(object)
}

pub(super) fn can_cast(engine: &MagicEngine, player: PlayerId, object: ObjectId) -> bool {
    command_card(engine, object).is_some_and(|card| commander::is_commander(&engine.state, card))
        && engine.owner(object) == Some(player)
}

pub(super) fn blocks_cast(engine: &MagicEngine, player: PlayerId, object: ObjectId) -> bool {
    command_card(engine, object).is_some() && !can_cast(engine, player, object)
}

pub(super) fn castable_cards(
    engine: &MagicEngine,
    player: PlayerId,
) -> impl Iterator<Item = ObjectId> + '_ {
    engine
        .state
        .active_instance()
        .regions
        .values()
        .iter()
        .filter(|region| region.kind == ZoneKind::Command)
        .flat_map(|region| region.loose_objects.iter().copied())
        .filter(move |&object| can_cast(engine, player, object))
}

/// The casts from the command zone of the commander cards of this object.
pub(super) fn casts(engine: &MagicEngine, object: ObjectId) -> Option<u32> {
    let state = engine.state.objects().get(object)?;
    let game = engine.state.active_instance();
    u32::try_from(commander::casts_of(&engine.state, game, state)?).ok()
}

pub(super) fn tax(
    engine: &MagicEngine,
    subject: InFlightSubject,
    caster: Option<PlayerId>,
) -> GameInt {
    let (InFlightSubject::Cast(id) | InFlightSubject::CastBack(id)) = subject else {
        return GameInt::ZERO;
    };
    let (Some(card), Some(caster)) = (
        command_card(engine, id),
        caster.or_else(|| engine.owner(id)),
    ) else {
        return GameInt::ZERO;
    };
    let history = &engine.state.active_instance().commander_history;
    let casts = commander::components(&engine.state, card)
        .map(|(id, _)| i64::from(history.casts(id, caster)))
        .sum::<i64>();
    GameInt::new(2 * casts)
}
