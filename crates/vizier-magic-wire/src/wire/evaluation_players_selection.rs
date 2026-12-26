//! Durable finished answers of players who each choose objects of theirs.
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
    let mut players = BTreeSet::new();
    let mut answers = Vec::with_capacity(value.answers.len());
    for answer in value.answers {
        let player = decode_player(required(
            answer.player,
            "evaluation.players_selection.answer",
        )?);
        let objects = decode_objects(answer.objects)?;
        if !players.insert(player)
            || objects.len() > usize::from(maximum)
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
    Ok(PlayersObjectSelectionInstruction {
        player: decode_player(required(
            value.player,
            "evaluation.players_selection.player",
        )?),
        choosers: ChoosingPlayers::from_operand(i64::from(value.choosers))
            .ok_or_else(super::super::invalid)?,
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
    })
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
