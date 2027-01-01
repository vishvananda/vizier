//! Durable finished answers of players who each choose objects of theirs.
#![forbid(clippy::wildcard_enum_match_arm)]

use std::collections::BTreeSet;

use vizier_core::ObjectId;
use vizier_protocol::vizier::mtg::private::v2 as private;
use vizier_rules::ChoosingPlayers;

use super::super::super::{
    WireError, decode_object_id, decode_player, encode_object_id, encode_player, required,
};
use crate::state::{PlayerObjectAnswer, PlayersObjectSelectionInstruction};

pub(super) fn encode(
    value: &PlayersObjectSelectionInstruction,
) -> private::EvaluationPlayersObjectSelection {
    let (set_test, set_bound, set_groups) =
        super::object_selection::encode_test(value.test.as_ref());
    private::EvaluationPlayersObjectSelection {
        player: Some(encode_player(value.player)),
        choosers: u32::try_from(value.choosers.operand()).expect("known choosers"),
        candidates: value
            .candidates
            .iter()
            .copied()
            .map(encode_object_id)
            .collect(),
        minimum: u32::from(value.minimum),
        maximum: u32::from(value.maximum),
        hands: value.hands,
        answers: value
            .answers
            .iter()
            .map(
                |answer| private::evaluation_players_object_selection::Answer {
                    player: Some(encode_player(answer.player)),
                    objects: answer
                        .objects
                        .iter()
                        .copied()
                        .map(encode_object_id)
                        .collect(),
                },
            )
            .collect(),
        descriptions: value
            .descriptions
            .iter()
            .map(|description| private::EvaluationObjectGroup {
                objects: description.iter().copied().map(encode_object_id).collect(),
            })
            .collect(),
        set_test,
        set_bound,
        set_groups,
    }
}

pub(super) fn decode(
    value: private::EvaluationPlayersObjectSelection,
) -> Result<PlayersObjectSelectionInstruction, WireError> {
    let bound = |number: u32| {
        u16::try_from(number)
            .ok()
            .filter(|number| *number <= vizier_rules::MAXIMUM_BOUNDED_ITEMS)
            .ok_or_else(super::super::invalid)
    };
    let minimum = bound(value.minimum)?;
    let maximum = bound(value.maximum)?;
    let candidates = decode_objects(value.candidates)?;
    if minimum > maximum || value.answers.len() > usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS) {
        return Err(super::super::invalid());
    }
    let offered = candidates.iter().copied().collect::<BTreeSet<_>>();
    let choosers = ChoosingPlayers::from_operand(i64::from(value.choosers))
        .ok_or_else(super::super::invalid)?;
    let mut answers = Vec::with_capacity(value.answers.len());
    for answer in value.answers {
        let player = decode_player(required(
            answer.player,
            "evaluation.players_selection.answer",
        )?);
        let objects = decode_objects(answer.objects)?;
        if objects.len() > usize::from(maximum)
            || objects.iter().any(|object| !offered.contains(object))
        {
            return Err(super::super::invalid());
        }
        answers.push(PlayerObjectAnswer { player, objects });
    }
    if value.descriptions.len() > vizier_rules::MAXIMUM_DESCRIPTIONS {
        return Err(super::super::invalid());
    }
    let descriptions = value
        .descriptions
        .into_iter()
        .map(|description| decode_objects(description.objects))
        .collect::<Result<Vec<_>, _>>()?;
    let request = PlayersObjectSelectionInstruction {
        player: decode_player(required(
            value.player,
            "evaluation.players_selection.player",
        )?),
        choosers,
        candidates,
        minimum,
        maximum,
        hands: value.hands,
        answers,
        descriptions,
        test: super::object_selection::decode_test(
            value.set_test,
            value.set_bound,
            value.set_groups,
        )?,
    };
    request
        .valid_answer_sequence()
        .then_some(request)
        .ok_or_else(super::super::invalid)
}

fn decode_objects(
    values: Vec<vizier_protocol::vizier::core::v1::ObjectId>,
) -> Result<Vec<ObjectId>, WireError> {
    if values.len() > usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS) {
        return Err(super::super::invalid());
    }
    let objects = values
        .into_iter()
        .map(decode_object_id)
        .collect::<Result<Vec<_>, _>>()?;
    if objects.iter().collect::<BTreeSet<_>>().len() != objects.len() {
        return Err(super::super::invalid());
    }
    Ok(objects)
}

#[cfg(test)]
mod tests {
    use super::{ChoosingPlayers, ObjectId, PlayerObjectAnswer, PlayersObjectSelectionInstruction};
    use vizier_core::PlayerId;

    #[test]
    fn owner_edge_prefix_roundtrips_and_refuses_malformed_orders() {
        let player = PlayerId(2);
        let cards = [1, 2, 3, 4].map(|index| ObjectId::from_parts(index, 1));
        let answer = |objects| PlayerObjectAnswer { player, objects };
        let request = PlayersObjectSelectionInstruction {
            player: PlayerId(1),
            choosers: ChoosingPlayers::OwnerLibraryEdges,
            candidates: cards.to_vec(),
            minimum: 0,
            maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            hands: false,
            answers: vec![
                answer(vec![cards[0], cards[1]]),
                answer(vec![cards[1], cards[0]]),
                answer(vec![cards[3], cards[2]]),
            ],
            descriptions: Vec::new(),
            test: None,
        };
        let stored = super::encode(&request);
        assert_eq!(stored.choosers, 6);
        assert_eq!(super::decode(stored.clone()).unwrap(), request);
        for tag in [0, 3, 7, 255, u32::MAX] {
            let mut invalid = stored.clone();
            invalid.choosers = tag;
            assert!(super::decode(invalid).is_err());
        }
        let mut invalid = stored.clone();
        invalid.hands = true;
        assert!(super::decode(invalid).is_err());
        let mut invalid = stored.clone();
        invalid.answers.swap(1, 2);
        assert!(super::decode(invalid).is_err());
        let mut invalid = stored;
        invalid.answers[1].objects.pop();
        assert!(super::decode(invalid).is_err());
    }
}
