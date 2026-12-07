use super::*;

fn scope() -> StreamScope {
    StreamScope {
        session: [1; 16],
        recipient: PlayerId(2),
        rules: Hash256([3; 32]),
        content: Hash256([4; 32]),
        schema: CURSOR_SCHEMA,
    }
}

fn position(sequence: u64, digest: u8) -> Position {
    Position {
        sequence,
        digest: Hash256([digest; 32]),
    }
}

fn header(previous: Position, next: Position) -> ObservationHeader {
    ObservationHeader {
        scope: scope(),
        previous,
        next,
    }
}

#[test]
fn cursor_replay_restore_and_duplicate_delivery_agree() {
    let initial = ObservationCursor::new(scope(), position(0, 0)).unwrap();
    let mut live = initial;
    let mut restored = initial;
    for sequence in 1..=5 {
        let next = header(
            live.record().head,
            position(sequence, u8::try_from(sequence).unwrap()),
        );
        let CursorUpdate::Next(updated) = live.check(next).unwrap() else {
            panic!("new record")
        };
        // Staged cursor calculation cannot mutate the live state.
        assert_ne!(live, updated);
        assert_eq!(restored.check(next), Ok(CursorUpdate::Next(updated)));
        live = updated;
        restored = ObservationCursor::restore(live.record()).unwrap();
        assert_eq!(restored, live);
        assert_eq!(restored.check(next), Ok(CursorUpdate::Duplicate));
    }
    assert_eq!(initial.record().head, position(0, 0));
}

#[test]
fn cursor_rejects_gaps_conflicts_and_mixed_scopes_without_advancing() {
    let cursor = ObservationCursor::new(scope(), position(8, 8)).unwrap();
    let valid = header(position(8, 8), position(9, 9));
    let cases = [
        (header(position(9, 9), position(10, 10)), CursorError::Gap),
        (header(position(6, 6), position(7, 7)), CursorError::Stale),
        (
            header(position(8, 7), position(9, 9)),
            CursorError::PreviousDigestMismatch,
        ),
        (
            header(position(8, 8), position(10, 10)),
            CursorError::InvalidSequence,
        ),
        (
            header(position(u64::MAX, 8), position(0, 9)),
            CursorError::SequenceExhausted,
        ),
    ];
    for (bad, error) in cases {
        assert_eq!(cursor.check(bad), Err(error));
        assert_eq!(cursor.record().head, position(8, 8));
    }
    for field in 0..5 {
        let mut bad = valid;
        match field {
            0 => bad.scope.session = [2; 16],
            1 => bad.scope.recipient = PlayerId(3),
            2 => bad.scope.rules = Hash256([5; 32]),
            3 => bad.scope.content = Hash256([6; 32]),
            4 => bad.scope.schema += 1,
            _ => unreachable!(),
        }
        assert_eq!(cursor.check(bad), Err(CursorError::ScopeMismatch));
    }
    let CursorUpdate::Next(updated) = cursor.check(valid).unwrap() else {
        panic!("next")
    };
    let mut changed = valid;
    changed.next.digest = Hash256([99; 32]);
    assert_eq!(
        updated.check(changed),
        Err(CursorError::ConflictingDuplicate)
    );
    changed = valid;
    changed.previous.digest = Hash256([99; 32]);
    assert_eq!(
        updated.check(changed),
        Err(CursorError::ConflictingDuplicate)
    );
}

#[test]
fn cursor_restore_checks_receipts_and_allows_fresh_weaker_checkpoint() {
    let start = ObservationCursor::new(scope(), position(20, 20)).unwrap();
    let observation = header(position(20, 20), position(21, 21));
    let CursorUpdate::Next(updated) = start.check(observation).unwrap() else {
        panic!("next")
    };
    for field in 0..5 {
        let mut record = updated.record();
        match field {
            0 => record.head.sequence = 88,
            1 => record.last.as_mut().unwrap().sequence = 99,
            2 => record.last.as_mut().unwrap().sequence = u64::MAX,
            3 => record.scope.schema = 0,
            4 => record.scope.session = [0; 16],
            _ => unreachable!(),
        }
        assert!(ObservationCursor::restore(record).is_err());
    }
    let fresh = ObservationCursor::new(scope(), updated.record().head).unwrap();
    assert_eq!(fresh.check(observation), Err(CursorError::Stale));
    assert!(matches!(
        fresh.check(header(position(21, 21), position(22, 22))),
        Ok(CursorUpdate::Next(_))
    ));
    let exhausted = ObservationCursor::new(scope(), position(u64::MAX, 0)).unwrap();
    assert_eq!(
        exhausted.check(header(position(u64::MAX, 0), position(0, 0))),
        Err(CursorError::SequenceExhausted)
    );
}
