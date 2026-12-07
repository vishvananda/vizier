//! Learn origins cannot masquerade as replacement effects or use two subjects.
use super::*;

pub(super) fn assert_origin_admission(pack: &CardPack, message: &proto::ReferenceGraph) {
    let mut learned = message.clone();
    let choice = learned.pending_component_choice.as_mut().unwrap();
    choice.effect = 0;
    choice.learn_spell = Some(1);
    choice.candidates.truncate(1);
    let graph =
        decode_reference_graph(&learned.encode_to_vec(), pack).expect("single Lesson origin");
    assert_eq!(
        decode_reference_graph(&encode_reference_graph(&graph).unwrap(), pack).unwrap(),
        graph
    );
    let choice = learned.pending_component_choice.as_mut().unwrap();
    choice.learn_spell = None;
    choice.learn_ability = Some(1);
    decode_reference_graph(&learned.encode_to_vec(), pack).expect("Learn trigger origin");
    let mut forged = learned.clone();
    forged.pending_component_choice.as_mut().unwrap().effect = 1;
    assert_eq!(rejection(pack, &forged), WireErrorKind::InvalidDomain);
    let choice = forged.pending_component_choice.as_mut().unwrap();
    choice.effect = 0;
    choice.learn_spell = Some(1);
    assert_eq!(rejection(pack, &forged), WireErrorKind::InvalidDomain);
    let choice = forged.pending_component_choice.as_mut().unwrap();
    choice.learn_spell = None;
    choice.learn_ability = Some(0);
    assert_eq!(rejection(pack, &forged), WireErrorKind::InvalidId);
}
