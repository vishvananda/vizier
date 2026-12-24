//! What happens to unspent mana as a step or phase ends (rules 106.4 and
//! 500.5), under the rules that keep it or change its type.
//!
//! Work: the rules are read only if a pool holds mana that would empty; then
//! one pass over the live rules for each unit of mana.

use vizier_content_magic::StaticRestriction;
use vizier_core::PlayerId;
use vizier_rules::ProhibitedPlayers;

use super::MagicEngine;
use super::turn::LiveStaticRestriction;
use crate::state::{ManaKind, ManaUnit};

/// The types in the order of the rule programs.
const TYPES: [ManaKind; 6] = [
    ManaKind::White,
    ManaKind::Blue,
    ManaKind::Black,
    ManaKind::Red,
    ManaKind::Green,
    ManaKind::Colorless,
];

fn type_bit(kind: ManaKind) -> u8 {
    1 << match kind {
        ManaKind::White => 0,
        ManaKind::Blue => 1,
        ManaKind::Black => 2,
        ManaKind::Red => 3,
        ManaKind::Green => 4,
        ManaKind::Colorless => 5,
    }
}

impl MagicEngine {
    /// The pool of `player` after the mana that `empties` names has emptied.
    /// A rule that keeps a unit applies before a rule that would change what
    /// is lost. Of several rules that change its type, the oldest applies.
    pub(super) fn pool_after_emptying(
        &self,
        player: PlayerId,
        pool: &[ManaUnit],
        rules: &[LiveStaticRestriction],
        empties: impl Fn(&ManaUnit) -> bool,
    ) -> Vec<ManaUnit> {
        let query = self.rules_query();
        let binds = |live: &LiveStaticRestriction, players: ProhibitedPlayers| {
            super::prohibition::binds(query, live, players, player)
        };
        let mut kept = 0_u8;
        let mut becomes: Option<(crate::state::Timestamp, u8)> = None;
        for live in rules {
            if let StaticRestriction::KeepsUnspentMana { players, types } = live.restriction
                && binds(live, players)
            {
                kept |= types;
            } else if let StaticRestriction::UnspentManaBecomes { players, mana_type } =
                live.restriction
                && binds(live, players)
                && becomes.is_none_or(|(timestamp, _)| live.timestamp < timestamp)
            {
                becomes = Some((live.timestamp, mana_type));
            }
        }
        let changed = becomes.and_then(|(_, mana_type)| TYPES.get(usize::from(mana_type)).copied());
        pool.iter()
            .filter_map(|unit| {
                if !empties(unit) || kept & type_bit(unit.kind) != 0 {
                    return Some(unit.clone());
                }
                let mut unit = unit.clone();
                unit.kind = changed?;
                Some(unit)
            })
            .collect()
    }
}
