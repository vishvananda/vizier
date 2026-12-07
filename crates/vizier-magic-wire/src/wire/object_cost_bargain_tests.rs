use super::{decode_choices_for_execution, encode_choices_for_execution};
use crate::state::{StackChoices, VariableId};

pub(crate) fn bargain_election_round_trips_independently_of_other_costs() {
    for bargained in [false, true] {
        for times_kicked in [0, 1, 3] {
            for buyback_paid in [false, true] {
                let mut choices = StackChoices {
                    bargained: bargained.into(),
                    times_kicked,
                    buyback_paid,
                    ..StackChoices::default()
                };
                choices.variables.insert(VariableId(u32::MAX), 17.into());
                let encoded = encode_choices_for_execution(&choices);
                assert_eq!(encoded.bargained, bargained);
                assert_eq!(
                    decode_choices_for_execution(encoded).expect("decode"),
                    choices
                );
            }
        }
    }
}
