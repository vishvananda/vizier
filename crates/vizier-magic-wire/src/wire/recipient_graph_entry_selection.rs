//! Recipient-local handles of the cards behind a waiting entry question.
#![forbid(clippy::wildcard_enum_match_arm)]

use super::{Wired, invalid, proto};
use vizier_magic::{AnalysisHandle, MAX_ENUMERATED_OBJECT_POSITIONS};

pub(super) fn encode(entrants: Option<&[AnalysisHandle]>) -> Option<proto::EntrySelection> {
    entrants.map(|entrants| proto::EntrySelection {
        entrants: entrants.iter().map(|handle| handle.0).collect(),
    })
}

pub(super) fn decode(encoded: Option<proto::EntrySelection>) -> Wired<Option<Vec<AnalysisHandle>>> {
    encoded.map(decode_entrants).transpose()
}

fn decode_entrants(encoded: proto::EntrySelection) -> Wired<Vec<AnalysisHandle>> {
    const FIELD: &str = "graph.entry_selection";
    if encoded.entrants.len() > MAX_ENUMERATED_OBJECT_POSITIONS {
        return Err(invalid(FIELD));
    }
    encoded
        .entrants
        .into_iter()
        .map(|handle| {
            if handle == 0 {
                Err(invalid(FIELD))
            } else {
                Ok(AnalysisHandle(handle))
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selection_round_trips_and_rejects_a_missing_handle() {
        let entrants = vec![AnalysisHandle(4), AnalysisHandle(9)];
        assert_eq!(
            decode(encode(Some(&entrants))).unwrap(),
            Some(entrants.clone())
        );
        assert!(decode(Some(proto::EntrySelection { entrants: vec![0] })).is_err());
    }
}
