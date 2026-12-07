use super::combat::{AssignmentError, ordered_damage, validate_declarations, validate_division};
use super::priority::record_pass;
#[test]
fn ordered_damage_makes_spillover_a_game_policy() {
    let ordinary = ordered_damage(&[0, 1], 10, false, |_| Ok::<_, ()>(3)).unwrap();
    assert_eq!(ordinary, (vec![(0, 3), (1, 3)], 4));
    let magic = ordered_damage(&[0, 1], 10, true, |_| Ok::<_, ()>(3)).unwrap();
    assert_eq!(magic, (vec![(0, 3), (1, 7)], 0));
}
#[test]
fn declaration_and_division_are_atomic_validators() {
    assert_eq!(
        validate_declarations(&[(1, 2), (1, 3)], |_, _| true),
        Err(AssignmentError::Duplicate)
    );
    assert_eq!(
        validate_declarations(&[(1, 2)], |_, _| false),
        Err(AssignmentError::Illegal)
    );
    assert_eq!(validate_division(3, &[(1, 1), (2, 2)], |t| t < 3), Ok(()));
    assert_eq!(
        validate_division(3, &[(1, 1), (1, 2)], |_| true),
        Err(AssignmentError::Duplicate)
    );
    assert_eq!(
        validate_division(3, &[(1, -1), (2, 4)], |_| true),
        Err(AssignmentError::Negative)
    );
}
#[test]
fn priority_requires_every_participant_and_preserves_seat_order() {
    assert!(record_pass(1, 2, &[], 3).is_none());
    let one = record_pass(1, 1, &[], 3).unwrap();
    assert!(!one.complete);
    let two = record_pass(2, 2, &one.passed, 3).unwrap();
    assert!(!two.complete);
    let three = record_pass(3, 3, &two.passed, 3).unwrap();
    assert!(three.complete);
    assert_eq!(three.passed, vec![1, 2, 3]);
}
