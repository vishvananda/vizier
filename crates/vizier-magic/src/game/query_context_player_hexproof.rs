//! Player hexproof applies at the same targeting boundary as permanent hexproof.
use super::RulesQuery;
use vizier_content_magic::StaticRestriction;
use vizier_core::PlayerId;

impl RulesQuery<'_> {
    pub(in crate::game) fn allows_player_targeting(
        &self,
        target: PlayerId,
        source_controller: PlayerId,
    ) -> bool {
        if crate::game::rule_query_effect::player_has_rule(
            *self,
            target,
            crate::game::rule_query_effect::PLAYER_PROTECTION_FROM_EVERYTHING,
        ) {
            return false;
        }
        !self.players_are_opponents(source_controller, target)
            || crate::game::loss::has_restriction(
                *self,
                target,
                &StaticRestriction::ControllerHasHexproof,
            )
            .is_ok_and(|present| !present)
    }
}
