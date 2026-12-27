use super::{decode_choices_for_execution, encode_choices_for_execution};
use crate::state::{StackChoices, VariableId};

pub(crate) fn casting_election_roundtrips_without_losing_other_choices() {
    for casualty_paid in [false, true] {
        let mut choices = StackChoices {
            casualty_paid: casualty_paid.into(),
            main_phase_caster: None,
            held_as_cast: false,
            cast_outside_sorcery_timing: vizier_magic::state::CastTiming::Sorcery,
            times_kicked: 1,
            ..Default::default()
        };
        choices.variables.insert(VariableId(u32::MAX), 17.into());
        let encoded = encode_choices_for_execution(&choices);
        assert_eq!(encoded.casualty_paid, u32::from(casualty_paid));
        assert_eq!(decode_choices_for_execution(encoded).unwrap(), choices);
    }
}
