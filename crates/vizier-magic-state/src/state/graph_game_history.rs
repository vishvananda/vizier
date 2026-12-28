use super::{
    BTreeSet, MagicState, RegionScope, StateValidationError, ZoneKind, region_scope_matches_kind,
    strictly_unique, validate_parent_chain,
};
use crate::state::GameInstanceRecord;

pub(super) fn validate_history(state: &MagicState) -> Result<(), StateValidationError> {
    for (id, record) in state.instances.records().iter() {
        if record.id() != id {
            return Err(StateValidationError::IdMismatch("game instance"));
        }
        let GameInstanceRecord::Retired(history) = record else {
            continue;
        };
        let outcomes = history
            .outcomes
            .iter()
            .map(|outcome| outcome.player)
            .collect::<BTreeSet<_>>();
        let flows = history
            .flows
            .iter()
            .map(|flow| flow.id)
            .collect::<BTreeSet<_>>();
        if id == state.root_game
            || history.completed_at.0 == 0
            || history.completed_at > history.retired_at
            || history.retired_at > state.next_event
            || history.players.len() < 2
            || !strictly_unique(&history.players)
            || history
                .players
                .iter()
                .any(|player| !state.instances.has_player(history.parent.game, *player))
            || !strictly_unique(&history.teams)
            || flows.is_empty()
            || flows.len() != history.flows.len()
            || history.flows.iter().any(|flow| flow.last_turn.0 == 0)
            || history.outcomes.len() != history.players.len()
            || outcomes != history.players.iter().copied().collect()
            || history.parent.continuation.0 == 0
            || history.parent.continuation.0 > state.next_transaction.0
            || !state
                .instances
                .has_flow(history.parent.game, history.parent.flow)
        {
            return Err(StateValidationError::InvalidGameStatus);
        }
        validate_parent_chain(state, id)?;
        for region in history.regions.values() {
            let valid_scope = match region.scope {
                RegionScope::Shared => true,
                RegionScope::Player(player) => history.players.contains(&player),
                RegionScope::Team(team) => history.teams.contains(&team),
                RegionScope::Flow(flow) => flows.contains(&flow),
            };
            if !valid_scope
                || !region_scope_matches_kind(region.kind, region.scope)
                || !strictly_unique(&region.containers)
                || (region.kind == ZoneKind::Stack && !region.containers.is_empty())
            {
                return Err(StateValidationError::InvalidRegion);
            }
        }
    }
    Ok(())
}
