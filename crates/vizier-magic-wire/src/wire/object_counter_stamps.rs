//! The checked counter-kind and placement-time rows shared by object codecs.
#![forbid(clippy::wildcard_enum_match_arm)]
use std::collections::BTreeMap;

use crate::state::{CounterBag, CounterKindId, KeywordCounterStamps, keyword_counter_stamps};
use vizier_protocol::vizier::mtg::v2::KeywordCounterStamp;

use super::super::{WireError, WireErrorKind, decode_counter_kind_id, encode_counter_kind_id};

const FIELD: &str = "object.keyword_counter_stamps";

pub(crate) fn encode_keyword_counter_stamps<T>(
    values: Option<&BTreeMap<CounterKindId, T>>,
    timestamp: impl Fn(&T) -> u64,
) -> Vec<KeywordCounterStamp> {
    values
        .into_iter()
        .flat_map(BTreeMap::iter)
        .map(|(&kind, time)| KeywordCounterStamp {
            kind: Some(encode_counter_kind_id(kind)),
            timestamp: timestamp(time),
        })
        .collect()
}

pub(crate) fn decode_keyword_counter_stamps<T>(
    values: Vec<KeywordCounterStamp>,
    counters: &CounterBag,
    timestamp: impl Fn(u64) -> Result<T, WireError>,
) -> Result<KeywordCounterStamps<T>, WireError> {
    let invalid = || WireError::new(WireErrorKind::InvalidDomain, FIELD);
    if values.len() > keyword_counter_stamps::KIND_COUNT {
        return Err(invalid());
    }
    let mut decoded = BTreeMap::new();
    for value in values {
        let kind = decode_counter_kind_id(value.kind, FIELD)?;
        if decoded
            .last_key_value()
            .is_some_and(|(&prior, _)| prior >= kind)
        {
            return Err(invalid());
        }
        decoded.insert(kind, timestamp(value.timestamp)?);
    }
    let stamps = (!decoded.is_empty()).then(|| Box::new(decoded));
    if !keyword_counter_stamps::matches_bag(&stamps, counters) {
        return Err(invalid());
    }
    Ok(stamps)
}

#[test]
fn exalted_stamps_require_live_known_counters() {
    use crate::state::GameInt;
    let stamp = |kind| KeywordCounterStamp {
        kind: Some(encode_counter_kind_id(kind)),
        timestamp: 1,
    };
    let exalted = crate::counter_kind_id(vizier_content_magic::CounterKind::Exalted);
    let mut bag = CounterBag::default();
    bag.insert(exalted, GameInt::new(2));
    let decode = |rows| decode_keyword_counter_stamps(rows, &bag, Ok);
    assert!(decode(vec![stamp(exalted)]).is_ok());
    assert!(decode(Vec::new()).is_err());
    assert!(decode(vec![stamp(exalted), stamp(exalted)]).is_err());
    assert!(decode(vec![stamp(exalted), stamp(CounterKindId(255))]).is_err());
}
