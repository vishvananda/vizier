//! Recipient-local identities for uncommitted APNAP payment elections.
#![forbid(clippy::wildcard_enum_match_arm)]

use super::{Wired, invalid};
use proto::BatchOptionalPaymentAnswer as WireAnswer;
use proto::batch_optional_payment_answer::Election;
use vizier_core::PlayerId;
use vizier_magic::{
    AnalysisHandle, BatchOptionalPaymentAnswer, BatchPaymentElection,
    MAX_ENUMERATED_OBJECT_CANDIDATES,
};
use vizier_protocol::vizier::recipient::v1 as proto;

pub(super) fn encode(answers: &[BatchOptionalPaymentAnswer<AnalysisHandle>]) -> Vec<WireAnswer> {
    answers
        .iter()
        .map(|answer| WireAnswer {
            player: answer.player.0,
            election: Some(match &answer.election {
                BatchPaymentElection::Decline => Election::Decline(true),
                BatchPaymentElection::Damage => Election::Damage(true),
                BatchPaymentElection::Sacrifice(objects) => {
                    Election::Sacrifice(proto::BatchPaymentSacrifices {
                        objects: objects.iter().map(|handle| handle.0).collect(),
                    })
                }
            }),
        })
        .collect()
}

pub(super) fn decode(
    answers: Vec<WireAnswer>,
) -> Wired<Vec<BatchOptionalPaymentAnswer<AnalysisHandle>>> {
    if answers.len() > MAX_ENUMERATED_OBJECT_CANDIDATES {
        return Err(invalid("graph.batch_optional_payment_answers"));
    }
    answers
        .into_iter()
        .map(|answer| {
            if answer.player == 0 {
                return Err(invalid("graph.batch_optional_payment.player"));
            }
            let election = match answer.election {
                Some(Election::Decline(true)) => BatchPaymentElection::Decline,
                Some(Election::Damage(true)) => BatchPaymentElection::Damage,
                Some(Election::Sacrifice(value))
                    if (1..=MAX_ENUMERATED_OBJECT_CANDIDATES).contains(&value.objects.len())
                        && value.objects.iter().all(|handle| *handle != 0) =>
                {
                    BatchPaymentElection::Sacrifice(
                        value.objects.into_iter().map(AnalysisHandle).collect(),
                    )
                }
                Some(
                    Election::Decline(false) | Election::Damage(false) | Election::Sacrifice(_),
                )
                | None => return Err(invalid("graph.batch_optional_payment.election")),
            };
            Ok(BatchOptionalPaymentAnswer {
                player: PlayerId(answer.player),
                election,
            })
        })
        .collect()
}
