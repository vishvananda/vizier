//! Counts used by predicates on a permanent's current controller.

use vizier_core::PlayerId;

use super::{CharacteristicError, MagicState, ObjectRole};
use crate::state::{GameInstanceId, RegionScope, ZoneKind};

/// Count cards, excluding tokens, in one player's current graveyard.
///
/// # Errors
///
/// Returns an error if the game, player or graveyard is unavailable or
/// ambiguous, or if the count overflows.
pub fn graveyard_cards(
    state: &MagicState,
    game_id: GameInstanceId,
    player: PlayerId,
) -> Result<i64, CharacteristicError> {
    let game = state
        .instances
        .get(game_id)
        .ok_or(CharacteristicError::UnknownObject)?;
    if !game.players.contains_key(&player) {
        return Err(CharacteristicError::UnknownObject);
    }
    let mut graveyards = game.regions.iter().filter(|(_, region)| {
        region.kind == ZoneKind::Graveyard && region.scope == RegionScope::Player(player)
    });
    let (graveyard_id, _) = graveyards
        .next()
        .ok_or(CharacteristicError::UnknownObject)?;
    if graveyards.next().is_some() {
        return Err(CharacteristicError::UnknownObject);
    }
    vizier_engine::query_aggregate::integer(
        state.objects_in_game(game_id).collect::<Vec<_>>(),
        None,
        vizier_engine::query_aggregate::Reduction::Sum,
        |(_, object)| {
            Ok((object.location.region == graveyard_id
                && matches!(object.role, ObjectRole::ZoneCard)
                && !object.is_token())
            .then_some(1))
        },
    )
    .map_err(count_error)
}

fn count_error(
    error: vizier_engine::query_aggregate::Error<CharacteristicError>,
) -> CharacteristicError {
    match error {
        vizier_engine::query_aggregate::Error::Query(error) => error,
        vizier_engine::query_aggregate::Error::Overflow
        | vizier_engine::query_aggregate::Error::CollectionBound => {
            CharacteristicError::NumericOverflow
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_zones_and_unknown_players_are_distinct() {
        let match_id = vizier_core::MatchId([51; 16]);
        let rng = vizier_core::DeterministicRng::new(match_id, [52; 32], 0).snapshot();
        let state = MagicState::new_two_player(match_id, [PlayerId(1), PlayerId(2)], rng).unwrap();
        let game = state.active_game_id();
        for player in [PlayerId(1), PlayerId(2)] {
            assert_eq!(graveyard_cards(&state, game, player), Ok(0));
        }
        assert_eq!(
            graveyard_cards(&state, game, PlayerId(3)),
            Err(CharacteristicError::UnknownObject)
        );
    }
}
