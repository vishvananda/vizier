use super::{EngineFault, query::RulesQuery};
use crate::state::{
    DiscardCause, ObjectRole, RegionPlacement, ZoneChangeRequest, ZoneKind, ZoneMoveReason,
};
use vizier_rules::HandLibraryTransfer;

#[path = "discard_receipt_count.rs"]
mod discard_receipt_count;

pub(super) fn discard_hands<'a>(
    engine: impl Into<RulesQuery<'a>>,
    players: &[vizier_core::PlayerId],
) -> Result<Vec<ZoneChangeRequest>, EngineFault> {
    let engine = engine.into();
    let mut discards = Vec::new();
    for player in players {
        engine.player(*player).ok_or(EngineFault::DrawPlayer)?;
        // A hand that the ability can't make its player discard stays (rule
        // 101.2).
        if !super::forbidden_change::can_discard(engine, *player) {
            continue;
        }
        let hand = engine.location(ZoneKind::Hand, Some(*player));
        for object in engine.objects_in(hand) {
            let owner = engine.owner(*object).ok_or(EngineFault::SpellOwner)?;
            discards.push(
                ZoneChangeRequest::move_to(
                    *object,
                    engine.address().game,
                    engine.location(ZoneKind::Graveyard, Some(owner)),
                    RegionPlacement::Top,
                    ObjectRole::ZoneCard,
                )
                .with_reason(ZoneMoveReason::Discard(DiscardCause::Effect)),
            );
        }
    }
    Ok(discards)
}

pub(super) fn move_hands_to_libraries<'a>(
    engine: impl Into<RulesQuery<'a>>,
    players: &[vizier_core::PlayerId],
    mode: HandLibraryTransfer,
) -> Result<Vec<ZoneChangeRequest>, EngineFault> {
    let engine = engine.into();
    let (zones, placement): (&[_], _) = match mode {
        HandLibraryTransfer::HandAndGraveyard => {
            (&[ZoneKind::Hand, ZoneKind::Graveyard], RegionPlacement::Top)
        }
        HandLibraryTransfer::HandWithRestock => (&[ZoneKind::Hand], RegionPlacement::Bottom),
    };
    let mut moves = Vec::new();
    for player in players {
        engine.player(*player).ok_or(EngineFault::DrawPlayer)?;
        for &kind in zones {
            let region = engine.location(kind, Some(*player));
            for object in engine.objects_in(region) {
                let owner = engine.owner(*object).ok_or(EngineFault::SpellOwner)?;
                moves.push(ZoneChangeRequest::move_to(
                    *object,
                    engine.address().game,
                    engine.location(ZoneKind::Library, Some(owner)),
                    placement,
                    ObjectRole::ZoneCard,
                ));
            }
        }
    }
    Ok(moves)
}

/// Counts the requested hand incarnations actually discarded by this effect,
/// then adds the bounded bonus, rejecting a result above the caller's explicit draw bound.
/// A replacement may send a discarded card somewhere other than a graveyard.
#[allow(dead_code, reason = "staged for receipt-counted draw effects")]
pub(super) fn discarded_receipt_plus_bonus(
    engine: &super::MagicEngine,
    controller: vizier_core::PlayerId,
    requested: &[vizier_core::ObjectId],
    events: &[crate::state::CommittedEvent],
    bonus: u32,
    maximum: u32,
) -> Result<i64, EngineFault> {
    let hand = engine.location(ZoneKind::Hand, Some(controller));
    let actual = events
        .iter()
        .filter_map(|event| match &event.kind {
            crate::state::MagicEventKind::ZoneChanged(batch) => Some(&batch.transitions),
            _ => None,
        })
        .flatten()
        .filter(|transition| {
            transition.from.location == hand
                && transition.reason == ZoneMoveReason::Discard(DiscardCause::Effect)
        })
        .map(|transition| transition.old_object);
    discard_receipt_count::plus_bonus(requested, actual, bonus, maximum)
        .ok_or(EngineFault::InvalidResolutionEffect)
}

#[cfg(test)]
mod discard_receipt_tests {
    use super::*;
    use crate::state::{
        CauseRef, CommittedEvent, EventProvenance, MagicEventKind, RuleTag, RulesSource,
        VisibilityScope,
    };
    use vizier_core::{MatchId, PlayerId};

    #[test]
    fn counts_distinct_requested_effect_discards_including_exile_and_empty_hand() {
        use crate::game::test_support::{FOREST, engine_with_decks};
        let engine = engine_with_decks(MatchId([201; 16]), &[FOREST; 7], &[FOREST; 7]);
        let a = PlayerId(1);
        let b = PlayerId(2);
        let hand_a = engine.location(ZoneKind::Hand, Some(a));
        let hand_b = engine.location(ZoneKind::Hand, Some(b));
        let objects_a = engine.objects_in(hand_a).to_vec();
        let objects_b = engine.objects_in(hand_b).to_vec();
        assert!(objects_a.len() >= 6 && !objects_b.is_empty());
        let make = |object, destination, owner| {
            ZoneChangeRequest::move_to(
                object,
                engine.state.root_game,
                engine.location(destination, owner),
                RegionPlacement::Top,
                ObjectRole::ZoneCard,
            )
            .with_reason(ZoneMoveReason::Discard(DiscardCause::Effect))
        };
        let requests = vec![
            make(objects_a[0], ZoneKind::Graveyard, Some(a)),
            make(objects_a[1], ZoneKind::Exile, None), // Madness-style replacement destination.
            make(objects_a[2], ZoneKind::Graveyard, Some(a)),
            make(objects_a[3], ZoneKind::Graveyard, Some(a)),
            make(objects_a[4], ZoneKind::Graveyard, Some(a)),
            make(objects_b[0], ZoneKind::Graveyard, Some(b)),
        ];
        let mut batch = engine.zone_batch(&requests).unwrap();
        batch
            .transitions
            .iter_mut()
            .find(|row| row.old_object == objects_a[2])
            .unwrap()
            .reason = ZoneMoveReason::Ordinary;
        batch
            .transitions
            .iter_mut()
            .find(|row| row.old_object == objects_a[3])
            .unwrap()
            .reason = ZoneMoveReason::Discard(DiscardCause::Cost);
        let repeated = batch
            .transitions
            .iter()
            .find(|row| row.old_object == objects_a[0])
            .unwrap()
            .clone();
        batch.transitions.push(repeated); // Repeated receipt is not another card.
        let event = CommittedEvent {
            sequence: engine.state.next_event,
            provenance: EventProvenance {
                source: RulesSource::Rule(RuleTag(1)),
                cause: CauseRef::Rule(RuleTag(1)),
                parent: None,
                transaction: engine.state.next_transaction,
            },
            visibility: VisibilityScope::Public,
            kind: MagicEventKind::ZoneChanged(batch),
        };
        let requested = [
            objects_a[0],
            objects_a[1],
            objects_a[2],
            objects_a[3],
            objects_a[5],
            objects_b[0],
            objects_a[0],
        ];
        assert_eq!(
            discarded_receipt_plus_bonus(
                &engine,
                a,
                &requested,
                std::slice::from_ref(&event),
                1,
                3
            )
            .unwrap(),
            3
        );
        assert!(matches!(
            discarded_receipt_plus_bonus(&engine, a, &requested, &[event], 1, 2),
            Err(EngineFault::InvalidResolutionEffect)
        ));
        assert_eq!(
            discarded_receipt_plus_bonus(&engine, a, &[], &[], 1, 1).unwrap(),
            1
        );
        assert!(matches!(
            discarded_receipt_plus_bonus(&engine, a, &[], &[], 1, 0),
            Err(EngineFault::InvalidResolutionEffect)
        ));
    }
}
