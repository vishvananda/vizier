//! CR 106.12 and 602.2. The activation belongs to the player paying
//! the tap cost. The permanent keeps its controller and owner.
#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_content_magic::{
    AbilityDefinition, ActivationAuthority, ActivationSourceDisposition, PermanentType,
    StaticRestriction,
};
use vizier_core::{ObjectId, PlayerId};

use super::super::query::RulesQuery;
use super::super::turn::LiveStaticRestriction;

/// The decoder currently admits a single permanent type and payment
/// combination. Multiple grants of that permission are redundant.
pub(super) fn for_player(
    player: PlayerId,
    rules: &[LiveStaticRestriction],
) -> Option<(PermanentType, u8)> {
    rules.iter().find_map(|rule| {
        if let StaticRestriction::TapOthersForMana {
            permanent,
            payments,
        } = rule.restriction
            && rule.fixed_player == Some(player)
        {
            Some((permanent, payments))
        } else {
            None
        }
    })
}

pub(super) fn applies(
    query: RulesQuery<'_>,
    source: ObjectId,
    player: PlayerId,
    kind: PermanentType,
    ability: &AbilityDefinition,
) -> bool {
    super::is_mana_ability(ability)
        && ability.activation.as_ref().is_some_and(|cost| {
            cost.taps_source
                && cost.authority == ActivationAuthority::Controller
                // A permission to tap does not grant control for a sacrifice.
                && cost.source_disposition != ActivationSourceDisposition::Sacrifice
        })
        && query
            .controller(source)
            .is_some_and(|controller| controller != player)
        && query.object_has_permanent_type(source, kind) == Ok(true)
}

impl RulesQuery<'_> {
    pub(in crate::game) fn other_mana_permission(
        self,
        player: PlayerId,
        source: ObjectId,
        ability: &AbilityDefinition,
    ) -> Option<u8> {
        if self.magic_state().effects().is_empty() || !super::is_mana_ability(ability) {
            return None;
        }
        let rules = self.live_static_restrictions().ok()?;
        let (kind, payments) = for_player(player, &rules)?;
        applies(self, source, player, kind, ability).then_some(payments)
    }
}
