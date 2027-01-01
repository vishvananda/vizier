//! The retained choice of counters in a checkpoint.

use vizier_protocol::vizier::mtg::private::v2 as private;

use super::super::super::{
    WireError, decode_counter_kind_id, decode_object_id, decode_player, encode_counter_kind_id,
    encode_object_id, encode_player, required,
};
use super::super::invalid;
use crate::state::{CounterChoiceInstruction, CounterNumberPick};

pub(super) fn encode(request: &CounterChoiceInstruction) -> private::EvaluationCounterChoice {
    private::EvaluationCounterChoice {
        player: Some(encode_player(request.player)),
        holders: request
            .holders
            .iter()
            .copied()
            .map(encode_object_id)
            .collect(),
        destination: request.destination.map(encode_object_id),
        donor: request.donor.map(encode_object_id),
        minimum: request.minimum,
        maximum: request.maximum,
        picks: request.picks.iter().copied().map(encode_pick).collect(),
        kind: request.kind.map(encode_counter_kind_id),
    }
}

fn encode_pick(pick: CounterNumberPick) -> private::EvaluationCounterPick {
    private::EvaluationCounterPick {
        holder: u32::from(pick.holder),
        kind: Some(encode_counter_kind_id(pick.kind)),
        number: u32::from(pick.number),
        more: pick.more,
    }
}

pub(super) fn decode(
    request: private::EvaluationCounterChoice,
) -> Result<CounterChoiceInstruction, WireError> {
    let bound = usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS);
    if request.holders.len() > bound
        || request.picks.len() > bound
        || request.minimum > request.maximum
    {
        return Err(invalid());
    }
    let kind = request
        .kind
        .map(|kind| decode_counter_kind_id(Some(kind), "evaluation.counter_choice.filter"))
        .transpose()?;
    let picks = request
        .picks
        .into_iter()
        .map(decode_pick)
        .collect::<Result<Vec<_>, _>>()?;
    let mut total = 0_u32;
    let mut previous: Option<(_, bool)> = None;
    for pick in &picks {
        let pair = (pick.holder, pick.kind);
        if usize::from(pick.holder) >= request.holders.len()
            || kind.is_some_and(|filter| filter != pick.kind)
            || pick.number > 62
            || (pick.more && pick.number != 62)
            || previous.is_some_and(|(last, more)| {
                pair < last || (pair == last && !more) || (pair != last && more)
            })
        {
            return Err(invalid());
        }
        total = total
            .checked_add(u32::from(pick.number))
            .ok_or_else(invalid)?;
        if total > request.maximum {
            return Err(invalid());
        }
        previous = Some((pair, pick.more));
    }
    let decoded = CounterChoiceInstruction {
        player: decode_player(required(
            request.player,
            "evaluation.counter_choice.player",
        )?),
        holders: request
            .holders
            .into_iter()
            .map(decode_object_id)
            .collect::<Result<_, _>>()?,
        destination: request.destination.map(decode_object_id).transpose()?,
        donor: request.donor.map(decode_object_id).transpose()?,
        minimum: request.minimum,
        maximum: request.maximum,
        picks,
        kind,
    };
    decoded
        .valid_direction()
        .then_some(decoded)
        .ok_or_else(invalid)
}

fn decode_pick(pick: private::EvaluationCounterPick) -> Result<CounterNumberPick, WireError> {
    Ok(CounterNumberPick {
        holder: u16::try_from(pick.holder).map_err(|_| invalid())?,
        kind: decode_counter_kind_id(pick.kind, "evaluation.counter_choice.kind")?,
        number: u8::try_from(pick.number).map_err(|_| invalid())?,
        more: pick.more,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::CounterKindId;
    use vizier_core::{ObjectId, PlayerId};

    fn choice(kind: Option<CounterKindId>) -> CounterChoiceInstruction {
        CounterChoiceInstruction {
            player: PlayerId(1),
            holders: vec![ObjectId::from_parts(53, 1), ObjectId::from_parts(54, 1)],
            destination: Some(ObjectId::from_parts(55, 1)),
            donor: None,
            minimum: 0,
            maximum: 100,
            kind,
            picks: vec![
                CounterNumberPick {
                    holder: 0,
                    kind: CounterKindId(14),
                    number: 62,
                    more: true,
                },
                CounterNumberPick {
                    holder: 0,
                    kind: CounterKindId(14),
                    number: 3,
                    more: false,
                },
                CounterNumberPick {
                    holder: 1,
                    kind: CounterKindId(14),
                    number: 1,
                    more: false,
                },
            ],
        }
    }

    #[test]
    fn divided_move_binds_one_donor_and_distinct_destinations() {
        let mut request = choice(Some(CounterKindId(14)));
        request.maximum = u32::MAX;
        request.donor = request.destination.take();
        assert_eq!(decode(encode(&request)).unwrap(), request);
        let mut conflicting = request.clone();
        conflicting.destination = request.donor;
        assert!(decode(encode(&conflicting)).is_err());
        let mut duplicate = request.clone();
        duplicate.holders[1] = duplicate.holders[0];
        assert!(decode(encode(&duplicate)).is_err());
        let mut unrestricted = request.clone();
        unrestricted.kind = None;
        assert!(decode(encode(&unrestricted)).is_err());
        request.donor = Some(request.holders[0]);
        assert!(decode(encode(&request)).is_err());
    }

    #[test]
    fn counter_choice_filter_matrix_and_invalid_picks() {
        for kind in [None, Some(CounterKindId(14))] {
            let request = choice(kind);
            assert_eq!(decode(encode(&request)).unwrap(), request);
        }
        let valid = encode(&choice(Some(CounterKindId(14))));
        let mut wrong_kind = valid.clone();
        wrong_kind.picks[0].kind = Some(encode_counter_kind_id(CounterKindId(15)));
        assert!(decode(wrong_kind).is_err());
        let mut bad_holder = valid.clone();
        bad_holder.picks[0].holder = 2;
        assert!(decode(bad_holder).is_err());
        let mut bad_chunk = valid.clone();
        bad_chunk.picks[0].number = 61;
        assert!(decode(bad_chunk).is_err());
        let mut duplicate = valid.clone();
        duplicate.picks[0].more = false;
        assert!(decode(duplicate).is_err());
        let mut over_maximum = valid.clone();
        over_maximum.maximum = 65;
        assert!(decode(over_maximum).is_err());
        let mut absent_pick_kind = valid;
        absent_pick_kind.picks[0].kind = None;
        assert!(decode(absent_pick_kind).is_err());
    }
}
