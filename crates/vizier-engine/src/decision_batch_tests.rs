use crate::decision_batch::{BatchError, DecisionBatch};

#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "Matches the generic borrowed choice hook"
)]
fn rank(choice: &(u8, u8)) -> u8 {
    match choice.0 {
        30 => 0,
        10 => 1,
        20 => 2,
        _ => panic!("unknown controller"),
    }
}
#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "Matches the generic borrowed choice and answer hook"
)]
fn accepts(choice: &(u8, u8), answer: &u8) -> bool {
    choice.1 == *answer
}

#[test]
fn decisions_are_apnap_but_each_controller_can_answer_in_any_order() {
    let choices = vec![(30, 1), (30, 2), (10, 3), (20, 4)];
    let mut batch = DecisionBatch::new(choices.clone());
    batch.answer(1, 2, rank, accepts).unwrap();
    assert_eq!(
        batch.pending().copied().collect::<Vec<_>>(),
        [(30, 1), (10, 3), (20, 4)]
    );
    let before = batch.clone();
    assert_eq!(batch.answer(2, 3, rank, accepts), Err(BatchError::Order));
    assert_eq!(batch, before);
    let (stored_choices, stored_answers) = batch.into_parts();
    let mut batch = DecisionBatch::from_parts(stored_choices, stored_answers).unwrap();
    batch.validate(rank, accepts).unwrap();
    for (index, answer) in [(0, 1), (2, 3), (3, 4)] {
        batch.answer(index, answer, rank, accepts).unwrap();
    }
    assert!(batch.is_complete());
    assert_eq!(batch.choices(), choices);
    assert_eq!(batch.answers(), [Some(1), Some(2), Some(3), Some(4)]);
}

#[test]
fn rejected_answers_leave_retained_work_unchanged() {
    let mut batch = DecisionBatch::new(vec![(30, 1), (10, 2)]);
    for (index, answer, error) in [
        (2, 1, BatchError::UnknownChoice),
        (0, 9, BatchError::InvalidAnswer),
        (1, 2, BatchError::Order),
    ] {
        let before = batch.clone();
        assert_eq!(batch.answer(index, answer, rank, accepts), Err(error));
        assert_eq!(batch, before);
    }
    batch.answer(0, 1, rank, accepts).unwrap();
    let before = batch.clone();
    assert_eq!(
        batch.answer(0, 1, rank, accepts),
        Err(BatchError::AlreadyAnswered)
    );
    assert_eq!(batch, before);
}

#[test]
fn admission_rejects_shape_reordering_bypass_and_invalid_retained_answers() {
    assert_eq!(
        DecisionBatch::<_, u8>::from_parts(vec![(30, 1)], vec![]),
        Err(BatchError::Shape)
    );
    for (choices, answers, error) in [
        (vec![(10, 1), (30, 2)], vec![None, None], BatchError::Order),
        (
            vec![(30, 1), (10, 2)],
            vec![None, Some(2)],
            BatchError::Order,
        ),
        (
            vec![(30, 1), (10, 2)],
            vec![Some(9), None],
            BatchError::InvalidAnswer,
        ),
    ] {
        let mut batch = DecisionBatch::from_parts(choices, answers).unwrap();
        assert_eq!(batch.validate(rank, accepts), Err(error));
        let before = batch.clone();
        assert_eq!(batch.answer(0, 1, rank, accepts), Err(error));
        assert_eq!(batch, before);
    }
}

#[test]
fn an_empty_batch_is_complete_without_a_decision() {
    let mut batch = DecisionBatch::<(u8, u8), u8>::new(vec![]);
    assert!(batch.is_complete());
    batch.validate(rank, accepts).unwrap();
    assert_eq!(batch.pending().count(), 0);
    assert_eq!(
        batch.answer(0, 1, rank, accepts),
        Err(BatchError::UnknownChoice)
    );
}
