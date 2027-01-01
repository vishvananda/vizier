//! Bounded recipient history component codecs. Integrity and native fold
//! validation are not authentication, disclosure or containing-view admission.
#![forbid(clippy::wildcard_enum_match_arm)]

use prost::Message;
use vizier_core::PlayerId;
use vizier_magic::CardPack;
use vizier_magic::recipient::ObservationHeader;
use vizier_magic::recipient::history::{
    HistoryBatch, HistoryCheckpoint, HistoryCoverage, HistoryError, HistoryFlowCheckpoint,
    HistoryUnknown, MAX_HISTORY_FACTS, MAX_HISTORY_FLOWS, MAX_HISTORY_PLAYERS, RulesHistoryFold,
};
use vizier_magic::state::{HistoryFacts, RULES_HISTORY_FAMILY_COUNT, RulesHistory};
use vizier_protocol::vizier::recipient::v1 as wire;

use super::recipient_knowledge::{
    RecipientKnowledgeCodecError, decode_cursor, decode_position, decode_scope, encode_position,
    encode_scope,
};

#[path = "recipient_history_facts.rs"]
mod facts;
#[path = "recipient_history_observations.rs"]
mod observations;
#[cfg(test)]
#[path = "recipient_history_tests.rs"]
mod tests;
#[path = "recipient_history_values.rs"]
mod values;

pub const RECIPIENT_HISTORY_CODEC_VERSION: u32 = 8;
pub const MAXIMUM_RECIPIENT_HISTORY_BYTES: usize = 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecipientHistoryCodecError {
    TooLarge,
    Malformed,
    UnsupportedVersion,
    Noncanonical,
    MissingField(&'static str),
    InvalidField(&'static str),
    Content,
    Scope(RecipientKnowledgeCodecError),
    History(HistoryError),
}

type Error = RecipientHistoryCodecError;
type Result<T> = std::result::Result<T, Error>;

/// Encodes a validated, recipient-permitted fold checkpoint. This does not
/// supply independent primitive evidence for the summaries in that checkpoint.
/// # Errors
/// Rejects an encoded component exceeding the wire bound.
pub fn encode_recipient_history_checkpoint(fold: &RulesHistoryFold) -> Result<Vec<u8>> {
    let checkpoint = fold.checkpoint();
    encode_checkpoint(&checkpoint)
}

pub(super) fn encode_checkpoint(checkpoint: &HistoryCheckpoint) -> Result<Vec<u8>> {
    let cursor = checkpoint.cursor.record();
    bounded(&wire::HistoryCheckpoint {
        schema_version: RECIPIENT_HISTORY_CODEC_VERSION,
        cursor: Some(wire::Cursor {
            scope: Some(encode_scope(&cursor.scope)),
            head: Some(encode_position(cursor.head)),
            last: cursor.last.map(encode_position),
        }),
        projection_epoch: checkpoint.projection_epoch,
        players: checkpoint.players.iter().map(|player| player.0).collect(),
        flows: checkpoint.flows.iter().map(encode_flow).collect(),
    })
}

/// Restores a checkpoint for the pinned pack. The caller authenticates its
/// producer and binds it to the containing view before admitting it for play.
/// # Errors
/// Rejects malformed, oversized, noncanonical, foreign or invalid checkpoints.
pub fn decode_recipient_history_checkpoint(
    bytes: &[u8],
    pack: &CardPack,
) -> Result<RulesHistoryFold> {
    let message: wire::HistoryCheckpoint = decode_canonical(bytes)?;
    version(message.schema_version)?;
    if message.players.len() > MAX_HISTORY_PLAYERS || message.flows.len() > MAX_HISTORY_FLOWS {
        return Err(Error::TooLarge);
    }
    if message
        .flows
        .iter()
        .map(|flow| flow.facts.len())
        .sum::<usize>()
        > MAX_HISTORY_FACTS
    {
        return Err(Error::TooLarge);
    }
    let cursor = decode_cursor(required(message.cursor, "cursor")?).map_err(Error::Scope)?;
    let scope = cursor.record().scope;
    if scope.rules != pack.ruleset().hash() || scope.content != pack.canonical_hash() {
        return Err(Error::Content);
    }
    let fold = RulesHistoryFold::restore(HistoryCheckpoint {
        cursor,
        projection_epoch: message.projection_epoch,
        players: message.players.into_iter().map(PlayerId).collect(),
        flows: message
            .flows
            .into_iter()
            .map(|flow| decode_flow(flow, pack))
            .collect::<Result<_>>()?,
    })
    .map_err(Error::History)?;
    // The fold owns canonical flow ordering as well as semantic validation.
    if encode_recipient_history_checkpoint(&fold)? != bytes {
        return Err(Error::Noncanonical);
    }
    Ok(fold)
}

/// Encodes a primitive delta only after the same native fold used by decoding
/// has accepted it. `base` remains unchanged, including on validation failure.
/// # Errors
/// Rejects invalid receipts, bounds, epochs, primitives and family domains.
pub fn encode_recipient_history_batch(
    base: &RulesHistoryFold,
    header: ObservationHeader,
    batch: &HistoryBatch,
) -> Result<Vec<u8>> {
    base.clone()
        .apply_batch(header, batch)
        .map_err(Error::History)?;
    encode_admitted_batch(header, batch)
}

// The containing-root encoder calls this only through an admitted native view.
pub(super) fn encode_admitted_batch(
    header: ObservationHeader,
    batch: &HistoryBatch,
) -> Result<Vec<u8>> {
    bounded(&wire::HistoryBatchDelivery {
        schema_version: RECIPIENT_HISTORY_CODEC_VERSION,
        scope: Some(encode_scope(&header.scope)),
        previous: Some(encode_position(header.previous)),
        next: Some(encode_position(header.next)),
        projection_epoch: batch.projection_epoch,
        records: batch
            .records
            .iter()
            .map(observations::encode_record)
            .collect(),
    })
}

/// Applies one permitted primitive delta atomically. Exact duplicate delivery
/// returns false; a gap or conflict leaves both the head and summaries intact.
/// This does not make a pending-prefix fold committed or admit a `PlayerView`.
/// # Errors
/// Rejects malformed, noncanonical, out-of-order and semantically invalid deltas.
pub fn apply_recipient_history_batch(bytes: &[u8], fold: &mut RulesHistoryFold) -> Result<bool> {
    let (header, batch) = decode_batch(bytes)?;
    fold.apply_batch(header, &batch).map_err(Error::History)
}

pub(super) fn decode_batch(bytes: &[u8]) -> Result<(ObservationHeader, HistoryBatch)> {
    let message: wire::HistoryBatchDelivery = decode_canonical(bytes)?;
    version(message.schema_version)?;
    observations::check_record_bounds(&message.records)?;
    let header = ObservationHeader {
        scope: decode_scope(required(message.scope, "scope")?).map_err(Error::Scope)?,
        previous: decode_position(required(message.previous, "previous")?).map_err(Error::Scope)?,
        next: decode_position(required(message.next, "next")?).map_err(Error::Scope)?,
    };
    let batch = HistoryBatch {
        projection_epoch: message.projection_epoch,
        records: message
            .records
            .into_iter()
            .map(observations::decode_record)
            .collect::<Result<_>>()?,
    };
    Ok((header, batch))
}

fn encode_flow(flow: &HistoryFlowCheckpoint) -> wire::HistoryFlowCheckpoint {
    wire::HistoryFlowCheckpoint {
        baseline: Some(values::encode_baseline(&flow.baseline)),
        coverage: flow
            .coverage
            .iter()
            .enumerate()
            .map(|(index, coverage)| wire::HistoryFamilyCoverage {
                family: values::family_tag(index),
                coverage: encode_coverage(*coverage) as i32,
            })
            .collect(),
        facts: flow.summary.facts.iter().map(facts::encode).collect(),
    }
}

fn decode_flow(
    flow: wire::HistoryFlowCheckpoint,
    pack: &CardPack,
) -> Result<HistoryFlowCheckpoint> {
    if flow.coverage.len() != RULES_HISTORY_FAMILY_COUNT {
        return Err(Error::InvalidField("coverage"));
    }
    let mut coverage = [HistoryCoverage::Complete; RULES_HISTORY_FAMILY_COUNT];
    for (index, entry) in flow.coverage.into_iter().enumerate() {
        if entry.family != values::family_tag(index) {
            return Err(Error::InvalidField("coverage.family"));
        }
        coverage[index] = decode_coverage(entry.coverage)?;
    }
    Ok(HistoryFlowCheckpoint {
        baseline: values::decode_baseline(required(flow.baseline, "flow.baseline")?)?,
        coverage,
        summary: RulesHistory {
            facts: HistoryFacts::from(
                flow.facts
                    .into_iter()
                    .map(|fact| {
                        let fact = facts::decode(fact)?;
                        if !fact.kind.valid_cast_names(pack.catalog()) {
                            return Err(Error::Content);
                        }
                        Ok(fact)
                    })
                    .collect::<Result<Vec<_>>>()?,
            ),
        },
    })
}

fn encode_coverage(coverage: HistoryCoverage) -> wire::HistoryCoverage {
    match coverage {
        HistoryCoverage::Complete => wire::HistoryCoverage::Complete,
        HistoryCoverage::Unknown(HistoryUnknown::AbsentBaseline) => {
            wire::HistoryCoverage::AbsentBaseline
        }
        HistoryCoverage::Unknown(HistoryUnknown::MissingSegment) => {
            wire::HistoryCoverage::MissingSegment
        }
        HistoryCoverage::Unknown(HistoryUnknown::UnsupportedEvidence) => {
            wire::HistoryCoverage::UnsupportedEvidence
        }
    }
}

fn decode_coverage(value: i32) -> Result<HistoryCoverage> {
    Ok(match wire::HistoryCoverage::try_from(value) {
        Ok(wire::HistoryCoverage::Complete) => HistoryCoverage::Complete,
        Ok(wire::HistoryCoverage::AbsentBaseline) => {
            HistoryCoverage::Unknown(HistoryUnknown::AbsentBaseline)
        }
        Ok(wire::HistoryCoverage::MissingSegment) => {
            HistoryCoverage::Unknown(HistoryUnknown::MissingSegment)
        }
        Ok(wire::HistoryCoverage::UnsupportedEvidence) => {
            HistoryCoverage::Unknown(HistoryUnknown::UnsupportedEvidence)
        }
        Ok(wire::HistoryCoverage::Unspecified) | Err(_) => {
            return Err(Error::InvalidField("coverage"));
        }
    })
}

fn required<T>(value: Option<T>, field: &'static str) -> Result<T> {
    value.ok_or(Error::MissingField(field))
}

fn version(value: u32) -> Result<()> {
    if value == RECIPIENT_HISTORY_CODEC_VERSION {
        Ok(())
    } else {
        Err(Error::UnsupportedVersion)
    }
}

fn bounded(message: &impl Message) -> Result<Vec<u8>> {
    if message.encoded_len() > MAXIMUM_RECIPIENT_HISTORY_BYTES {
        return Err(Error::TooLarge);
    }
    Ok(message.encode_to_vec())
}

fn decode_canonical<M: Message + Default>(bytes: &[u8]) -> Result<M> {
    if bytes.len() > MAXIMUM_RECIPIENT_HISTORY_BYTES {
        return Err(Error::TooLarge);
    }
    let message = M::decode(bytes).map_err(|_| Error::Malformed)?;
    // Unknown fields, duplicate singular/oneof tags and nonminimal encodings
    // are not silently normalized into an admitted history component.
    if message.encode_to_vec() != bytes {
        return Err(Error::Noncanonical);
    }
    Ok(message)
}
