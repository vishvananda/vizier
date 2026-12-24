//! Only ordered, recipient-local as-copy answers cross this boundary.
#![forbid(clippy::wildcard_enum_match_arm)]

use super::{Wired, invalid, proto, required};
use vizier_magic::{AnalysisHandle, MAX_ENUMERATED_OBJECT_POSITIONS};

pub(super) fn encode(answers: &[Option<AnalysisHandle>]) -> proto::EffectCopyEntry {
    use proto::entry_copy_answer::Answer;
    proto::EffectCopyEntry {
        prior: answers
            .iter()
            .map(|answer| proto::EntryCopyAnswer {
                answer: Some(match answer {
                    Some(handle) => Answer::CopyFrom(handle.0),
                    None => Answer::Decline(true),
                }),
            })
            .collect(),
    }
}

fn decode(encoded: proto::EffectCopyEntry) -> Wired<Vec<Option<AnalysisHandle>>> {
    use proto::entry_copy_answer::Answer;
    const FIELD: &str = "graph.effect_copy_entry";
    if encoded.prior.len() > MAX_ENUMERATED_OBJECT_POSITIONS {
        return Err(invalid(FIELD));
    }
    encoded
        .prior
        .into_iter()
        .map(|row| match required(row.answer, FIELD)? {
            Answer::CopyFrom(handle) if handle != 0 => Ok(Some(AnalysisHandle(handle))),
            Answer::Decline(true) => Ok(None),
            Answer::CopyFrom(_) | Answer::Decline(false) => Err(invalid(FIELD)),
        })
        .collect()
}

pub(super) fn decode_optional(
    encoded: Option<proto::EffectCopyEntry>,
) -> Wired<Option<Vec<Option<AnalysisHandle>>>> {
    encoded.map(decode).transpose()
}

#[cfg(test)]
mod tests {
    use super::*;
    use proto::entry_copy_answer::Answer;

    #[test]
    fn copy_prefix_round_trips_and_rejects_invalid_answers() {
        let prior = vec![Some(AnalysisHandle(4)), None];
        assert_eq!(decode(encode(&prior)).unwrap(), prior);

        for answer in [
            None,
            Some(Answer::CopyFrom(0)),
            Some(Answer::Decline(false)),
        ] {
            let malformed = proto::EffectCopyEntry {
                prior: vec![proto::EntryCopyAnswer { answer }],
            };
            assert!(decode(malformed).is_err());
        }
    }
}
