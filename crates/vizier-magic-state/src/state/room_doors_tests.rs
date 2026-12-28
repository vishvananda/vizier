#[cfg(test)]
use super::RoomUnlockTransition;
use super::{RoomDoor, RoomDoors, RoomUnlock};
#[cfg(test)]
use vizier_core::PlayerId;

pub fn full_unlock_observes_each_crossing_once_in_either_order() {
    for (first, second) in [
        (RoomDoor::Left, RoomDoor::Right),
        (RoomDoor::Right, RoomDoor::Left),
    ] {
        let partial = RoomDoors::default().unlock(RoomUnlock::Door(first));
        assert!(partial.changed);
        assert_eq!(
            partial
                .newly_unlocked(RoomDoors::default())
                .collect::<Vec<_>>(),
            vec![first]
        );
        assert!(!partial.fully_unlocked);
        assert!(partial.doors.is_unlocked(first));
        assert!(!partial.doors.is_unlocked(second));
        let redundant = partial.doors.unlock(RoomUnlock::Door(first));
        assert!(!redundant.changed);
        assert_eq!(redundant.newly_unlocked(partial.doors).count(), 0);
        assert!(!redundant.fully_unlocked);
        let full = partial.doors.unlock(RoomUnlock::Door(second));
        assert!(full.changed);
        assert_eq!(
            full.newly_unlocked(partial.doors).collect::<Vec<_>>(),
            vec![second]
        );
        assert!(full.fully_unlocked);
        assert!(full.doors.is_fully_unlocked());
        for selection in [
            RoomUnlock::Door(first),
            RoomUnlock::Door(second),
            RoomUnlock::Both,
        ] {
            let repeated = full.doors.unlock(selection);
            assert!(!repeated.changed);
            assert!(!repeated.fully_unlocked);
        }
        let locked = full.doors.lock(first);
        assert!(locked.changed);
        assert_eq!(locked.newly_unlocked(full.doors).count(), 0);
        assert!(!locked.fully_unlocked);
        assert!(locked.doors.unlock(RoomUnlock::Door(first)).fully_unlocked);
    }
}

pub fn simultaneous_unlock_and_new_incarnation_do_not_duplicate_observations() {
    let full = RoomDoors::default().unlock(RoomUnlock::Both);
    assert!(full.changed && full.fully_unlocked);
    assert_eq!(
        full.newly_unlocked(RoomDoors::default())
            .collect::<Vec<_>>(),
        vec![RoomDoor::Left, RoomDoor::Right]
    );
    assert!(full.doors.is_fully_unlocked());
    for door in [RoomDoor::Left, RoomDoor::Right] {
        let partial = RoomDoors::default().unlock(RoomUnlock::Door(door));
        let combined = partial.doors.unlock(RoomUnlock::Both);
        assert!(combined.fully_unlocked);
        assert_eq!(combined.newly_unlocked(partial.doors).count(), 1);
        let unchanged = RoomDoors::default().lock(door);
        assert!(!unchanged.changed && !unchanged.fully_unlocked);
    }
    // The new incarnation does not inherit the old Room's unlocked doors.
    assert!(!RoomDoors::default().is_fully_unlocked());
}

#[test]
fn unlock_transition_retains_actor_and_exact_new_doors() {
    let actor = PlayerId(7);
    let passing_player = PlayerId(9);
    let before = RoomDoors::default();
    let first = RoomUnlockTransition::new(before, RoomUnlock::Door(RoomDoor::Left), actor).unwrap();
    assert_eq!(first.player, actor);
    assert_ne!(first.player, passing_player);
    assert_eq!(
        first.newly_unlocked().collect::<Vec<_>>(),
        vec![RoomDoor::Left]
    );
    assert!(!first.change.fully_unlocked);
    assert!(
        RoomUnlockTransition::new(first.change.doors, RoomUnlock::Door(RoomDoor::Left), actor)
            .is_none()
    );
    let second = RoomUnlockTransition::new(first.change.doors, RoomUnlock::Both, actor).unwrap();
    assert_eq!(
        second.newly_unlocked().collect::<Vec<_>>(),
        vec![RoomDoor::Right]
    );
    assert!(second.change.fully_unlocked);
    let both = RoomUnlockTransition::new(before, RoomUnlock::Both, actor).unwrap();
    assert_eq!(
        both.newly_unlocked().collect::<Vec<_>>(),
        vec![RoomDoor::Left, RoomDoor::Right]
    );
    assert!(both.change.fully_unlocked);
}

#[test]
fn unlock_transition_rejects_replay_and_mixed_lock_unlock() {
    let actor = PlayerId(7);
    for before_bits in 0..=3 {
        for after_bits in 0..=3 {
            let before = RoomDoors::from_bits(before_bits).unwrap();
            let after = RoomDoors::from_bits(after_bits).unwrap();
            let valid = before_bits != after_bits && before_bits & !after_bits == 0;
            let transition = RoomUnlockTransition::from_doors(before, after, actor);
            assert_eq!(transition.is_some(), valid, "{before_bits} -> {after_bits}");
            if let Some(transition) = transition {
                assert_eq!(transition.player, actor);
                assert_eq!(
                    transition.newly_unlocked().count(),
                    (after_bits ^ before_bits).count_ones() as usize
                );
                assert_eq!(transition.change.fully_unlocked, after_bits == 3);
                assert!(RoomUnlockTransition::from_doors(after, after, actor).is_none());
            }
        }
    }
}
