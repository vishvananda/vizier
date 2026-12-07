//! Component-choice wire contracts remain on the accepted continuation hook.
use super::*;

pub(super) fn assert_round_trips() {
    let (pack, mut message) = reach(|graph| !graph.recipient_hand.is_empty());
    let definition = message.recipient_hand[0].definition;
    message.pending = true;
    message
        .players
        .iter_mut()
        .find(|player| player.id == message.viewer)
        .expect("recipient")
        .outside_game = 2;
    message.recipient_outside_game = vec![definition; 2];
    message.pending_component_choice = Some(proto::PendingComponentChoice {
        learn_spell: None,
        learn_ability: None,
        evaluated_draw: None,
        effect: 1,
        command_player: message.viewer,
        decision_player: message.viewer,
        candidates: vec![definition; 2],
        requires_enclosing_game: false,
    });
    let graph = decode_reference_graph(&message.encode_to_vec(), &pack).expect("component choice");
    assert_eq!(
        decode_reference_graph(&encode_reference_graph(&graph).expect("encode"), &pack)
            .expect("decode"),
        graph
    );
    let mut nested = message.clone();
    nested
        .pending_component_choice
        .as_mut()
        .unwrap()
        .requires_enclosing_game = true;
    let graph = decode_reference_graph(&nested.encode_to_vec(), &pack).expect("nested choice");
    assert!(
        graph
            .pending_component_choice
            .as_ref()
            .unwrap()
            .requires_enclosing_game
    );
    assert_eq!(
        decode_reference_graph(&encode_reference_graph(&graph).unwrap(), &pack).unwrap(),
        graph
    );
    learn::assert_origin_admission(&pack, &message);
    assert_evaluated_origin(&pack, &message);
    let mut old = message.clone();
    old.graph_schema = 74;
    assert_eq!(rejection(&pack, &old), WireErrorKind::UnsupportedVersion);
    let mut invalid = message.clone();
    invalid.pending_component_choice.as_mut().unwrap().effect = 0;
    assert_eq!(rejection(&pack, &invalid), WireErrorKind::InvalidId);
    invalid.pending_component_choice.as_mut().unwrap().effect = 1;
    invalid
        .pending_component_choice
        .as_mut()
        .unwrap()
        .candidates[0] = u32::MAX;
    assert_eq!(
        rejection(&pack, &invalid),
        WireErrorKind::InvalidContentReference
    );
}

fn assert_evaluated_origin(pack: &CardPack, message: &proto::ReferenceGraph) {
    let mut evaluated = message.clone();
    evaluated
        .pending_component_choice
        .as_mut()
        .unwrap()
        .evaluated_draw = Some(proto::EvaluatedComponentDraw {
        object: 9,
        remaining_draws: 3,
    });
    let graph = decode_reference_graph(&evaluated.encode_to_vec(), pack).expect("evaluated draw");
    assert_eq!(
        decode_reference_graph(&encode_reference_graph(&graph).unwrap(), pack).unwrap(),
        graph
    );
    let mut forged = evaluated.clone();
    forged
        .pending_component_choice
        .as_mut()
        .unwrap()
        .learn_spell = Some(9);
    assert_eq!(rejection(pack, &forged), WireErrorKind::InvalidDomain);
    forged
        .pending_component_choice
        .as_mut()
        .unwrap()
        .learn_spell = None;
    forged.pending_component_choice.as_mut().unwrap().effect = 0;
    assert_eq!(rejection(pack, &forged), WireErrorKind::InvalidDomain);
    forged.pending_component_choice.as_mut().unwrap().effect = 1;
    forged
        .pending_component_choice
        .as_mut()
        .unwrap()
        .evaluated_draw
        .as_mut()
        .unwrap()
        .remaining_draws = 0;
    assert_eq!(rejection(pack, &forged), WireErrorKind::InvalidDomain);
}
