//! The checked counter-kind and placement-time rows shared by object codecs.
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
    if values.len() > vizier_content_magic::GrantedKeyword::COUNTERS.len() {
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
