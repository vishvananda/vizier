//! Bounded checkpoint encoding for uncommitted APNAP elections.
#![forbid(clippy::wildcard_enum_match_arm)]

use super::{
    WireError, WireErrorKind, decode_object_id, decode_player, encode_object_id, encode_player,
    private, required,
};
use private::InFlightBatchOptionalPaymentAnswer as WireAnswer;
use private::in_flight_batch_optional_payment_answer::Election;
use vizier_core::ObjectId;
use vizier_magic::{
    BatchOptionalPaymentAnswer, BatchPaymentElection, MAX_ENUMERATED_OBJECT_CANDIDATES,
};

pub(super) fn encode(answers: &[BatchOptionalPaymentAnswer<ObjectId>]) -> Vec<WireAnswer> {
    answers
        .iter()
        .map(|answer| WireAnswer {
            player: Some(encode_player(answer.player)),
            election: Some(match &answer.election {
                BatchPaymentElection::Decline => Election::Decline(true),
                BatchPaymentElection::Damage => Election::Damage(true),
                BatchPaymentElection::Sacrifice(objects) => {
                    Election::Sacrifice(private::InFlightBatchPaymentSacrifices {
                        objects: objects.iter().copied().map(encode_object_id).collect(),
                    })
                }
            }),
        })
        .collect()
}

pub(super) fn decode(
    answers: Vec<WireAnswer>,
) -> Result<Vec<BatchOptionalPaymentAnswer<ObjectId>>, WireError> {
    if answers.len() > MAX_ENUMERATED_OBJECT_CANDIDATES {
        return Err(invalid());
    }
    answers
        .into_iter()
        .map(|answer| {
            let election = match required(answer.election, "batch_payment.election")? {
                Election::Decline(true) => BatchPaymentElection::Decline,
                Election::Damage(true) => BatchPaymentElection::Damage,
                Election::Sacrifice(value)
                    if (1..=MAX_ENUMERATED_OBJECT_CANDIDATES).contains(&value.objects.len()) =>
                {
                    BatchPaymentElection::Sacrifice(
                        value
                            .objects
                            .into_iter()
                            .map(decode_object_id)
                            .collect::<Result<_, _>>()?,
                    )
                }
                Election::Decline(false) | Election::Damage(false) | Election::Sacrifice(_) => {
                    return Err(invalid());
                }
            };
            Ok(BatchOptionalPaymentAnswer {
                player: decode_player(required(answer.player, "batch_payment.player")?),
                election,
            })
        })
        .collect()
}

fn invalid() -> WireError {
    WireError::new(WireErrorKind::InvalidInFlight, "batch_payment")
}
