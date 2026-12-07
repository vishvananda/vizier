use super::*;
use crate::state::{ObjectReference, Timestamp, TurnId};
use vizier_core::{EventSeq, ObjectId, PlayerId};

fn facts() -> PermanentState<u8, u16, u32, u64> {
    PermanentState {
        base_controller: PlayerId(2),
        controlled_since: 3,
        tapped: true,
        tap_state_epoch: 9,
        phased_out: false,
        damage: DamageState {
            marked: 2.into(),
            deathtouch_sources: vec![7, 4],
            last_marked_at: Some(12),
        },
        battlefield_timestamp: 3,
        last_declared_attacker_turn: Some(2),
    }
}

#[test]
fn permanent_mapping_preserves_history_with_independent_local_bindings() {
    let facts = facts();
    let source = |id: &u8| {
        Ok::<_, ()>(ObjectReference::Live(ObjectId::from_parts(
            u32::from(*id) + 20,
            4,
        )))
    };
    let local: PermanentState = facts
        .try_map_references(
            source,
            |time| Ok(Timestamp(u64::from(*time) + 100)),
            |event| Ok(EventSeq(u64::from(*event) + 200)),
            |turn| Ok(TurnId(*turn + 300)),
        )
        .unwrap();
    assert_eq!(local.base_controller, PlayerId(2));
    assert!(local.tapped);
    assert!(!local.phased_out);
    assert_eq!(local.controlled_since, Timestamp(103));
    assert_eq!(local.battlefield_timestamp, local.controlled_since);
    assert_eq!(local.tap_state_epoch, Timestamp(109));
    assert_eq!(local.damage.marked.get(), 2);
    assert_eq!(
        local.damage.deathtouch_sources,
        vec![source(&7).unwrap(), source(&4).unwrap()]
    );
    assert_eq!(local.damage.last_marked_at, Some(EventSeq(212)));
    assert_eq!(local.last_declared_attacker_turn, Some(TurnId(302)));
}

#[test]
fn permanent_mapping_does_not_invent_absent_history() {
    let mut facts = facts();
    facts.tapped = false;
    facts.phased_out = true;
    facts.damage.deathtouch_sources.clear();
    facts.damage.last_marked_at = None;
    facts.last_declared_attacker_turn = None;
    let mapped = facts
        .try_map_references(
            |_| -> Result<u8, ()> { panic!("no source") },
            |time| Ok(*time),
            |_| -> Result<u32, ()> { panic!("no damage event") },
            |_| -> Result<u64, ()> { panic!("no attack turn") },
        )
        .unwrap();
    assert_eq!(mapped, facts);
}

#[test]
fn permanent_mapping_propagates_missing_bindings_without_mutating_facts() {
    let facts = facts();
    let original = facts.clone();
    for failed_kind in 0..4 {
        let mapped = facts.try_map_references(
            |source| {
                if failed_kind == 0 {
                    Err("source")
                } else {
                    Ok(*source)
                }
            },
            |time| {
                if failed_kind == 1 {
                    Err("timestamp")
                } else {
                    Ok(*time)
                }
            },
            |event| {
                if failed_kind == 2 {
                    Err("event")
                } else {
                    Ok(*event)
                }
            },
            |turn| {
                if failed_kind == 3 {
                    Err("turn")
                } else {
                    Ok(*turn)
                }
            },
        );
        assert_eq!(
            mapped,
            Err(["source", "timestamp", "event", "turn"][failed_kind])
        );
        assert_eq!(facts, original);
    }
}
