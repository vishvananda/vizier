//! A release as the files of one directory: the descriptor, the core, the
//! evidence and 256 shard files. A shard file holds the index rows of its
//! Oracle prefix and then their fragments in the same order, so a repository
//! holds about 260 files and not one for each card.
//!
//! The descriptor commits to every byte, through the index rows for the
//! fragments.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use vizier_core::Hash256;

use crate::CardDefId;

use super::{
    Decoder, Descriptor, Encoder, FragmentInput, IndexEntry, LoadedMatchContent, MatchParts,
    PartsError, ProducedRelease, ReleaseRoot, ShardInput, codec, hash, load_match_content, prefix,
    section,
};

const DESCRIPTOR_FILE: &str = "release.bin";
const CORE_FILE: &str = "core.bin";
const EVIDENCE_FILE: &str = "evidence.bin";
const SHARD_DIRECTORY: &str = "shards";

fn shard_file(prefix: u8) -> String {
    format!("{SHARD_DIRECTORY}/{prefix:02x}.bin")
}

/// The name and bytes of each file of a release.
///
/// # Errors
/// Refuses a release whose descriptor, index rows and fragments disagree.
pub fn release_files(release: &ProducedRelease) -> Result<BTreeMap<String, Vec<u8>>, PartsError> {
    let descriptor = codec::decode_descriptor(&release.descriptor, release.root)?;
    if release.shards.len() != 256 {
        return Err(PartsError::InvalidIndex);
    }
    let mut files = BTreeMap::from([
        (DESCRIPTOR_FILE.to_owned(), release.descriptor.clone()),
        (CORE_FILE.to_owned(), release.core.clone()),
        (EVIDENCE_FILE.to_owned(), release.evidence.clone()),
    ]);
    for (number, (index, expected)) in
        (0..=u8::MAX).zip(release.shards.iter().zip(descriptor.shards))
    {
        let mut encoder = Encoder::default();
        encoder.bytes(index)?;
        for entry in codec::decode_shard(index, expected, number, usize::MAX)? {
            let fragment = release
                .fragments
                .get(&entry.id)
                .ok_or(PartsError::InventoryMismatch)?;
            encoder.bytes(fragment)?;
        }
        files.insert(shard_file(number), encoder.finish());
    }
    Ok(files)
}

/// Writes the files of a release. Every file of the form is written, so no
/// earlier file of the same directory stays in it.
///
/// # Errors
/// Refuses an inconsistent release and reports a file system failure.
pub fn write_release_directory(
    release: &ProducedRelease,
    directory: &Path,
) -> Result<(), PartsError> {
    let files = release_files(release)?;
    std::fs::create_dir_all(directory.join(SHARD_DIRECTORY)).map_err(|error| io(&error))?;
    for (name, bytes) in files {
        std::fs::write(directory.join(name), bytes).map_err(|error| io(&error))?;
    }
    Ok(())
}

/// Reads a release from its directory and checks each part against the
/// descriptor. The root is that of the descriptor found: a caller that must
/// have one release compares the root.
///
/// # Errors
/// Refuses a missing file and any part that the descriptor does not commit.
pub fn read_release_directory(directory: &Path) -> Result<ProducedRelease, PartsError> {
    let head = read_head(directory)?;
    let evidence = read(directory, EVIDENCE_FILE)?;
    if hash(b"vizier-content-core-v1", &head.core) != head.committed.core
        || hash(b"vizier-content-evidence-v1", &evidence) != head.committed.evidence
    {
        return Err(PartsError::HashMismatch);
    }
    let mut shards = Vec::with_capacity(256);
    let mut fragments = BTreeMap::new();
    for (number, expected) in (0..=u8::MAX).zip(head.committed.shards) {
        let shard = read_shard(directory, number, expected)?;
        for (entry, fragment) in shard.rows {
            if fragments.insert(entry.id, fragment).is_some() {
                return Err(PartsError::InvalidIndex);
            }
        }
        shards.push(shard.index);
    }
    Ok(ProducedRelease {
        root: head.root,
        descriptor: head.descriptor,
        core: head.core,
        shards,
        fragments,
        evidence,
    })
}

/// Loads the closure of named cards from a release directory. It reads the
/// descriptor, the core and the shard file of each named Oracle prefix.
pub(super) fn load_cards(
    directory: &Path,
    oracle_ids: &BTreeSet<&str>,
) -> Result<LoadedMatchContent, PartsError> {
    named_parts(directory, oracle_ids, load_match_content)
}

/// Reads the parts of named cards and gives them to `use_parts`, in the order of
/// their prefixes and Oracle IDs.
pub(super) fn named_parts<T>(
    directory: &Path,
    oracle_ids: &BTreeSet<&str>,
    use_parts: impl FnOnce(MatchParts<'_>) -> Result<T, PartsError>,
) -> Result<T, PartsError> {
    let head = read_head(directory)?;
    let prefixes = oracle_ids
        .iter()
        .map(|oracle| prefix(oracle))
        .collect::<Result<BTreeSet<_>, _>>()?;
    let shards = prefixes
        .into_iter()
        .map(|number| {
            let expected = head.committed.shards[usize::from(number)];
            read_shard(directory, number, expected).map(|shard| (number, shard))
        })
        .collect::<Result<Vec<_>, _>>()?;
    let mut roots = BTreeSet::new();
    let mut fragments = Vec::with_capacity(oracle_ids.len());
    let mut found = BTreeSet::new();
    for (entry, bytes) in shards.iter().flat_map(|(_, shard)| &shard.rows) {
        if oracle_ids.contains(entry.oracle.as_str()) {
            roots.insert(entry.id);
            found.insert(entry.oracle.as_str());
            fragments.push(FragmentInput {
                oracle_id: &entry.oracle,
                bytes,
            });
        }
    }
    if let Some(missing) = oracle_ids.difference(&found).next() {
        return Err(PartsError::UnknownCard((*missing).to_owned()));
    }
    let inputs = shards
        .iter()
        .map(|(number, shard)| ShardInput {
            prefix: *number,
            bytes: &shard.index,
        })
        .collect::<Vec<_>>();
    use_parts(MatchParts {
        release: head.root,
        descriptor: &head.descriptor,
        core: &head.core,
        roots: &roots,
        shards: &inputs,
        fragments: &fragments,
    })
}

/// The definition and Oracle ID of each card of a release directory, in ID
/// order.
///
/// # Errors
/// Refuses a missing or changed part.
pub fn release_cards(directory: &Path) -> Result<BTreeMap<CardDefId, String>, PartsError> {
    let head = read_head(directory)?;
    let mut cards = BTreeMap::new();
    for (number, expected) in (0..=u8::MAX).zip(head.committed.shards) {
        for (entry, _) in read_shard(directory, number, expected)?.rows {
            if cards.insert(entry.id, entry.oracle).is_some() {
                return Err(PartsError::InvalidIndex);
            }
        }
    }
    Ok(cards)
}

/// The root of the descriptor in a release directory.
pub(super) fn release_root(directory: &Path) -> Result<ReleaseRoot, PartsError> {
    let descriptor = read(directory, DESCRIPTOR_FILE)?;
    Ok(ReleaseRoot(hash(b"vizier-content-release-v1", &descriptor)))
}

/// The descriptor of a directory and its core, not yet checked.
struct Head {
    root: ReleaseRoot,
    committed: Descriptor,
    descriptor: Vec<u8>,
    core: Vec<u8>,
}

fn read_head(directory: &Path) -> Result<Head, PartsError> {
    let descriptor = read(directory, DESCRIPTOR_FILE)?;
    let root = ReleaseRoot(hash(b"vizier-content-release-v1", &descriptor));
    Ok(Head {
        root,
        committed: codec::decode_descriptor(&descriptor, root)?,
        core: read(directory, CORE_FILE)?,
        descriptor,
    })
}

/// One shard file: its index and each index row with its fragment.
struct Shard {
    index: Vec<u8>,
    rows: Vec<(IndexEntry, Vec<u8>)>,
}

fn read_shard(directory: &Path, number: u8, expected: Hash256) -> Result<Shard, PartsError> {
    let bytes = read(directory, &shard_file(number))?;
    let mut decoder = Decoder::new(&bytes)?;
    let index = section(&mut decoder)?;
    let mut rows = Vec::new();
    for entry in codec::decode_shard(index, expected, number, usize::MAX)? {
        let fragment = section(&mut decoder)?;
        if hash(b"vizier-content-fragment-v1", fragment) != entry.fragment {
            return Err(PartsError::HashMismatch);
        }
        rows.push((entry, fragment.to_vec()));
    }
    decoder.finish()?;
    Ok(Shard {
        index: index.to_vec(),
        rows,
    })
}

fn read(directory: &Path, name: &str) -> Result<Vec<u8>, PartsError> {
    std::fs::read(directory.join(name)).map_err(|error| io(&error))
}

fn io(error: &std::io::Error) -> PartsError {
    PartsError::Io(error.kind())
}
