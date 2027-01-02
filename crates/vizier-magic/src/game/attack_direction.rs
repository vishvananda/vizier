//! Linked direction choices and attack declarations (607.2d, 608.2d,
//! 508.1b-c). Only a declaration checks restrictions. Entering the battlefield
//! attacking still uses the ordinary set of defenders (508.4).
#![forbid(clippy::wildcard_enum_match_arm)]

use super::query::RulesQuery;
use crate::state::{
    DefenderRef, DesignationKindId, DesignationOccurrenceId, DesignationState, Duration,
    MagicEventKind, ObjectReference, ObjectRole, RuleTag, RulesSource, TypedValue,
};
use vizier_content_magic::{SeatDirection, StaticRestriction};
use vizier_core::PlayerId;

pub(super) const CHOICE: DesignationKindId = DesignationKindId(70_540);
pub(super) const RULE: RuleTag = RuleTag(70_540);

pub(super) fn read(row: &DesignationState) -> Option<SeatDirection> {
    if row.kind != CHOICE
        || row.slot != 0
        || row.duration != Duration::Permanent
        || row.source != RulesSource::Rule(RULE)
    {
        return None;
    }
    let TypedValue::Bool(right) = row.value else {
        return None;
    };
    Some(if right {
        SeatDirection::Right
    } else {
        SeatDirection::Left
    })
}

/// The player still chooses if the source has left. Never write the answer
/// onto a new incarnation of that card.
pub(super) fn record(
    query: RulesQuery<'_>,
    source: &ObjectReference,
    direction: SeatDirection,
    mutations: &mut Vec<MagicEventKind>,
) {
    let ObjectReference::Live(object) = source else {
        return;
    };
    let Some(source) = query.object(*object) else {
        return;
    };
    if !matches!(&source.role, ObjectRole::Permanent(p) if !p.phased_out) {
        return;
    }
    let before = source.designations.clone();
    let mut after = before.to_vec();
    after.retain(|row| row.kind != CHOICE);
    let mut id = DesignationOccurrenceId(query.next_transaction().0);
    while after.iter().any(|row| row.id == id) {
        id.0 = id.0.wrapping_add(1);
    }
    after.push(DesignationState {
        id,
        kind: CHOICE,
        slot: 0,
        value: TypedValue::Bool(direction == SeatDirection::Right),
        source: RulesSource::Rule(RULE),
        created_at: query.next_timestamp(),
        duration: Duration::Permanent,
    });
    mutations.push(MagicEventKind::ObjectDesignationsChanged {
        object: *object,
        before,
        after: after.into(),
    });
}

/// In normal turn order (103.1), the next seat is to the left. The ring
/// gives seat order even if turn order changes or a player leaves.
fn nearest(
    ring: &[PlayerId],
    from: PlayerId,
    direction: SeatDirection,
    mut opponent: impl FnMut(PlayerId) -> bool,
) -> Option<PlayerId> {
    let seat = ring.iter().position(|p| *p == from)?;
    (1..ring.len())
        .map(|distance| {
            let offset = match direction {
                SeatDirection::Left => distance,
                SeatDirection::Right => ring.len() - distance,
            };
            ring[(seat + offset) % ring.len()]
        })
        .find(|p| opponent(*p))
}

pub(super) fn allows(
    query: RulesQuery<'_>,
    player: PlayerId,
    defending: PlayerId,
    target: &DefenderRef,
) -> bool {
    // Reuse the revision-fenced restrictions. No ring walk unless there is
    // an applicable rule with a choice. Opposing directions intersect.
    let Ok(rules) = query.live_static_restrictions() else {
        return false;
    };
    rules.iter().all(|row| {
        let StaticRestriction::AttackInChosenDirection(fixed) = row.restriction else {
            return true;
        };
        let direction =
            fixed.or_else(|| query.object(row.source)?.designations.iter().find_map(read));
        let Some(direction) = direction else {
            return true;
        };
        !matches!(target, DefenderRef::Battle(_))
            && nearest(
                &query.active_game().player_ring,
                player,
                direction,
                |candidate| {
                    query.player_is_playing(candidate)
                        && query.players_are_opponents(player, candidate)
                },
            ) == Some(defending)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn directional_neighbors_skip_absent_seats_and_teammates() {
        let ring = [11, 9, 13, 2, 1].map(PlayerId);
        let [right, player, .., left] = ring;
        let opponents = |p| p == right || p == left;
        assert_eq!(
            nearest(&ring, player, SeatDirection::Left, opponents),
            Some(left)
        );
        assert_eq!(
            nearest(&ring, player, SeatDirection::Right, opponents),
            Some(right)
        );
        for direction in [SeatDirection::Left, SeatDirection::Right] {
            assert_eq!(nearest(&ring, player, direction, |p| p == left), Some(left));
            assert_eq!(nearest(&ring, player, direction, |_| false), None);
        }
    }
}
