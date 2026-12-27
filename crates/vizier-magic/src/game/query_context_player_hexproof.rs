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
        // Shroud stops each controller, hexproof only an opponent (rules
        // 702.11b and 702.18a).
        if !crate::game::loss::has_restriction(
            *self,
            target,
            &StaticRestriction::ControllerHasShroud,
        )
        .is_ok_and(|present| !present)
        {
            return false;
        }
        !self.players_are_opponents(source_controller, target)
            || !self.has_player_hexproof(target)
            || crate::game::loss::has_restriction(
                *self,
                source_controller,
                &StaticRestriction::ControllerIgnoresOpponentsHexproof,
            )
            .is_ok_and(|present| present)
    }

    /// Whether `player` has hexproof, by a rule of their own or by a rule
    /// that gives it to every player. A rule that cannot be read counts.
    fn has_player_hexproof(&self, player: PlayerId) -> bool {
        let own = crate::game::loss::has_restriction(
            *self,
            player,
            &StaticRestriction::ControllerHasHexproof,
        );
        let each = self.live_static_restrictions().map(|rules| {
            rules
                .iter()
                .any(|rule| rule.restriction == StaticRestriction::PlayersHaveHexproof)
        });
        !(own.is_ok_and(|present| !present) && each.is_ok_and(|present| !present))
    }
}
