use super::super::command::ConditionalZoneMovePlan;
use super::{
    DrawInstruction, MagicEventKind, PlayerId, RandomDiscardInstruction, SpellResolutionPlan,
    ZoneChangeRequest,
};

#[derive(Default)]
pub(in crate::game) struct InstantResolutionEffects {
    pub(in crate::game) mutations: Vec<MagicEventKind>,
    pub(in crate::game) after: Vec<MagicEventKind>,
    pub(in crate::game) before_zone_change_batches: Vec<Vec<ZoneChangeRequest>>,
    pub(in crate::game) conditional_zone_moves: Vec<ConditionalZoneMovePlan>,
    pub(in crate::game) library_edits: Vec<crate::state::LibraryEdit>,
    pub(in crate::game) draws: Vec<DrawInstruction>,
    pub(in crate::game) random_discards: Vec<RandomDiscardInstruction>,
    pub(in crate::game) requests: Vec<ZoneChangeRequest>,
}

pub(super) fn push_draw(plan: &mut SpellResolutionPlan, player: PlayerId, count: i64) {
    if count != 0 {
        plan.draws.push(DrawInstruction {
            player,
            count,
            observation: None,
        });
    }
}

impl super::MagicEngine {
    pub(in crate::game) fn next_player(&self, player: PlayerId) -> PlayerId {
        let ring = &self.active_game().player_ring;
        let index = ring
            .iter()
            .position(|candidate| *candidate == player)
            .expect("player ring");
        (1..=ring.len())
            .map(|offset| ring[(index + offset) % ring.len()])
            .find(|candidate| {
                self.player(*candidate).is_some_and(|state| {
                    matches!(
                        state.participation,
                        crate::state::PlayerParticipation::Playing
                    )
                })
            })
            .expect("at least one participating player")
    }

    pub(in crate::game) fn legal_defenders(&self, attacker: PlayerId) -> Vec<PlayerId> {
        let attackers_team = self
            .active_game()
            .teams
            .values()
            .find_map(|team| team.members.contains(&attacker).then_some(team.id));
        self.rules_query()
            .participating_players_iter()
            .filter(|candidate| {
                if *candidate == attacker {
                    return false;
                }
                self.active_game()
                    .teams
                    .values()
                    .find(|team| team.members.contains(candidate))
                    .is_none_or(|team| Some(team.id) != attackers_team)
            })
            .collect()
    }
}
