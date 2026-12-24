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

/// Zero blockers is always permitted; restrictions combine by the strongest minimum.
pub(super) fn minimum(engine: &MagicEngine, attacker: ObjectId) -> usize {
    if engine
        .static_restrictions(attacker)
        .is_some_and(|rules| rules.contains(&StaticRestriction::CantBeBlockedExceptByThreeOrMore))
    {
        3
    } else if engine.object_has_keyword(attacker, "Menace") {
        2
    } else {
        1
    }
}

pub(super) fn count_allowed(count: usize, minimum: usize) -> bool {
    count == 0 || count >= minimum
}

/// Each blocker has one declaration, with distinct attackers after band expansion.
pub(super) fn declaration_allowed(engine: &MagicEngine, combat: &CombatState) -> bool {
    let mut counts = BTreeMap::<_, usize>::new();
    for block in &combat.blockers {
        for attacker in &block.attackers {
            *counts.entry(*attacker).or_default() += 1;
        }
    }
    counts.into_iter().all(|(attacker, count)| {
        count_allowed(count, minimum(engine, attacker))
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
