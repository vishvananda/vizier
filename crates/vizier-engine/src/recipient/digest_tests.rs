use super::*;

#[derive(Clone, Copy)]
struct Payload {
    value: u32,
    selected: bool,
}
impl CanonicalEncode for Payload {
    fn encode_canonical(&self, hash: &mut CanonicalHasher) {
        hash.tag(1);
        hash.u32(self.value);
        hash.bool(self.selected);
    }
}
fn scope() -> StreamScope {
    StreamScope {
        session: [1; 16],
        recipient: vizier_core::PlayerId(2),
        rules: Hash256([3; 32]),
        content: Hash256([4; 32]),
        schema: 1,
    }
}
fn previous() -> Position {
    Position {
        sequence: 7,
        digest: Hash256([9; 32]),
    }
}

#[test]
fn record_digest_has_independent_known_answer_and_binds_every_field() {
    let payload = Payload {
        value: 42,
        selected: true,
    };
    let header = ObservationHeader::for_payload(scope(), previous(), &payload).unwrap();
    // SHA-256 answer independently generated with Python hashlib and LE packing.
    assert_eq!(
        header.next.digest,
        Hash256([
            0xb8, 0x80, 0x78, 0x3b, 0x35, 0xc7, 0x19, 0xc3, 0x0e, 0xda, 0x2b, 0x44, 0xb6, 0x8b,
            0x73, 0x0f, 0x94, 0x24, 0x63, 0x4d, 0x9f, 0xa0, 0x01, 0xa5, 0x4e, 0x6d, 0x5a, 0x7a,
            0xeb, 0xcf, 0xcc, 0x50
        ])
    );
    for field in 0..9 {
        let mut changed = header;
        let mut body = payload;
        match field {
            0 => changed.scope.schema += 1,
            1 => changed.scope.session[0] += 1,
            2 => changed.scope.recipient.0 += 1,
            3 => changed.scope.rules.0[0] += 1,
            4 => changed.scope.content.0[0] += 1,
            5 => changed.previous.sequence += 1,
            6 => changed.previous.digest.0[0] += 1,
            7 => changed.next.sequence += 1,
            8 => body.value += 1,
            _ => unreachable!(),
        }
        assert_ne!(digest(&changed, &body), header.next.digest);
    }
    assert_ne!(
        digest(
            &header,
            &Payload {
                selected: false,
                ..payload
            }
        ),
        header.next.digest
    );
}

#[test]
fn payload_validation_rejects_tampered_duplicates_without_advancing() {
    let body = Payload {
        value: 42,
        selected: true,
    };
    let header = ObservationHeader::for_payload(scope(), previous(), &body).unwrap();
    let cursor = ObservationCursor::new(scope(), previous()).unwrap();
    let wrong = Payload { value: 43, ..body };
    assert_eq!(
        cursor.check_payload(header, &wrong),
        Err(CursorError::PayloadDigestMismatch)
    );
    assert_eq!(cursor.record().head, previous());
    let CursorUpdate::Next(next) = cursor.check_payload(header, &body).unwrap() else {
        panic!("next")
    };
    assert_eq!(
        next.check_payload(header, &body),
        Ok(CursorUpdate::Duplicate)
    );
    assert_eq!(
        next.check_payload(header, &wrong),
        Err(CursorError::PayloadDigestMismatch)
    );
    let restored = ObservationCursor::restore(next.record()).unwrap();
    assert_eq!(
        restored.check_payload(header, &body),
        Ok(CursorUpdate::Duplicate)
    );
}

#[test]
fn rejected_metadata_does_not_traverse_payload() {
    struct MustNotEncode;
    impl CanonicalEncode for MustNotEncode {
        fn encode_canonical(&self, _: &mut CanonicalHasher) {
            panic!("rejected before traversal");
        }
    }
    let mut bad = scope();
    bad.schema = 0;
    assert_eq!(
        ObservationHeader::for_payload(bad, previous(), &MustNotEncode),
        Err(CursorError::UnsupportedSchema)
    );
    assert_eq!(
        ObservationHeader::for_payload(
            scope(),
            Position {
                sequence: u64::MAX,
                ..previous()
            },
            &MustNotEncode
        ),
        Err(CursorError::SequenceExhausted)
    );
    let header = ObservationHeader {
        scope: bad,
        previous: previous(),
        next: Position {
            sequence: 8,
            digest: Hash256::ZERO,
        },
    };
    let cursor = ObservationCursor::new(scope(), previous()).unwrap();
    assert_eq!(
        cursor.check_payload(header, &MustNotEncode),
        Err(CursorError::ScopeMismatch)
    );
}
