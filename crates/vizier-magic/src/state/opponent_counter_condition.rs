use super::GameInstanceState;
use vizier_content_magic::OpponentCounterThreshold;
use vizier_core::PlayerId;

pub(crate) fn holds(
    game: &GameInstanceState,
    controller: PlayerId,
    condition: OpponentCounterThreshold,
) -> bool {
    let kind = crate::game::source_counter::kind_id(condition.counter);
    game.players.iter().any(|(player, record)| {
        matches!(record.participation, super::PlayerParticipation::Playing)
            && super::players_are_opponents(game, controller, *player)
            && record
                .counters
                .get(&kind)
                .is_some_and(|count| count.get() >= i64::from(condition.count))
    })
}
