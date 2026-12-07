use super::{FieldError, validate_fields};

#[test]
fn field_validation_preserves_slots_order_and_first_error() {
    let fields = [(0, true), (1, false), (2, true)];
    let values = [Some(2), None, Some(3)];
    let mut seen = vec![];
    assert_eq!(
        validate_fields(
            &fields,
            &values,
            5,
            |field| field.1,
            |field, value| {
                seen.push(field.0);
                Ok::<_, ()>(*value)
            }
        ),
        Ok(())
    );
    assert_eq!(seen, [0, 2]);
    assert_eq!(
        validate_fields(
            &fields,
            &values[..2],
            5,
            |field| field.1,
            |_, _| -> Result<usize, ()> { panic!() }
        ),
        Err(FieldError::FieldCount)
    );
    let mut seen = vec![];
    assert_eq!(
        validate_fields(
            &fields,
            &[Some(2), Some(1), None],
            5,
            |field| field.1,
            |field, _| {
                seen.push(field.0);
                Err("first present value")
            }
        ),
        Err(FieldError::Value("first present value"))
    );
    assert_eq!(seen, [0]);
    assert_eq!(
        validate_fields(
            &fields,
            &[None, Some(1), Some(2)],
            5,
            |field| field.1,
            |_, _| -> Result<usize, ()> { panic!() }
        ),
        Err(FieldError::MissingRequired)
    );
}

#[test]
fn aggregate_validation_counts_present_values_and_cannot_wrap() {
    let fields = [true, true];
    for (values, limit, expected) in [
        ([Some(2), Some(3)], 5, Ok(())),
        ([Some(2), Some(3)], 4, Err(FieldError::AggregateLimit)),
        (
            [Some(usize::MAX), Some(1)],
            10,
            Err(FieldError::AggregateLimit),
        ),
    ] {
        assert_eq!(
            validate_fields(
                &fields,
                &values,
                limit,
                |required| *required,
                |_, value| Ok::<_, ()>(*value)
            ),
            expected
        );
    }
    assert_eq!(
        validate_fields::<bool, usize, ()>(&[], &[], 0, |required| *required, |_, _| panic!()),
        Ok(())
    );
}

#[test]
fn retirement_preserves_the_first_removal_evidence() {
    let mut status = super::RecordStatus::Live;
    assert!(status.retire(19));
    assert!(!status.retire(25));
    assert_eq!(status, super::RecordStatus::Tombstone { removed_at: 19 });
}
