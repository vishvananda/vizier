//! One suspended mana payment of a resolving instruction.
use super::{WireError, decode_player, encode_player, required};
use crate::state::{ManaPaymentInstruction, ManaPaymentSettlement, ManaRequirement};
use vizier_protocol::vizier::mtg::private::v2 as private;

pub(super) fn encode(request: &ManaPaymentInstruction) -> private::EvaluationManaPayment {
    let player = Some(encode_player(request.player));
    match request.settlement {
        ManaPaymentSettlement::WaterbendOrDiscard(discard_count) => {
            private::EvaluationManaPayment {
                player,
                cost: request.generic_amount(),
                discard_count: u32::from(discard_count),
                requirements: Vec::new(),
                answer: None,
            }
        }
        ManaPaymentSettlement::Answer(register) => private::EvaluationManaPayment {
            player,
            cost: 0,
            discard_count: 0,
            requirements: request
                .cost
                .iter()
                .map(super::super::super::encode_requirement)
                .collect(),
            answer: Some(u32::from(register)),
        },
    }
}

pub(super) fn decode(
    request: private::EvaluationManaPayment,
) -> Result<ManaPaymentInstruction, WireError> {
    let player = decode_player(required(request.player, "evaluation.mana_payment.player")?);
    let invalid = super::super::invalid;
    let (cost, settlement) = if let Some(register) = request.answer {
        if request.cost != 0
            || request.discard_count != 0
            || request.requirements.len() > usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)
        {
            return Err(invalid());
        }
        (
            request
                .requirements
                .into_iter()
                .map(super::super::super::decode_requirement)
                .collect::<Result<Vec<_>, _>>()?,
            ManaPaymentSettlement::Answer(u16::try_from(register).map_err(|_| invalid())?),
        )
    } else {
        if !request.requirements.is_empty() {
            return Err(invalid());
        }
        (
            vec![ManaRequirement::Generic(i64::from(request.cost).into())],
            ManaPaymentSettlement::WaterbendOrDiscard(
                u16::try_from(request.discard_count).map_err(|_| invalid())?,
            ),
        )
    };
    Ok(ManaPaymentInstruction {
        player,
        cost,
        settlement,
    })
}
