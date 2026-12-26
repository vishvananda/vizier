use super::{decode_choices_for_execution, encode_choices_for_execution, wire};
use crate::state::StackChoices;
pub(super) fn payment_counts_round_trip_and_refuse_malformed_counts() {
    for count in [0, 1, 2, 17, u32::MAX] {
        let choices = StackChoices {
            times_kicked: count,
            ..StackChoices::default()
        };
        let encoded = encode_choices_for_execution(&choices);
        assert_eq!(decode_choices_for_execution(encoded).unwrap(), choices);
    }
    for count in [-1, 0, i64::from(u32::MAX) + 1] {
        let mut encoded = encode_choices_for_execution(&StackChoices::default());
        encoded.variables.push(wire::IntegerEntry {
            key: None,
            value: count,
        });
        assert!(decode_choices_for_execution(encoded).is_err());
    }
    let mut encoded = encode_choices_for_execution(&StackChoices {
        main_phase_caster: None,
        held_as_cast: false,
        cast_outside_sorcery_timing: vizier_magic::state::CastTiming::Sorcery,
        times_kicked: 3,
        ..StackChoices::default()
    });
    encoded.variables.push(wire::IntegerEntry {
        key: None,
        value: 1,
    });
    assert!(decode_choices_for_execution(encoded).is_err());
}
