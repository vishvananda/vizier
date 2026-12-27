use super::{decode_choices, encode_choices};
use crate::state::{StackChoices, VariableId};

pub(crate) fn buyback_election_round_trips_independently_of_kicker() {
    for announcement_source in [None, Some(vizier_core::ObjectId::from_parts(17, 4))] {
        let mut choices = StackChoices::default();
        choices
            .extras_mut()
            .splices
            .push(crate::state::SplicedText {
                announcement_source,
                face: vizier_content_magic::FaceDefId::from_index(3),
                ability_ordinal: 1,
            });
        assert_eq!(
            decode_choices(encode_choices(&choices)).expect("splice decode"),
            choices
        );
    }
    for gift in [
        vizier_magic::state::GiftPromise::Unannounced,
        vizier_magic::state::GiftPromise::Declined,
        vizier_magic::state::GiftPromise::Promised(vizier_core::PlayerId(2)),
    ] {
        let choices = StackChoices {
            gift,
            ..StackChoices::default()
        };
        assert_eq!(decode_choices(encode_choices(&choices)).unwrap(), choices);
    }
    for buyback_paid in [false, true] {
        for times_kicked in [0, 1, 3] {
            let mut choices = StackChoices {
                buyback_paid,
                times_kicked,
                ..StackChoices::default()
            };
            choices.variables.insert(VariableId(u32::MAX), 7.into());
            assert_eq!(
                decode_choices(encode_choices(&choices)).expect("decode"),
                choices
            );
        }
    }
}
