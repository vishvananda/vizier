use super::{
    hash_dense_arena, hash_end_reason, hash_game_status, hash_instance_with_day_night, hash_len,
    hash_outcomes, hash_player_ids, hash_region_scope, hash_zone,
};
use crate::state::hash_key::StateHasher;

#[cfg(feature = "test-support")]
pub fn hash_instance_record<H: StateHasher>(
    hash: &mut H,
    record: &crate::state::GameInstanceRecord,
) {
    hash_instance_record_with_day_night(hash, record, true);
}

pub(in crate::state) fn hash_instance_record_with_day_night<H: StateHasher>(
    hash: &mut H,
    record: &crate::state::GameInstanceRecord,
    day_night: bool,
) {
    match record {
        crate::state::GameInstanceRecord::Live(game) => {
            hash_instance_with_day_night(hash, game.state(), day_night);
        }
        crate::state::GameInstanceRecord::Retired(history) => {
            hash.u32(history.id.index());
            hash.tag(1);
            hash.u32(history.parent.game.index());
            hash.value(&history.parent.flow);
            hash.u64(history.parent.continuation.0);
            hash_game_status(hash, &record.status());
            hash.event(history.completed_at);
            hash_outcomes(hash, &history.outcomes);
            hash_end_reason(hash, history.reason);
            hash_player_ids(hash, &history.players);
            hash_len(hash, history.teams.len());
            for team in &history.teams {
                hash.u32(team.0);
            }
            hash_dense_arena(hash, &history.regions, |hash, region| {
                hash_zone(hash, region.kind);
                hash_region_scope(hash, region.scope);
                hash_len(hash, region.containers.len());
                for container in &region.containers {
                    hash.value(container);
                }
            });
            hash_len(hash, history.flows.len());
            for flow in &history.flows {
                hash.value(&flow.id);
                hash.u64(flow.last_turn.0);
            }
        }
    }
}
