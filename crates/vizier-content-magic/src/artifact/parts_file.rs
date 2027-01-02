//! The content of one match as one file: the descriptor and the core of a
//! release, the index shards of the declared cards and their fragments.
//!
//! A match is then portable without its release. The first two sections are the
//! same bytes for every match of a release, so a store can hold them once and
//! join the rest to them.
//!
//! The form is the eight magic bytes, then the descriptor and the core as
//! sections, a count and the index shards in prefix order, a count and the
//! fragments in Oracle ID order. A section is its length and its bytes, a shard
//! is its prefix and a section, and a fragment is its Oracle ID and a section.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use super::{
    Decoder, Encoder, FragmentInput, LoadedMatchContent, MAX_MATCH_BYTES, MatchParts, PartsError,
    ReleaseRoot, ShardInput, codec, directory, hash, load_match_content, prefix, section,
};

const MAGIC: &[u8; 8] = b"VZMATCH1";

/// Whether these bytes claim to be the content of one match.
#[must_use]
pub fn is_match_file(bytes: &[u8]) -> bool {
    bytes.starts_with(MAGIC)
}

/// Cuts the content of one match from a release directory.
///
/// # Errors
/// Refuses a changed or missing part and a card that the release does not have.
pub fn match_file(directory: &Path, oracle_ids: &[&str]) -> Result<Vec<u8>, PartsError> {
    let oracle_ids: BTreeSet<&str> = oracle_ids.iter().copied().collect();
    if let Some(unknown) = oracle_ids.iter().find(|oracle| prefix(oracle).is_err()) {
        return Err(PartsError::UnknownCard((*unknown).to_owned()));
    }
    directory::named_parts(directory, &oracle_ids, |parts| encode(&parts))
}

/// The first bytes of every match file of a release, for a store that holds
/// them once: the magic bytes, the descriptor and the core.
///
/// # Errors
/// Refuses a missing or changed part.
pub fn match_file_head(directory: &Path) -> Result<Vec<u8>, PartsError> {
    directory::named_parts(directory, &BTreeSet::new(), |parts| encode_head(&parts))
        .map(Encoder::finish)
}

/// Loads the content of one match from its file. The release is the one that
/// the file names: a caller that must have one release compares the root.
///
/// # Errors
/// Refuses what [`load_match_content`] refuses, parts out of order and bytes
/// after the last fragment.
pub fn load_match_file(bytes: &[u8]) -> Result<LoadedMatchContent, PartsError> {
    if bytes.len() > MAX_MATCH_BYTES {
        return Err(PartsError::LimitExceeded);
    }
    let body = bytes
        .strip_prefix(MAGIC.as_slice())
        .ok_or(PartsError::InvalidFormat)?;
    let mut decoder = Decoder::new(body)?;
    let descriptor = section(&mut decoder)?;
    let core = section(&mut decoder)?;
    let release = ReleaseRoot(hash(b"vizier-content-release-v1", descriptor));
    let committed = codec::decode_descriptor(descriptor, release)?;
    let mut shards = Vec::new();
    let mut ids = BTreeMap::new();
    for _ in 0..decoder.length(256)? {
        let number = decoder.u8()?;
        if shards
            .last()
            .is_some_and(|last: &ShardInput<'_>| last.prefix >= number)
        {
            return Err(PartsError::InvalidIndex);
        }
        let index = section(&mut decoder)?;
        let expected = committed.shards[usize::from(number)];
        for entry in codec::decode_shard(index, expected, number, usize::MAX)? {
            ids.insert(entry.oracle, entry.id);
        }
        shards.push(ShardInput {
            prefix: number,
            bytes: index,
        });
    }
    let mut cards: Vec<(String, &[u8])> = Vec::new();
    for _ in 0..decoder.length(ids.len())? {
        let oracle = decoder.string()?;
        if cards.last().is_some_and(|(last, _)| *last >= oracle) {
            return Err(PartsError::InventoryMismatch);
        }
        cards.push((oracle, section(&mut decoder)?));
    }
    decoder.finish()?;
    let roots = cards
        .iter()
        .map(|(oracle, _)| ids.get(oracle).copied())
        .collect::<Option<BTreeSet<_>>>()
        .ok_or(PartsError::InventoryMismatch)?;
    let fragments = cards
        .iter()
        .map(|(oracle_id, bytes)| FragmentInput { oracle_id, bytes })
        .collect::<Vec<_>>();
    load_match_content(MatchParts {
        release,
        descriptor,
        core,
        roots: &roots,
        shards: &shards,
        fragments: &fragments,
    })
}

fn encode_head(parts: &MatchParts<'_>) -> Result<Encoder, PartsError> {
    let mut encoder = Encoder::default();
    encoder.raw(MAGIC);
    put_section(&mut encoder, parts.descriptor)?;
    put_section(&mut encoder, parts.core)?;
    Ok(encoder)
}

fn encode(parts: &MatchParts<'_>) -> Result<Vec<u8>, PartsError> {
    let mut encoder = encode_head(parts)?;
    encoder.len(parts.shards.len())?;
    for shard in parts.shards {
        encoder.u8(shard.prefix);
        put_section(&mut encoder, shard.bytes)?;
    }
    encoder.len(parts.fragments.len())?;
    for fragment in parts.fragments {
        encoder.string(fragment.oracle_id)?;
        put_section(&mut encoder, fragment.bytes)?;
    }
    Ok(encoder.finish())
}

fn put_section(encoder: &mut Encoder, bytes: &[u8]) -> Result<(), PartsError> {
    encoder.u32(u32::try_from(bytes.len()).map_err(|_| PartsError::LimitExceeded)?);
    encoder.raw(bytes);
    Ok(())
}
