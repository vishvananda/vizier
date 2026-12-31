//! CR 509.1b: intrinsic limits on how many creatures block an attacker.
use super::MagicEngine;
use crate::state::{AttackerAssignment, BandId, BlockStatus, CombatState};
use std::collections::BTreeMap;
use vizier_content_magic::StaticRestriction;
use vizier_core::{EventSeq, ObjectId, PlayerId};

pub(super) fn maximum(engine: &MagicEngine, attacker: ObjectId) -> Option<usize> {
    engine
        .static_restrictions(attacker)
        .and_then(|restrictions| {
            restrictions
                .contains(&StaticRestriction::CantBeBlockedByMoreThanOne)
                .then_some(1)
        })
}

/// Zero blockers is always permitted. Restrictions combine by the strongest minimum.
pub(super) fn minimum(engine: &MagicEngine, attacker: ObjectId, defender: PlayerId) -> usize {
    let rules = engine.static_restrictions(attacker).unwrap_or_default();
    let minimum = if rules.contains(&StaticRestriction::CantBeBlockedExceptByThreeOrMore) {
        3
    } else if engine.object_has_keyword(attacker, "Menace") {
        2
    } else {
        1
    };
    if !rules.contains(&StaticRestriction::BlockedOnlyByAll) {
        return minimum;
    }
    // CR 509.1a already limits a block to distinct creatures of this defender.
    // Count even tapped creatures and those forbidden to block (CR 509.1b).
    let all = super::query::active_permanents(&engine.state, crate::state::verifying_memos())
        .filter(|object| {
            engine.controller(*object) == Some(defender) && engine.is_current_creature(*object)
        })
        .count();
    minimum.max(all)
}

pub(super) fn count_allowed(count: usize, minimum: usize) -> bool {
    count == 0 || count >= minimum
}

/// Each blocker has one declaration, with distinct attackers after band expansion.
pub(super) fn declaration_allowed(engine: &MagicEngine, combat: &CombatState) -> bool {
    let mut counts = BTreeMap::<_, usize>::new();
    for block in &combat.blockers {
        for attacker in &block.attackers {
            *counts.entry((*attacker, block.controller)).or_default() += 1;
        }
    }
    counts.into_iter().all(|((attacker, defender), count)| {
        count_allowed(count, minimum(engine, attacker, defender))
            && maximum(engine, attacker).is_none_or(|maximum| count <= maximum)
    })
}

/// Resolve defenders and whole bands in declaration order for a batch of blocks.
pub(super) struct AttackIndex<'a> {
    assignments: BTreeMap<ObjectId, &'a AttackerAssignment>,
    bands: BTreeMap<BandId, Vec<ObjectId>>,
}

impl<'a> AttackIndex<'a> {
    pub(super) fn new(combat: &'a CombatState) -> Self {
        let mut assignments = BTreeMap::new();
        let mut bands = BTreeMap::<_, Vec<_>>::new();
        for attack in &combat.attackers {
            assignments.insert(attack.attacker, attack);
            if let Some(band) = attack.band {
                bands.entry(band).or_default().push(attack.attacker);
            }
        }
        Self { assignments, bands }
    }

    pub(super) fn get(&self, attacker: ObjectId) -> Option<(PlayerId, &[ObjectId])> {
        let attack = self.assignments.get(&attacker)?;
        let members = match attack.band {
            Some(band) => self.bands[&band].as_slice(),
            None => std::slice::from_ref(&attack.attacker),
        };
        Some((attack.defending_player, members))
    }

    /// Blocking any member costs the same as blocking its entire band.
    pub(super) fn groups(&self) -> impl Iterator<Item = &[ObjectId]> {
        self.assignments
            .values()
            .filter(|attack| attack.band.is_none())
            .map(|attack| std::slice::from_ref(&attack.attacker))
            .chain(self.bands.values().map(Vec::as_slice))
    }
}

/// CR 509.1h. A declared blocker can leave during payment. Record which
/// remaining attackers became blocked before filtering out departed blockers.
pub(super) fn mark_blocked(combat: &mut CombatState, event: EventSeq) {
    if combat.blockers.is_empty() {
        return;
    }
    let mut attacks = combat
        .attackers
        .iter_mut()
        .map(|attack| (attack.attacker, &mut attack.block_status))
        .collect::<BTreeMap<_, _>>();
    for block in &mut combat.blockers {
        block.declared_at = event;
        block.attackers.retain(|attacker| {
            let Some(status) = attacks.get_mut(attacker) else {
                return false;
            };
            **status = BlockStatus::BecameBlocked { event };
            true
        });
    }
}
