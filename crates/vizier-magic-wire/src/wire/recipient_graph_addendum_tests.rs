use crate::wire::object::{decode_choices_for_execution, encode_choices_for_execution};
use vizier_core::PlayerId;
use vizier_magic::state::StackChoices;

pub(crate) fn cast_timing_survives_authoritative_and_recipient_choice_codecs() {
    for main_phase_caster in [None, Some(PlayerId(1)), Some(PlayerId(2))] {
        let choices = StackChoices {
            main_phase_caster,
            ..Default::default()
        };
        assert_eq!(
            decode_choices_for_execution(encode_choices_for_execution(&choices)).unwrap(),
            choices
        );
        let wire = vizier_protocol::vizier::recipient::v1::Choices {
            main_phase_caster: main_phase_caster.map(|player| player.0),
            ..Default::default()
        };
        let decoded = super::decode(wire, &|_| unreachable!()).unwrap();
        assert_eq!(decoded.main_phase_caster, main_phase_caster);
        let encoded = super::encode(&decoded).unwrap();
        assert_eq!(
            encoded.main_phase_caster,
            main_phase_caster.map(|player| player.0)
        );
    }
}
