use super::{
    Core, Decoder, Descriptor, Encoder, IndexEntry, MAGIC, PartsError, ReleaseRoot, hash, prefix,
    rows, section,
};
use crate::ReleaseFlags;
use vizier_core::Hash256;

fn header(encoder: &mut Encoder) {
    encoder.raw(MAGIC);
    for version in [
        super::super::CARDPACK_ARTIFACT_VERSION,
        super::super::RULESET_SECTION_VERSION,
        super::super::CATALOG_SECTION_VERSION,
        super::super::MANIFEST_SECTION_VERSION,
    ] {
        encoder.u16(version);
    }
}
fn check_header(decoder: &mut Decoder<'_>) -> Result<(), PartsError> {
    if decoder.raw(MAGIC.len())? != MAGIC {
        return Err(PartsError::InvalidFormat);
    }
    for expected in [
        super::super::CARDPACK_ARTIFACT_VERSION,
        super::super::RULESET_SECTION_VERSION,
        super::super::CATALOG_SECTION_VERSION,
        super::super::MANIFEST_SECTION_VERSION,
    ] {
        if decoder.u16()? != expected {
            return Err(PartsError::InvalidFormat);
        }
    }
    Ok(())
}
pub(super) fn descriptor(value: &Descriptor) -> Vec<u8> {
    let mut encoder = Encoder::default();
    header(&mut encoder);
    encoder.hash(value.core);
    for hash in value.shards {
        encoder.hash(hash);
    }
    encoder.hash(value.evidence);
    encoder.bool(value.artifact.is_some());
    if let Some(artifact) = value.artifact {
        encoder.hash(artifact);
    }
    encoder.finish()
}
pub(super) fn decode_descriptor(bytes: &[u8], root: ReleaseRoot) -> Result<Descriptor, PartsError> {
    if hash(b"vizier-content-release-v1", bytes) != root.0 {
        return Err(PartsError::HashMismatch);
    }
    let mut decoder = Decoder::new(bytes)?;
    check_header(&mut decoder)?;
    let core = decoder.hash()?;
    let mut shards = [Hash256([0; 32]); 256];
    for hash in &mut shards {
        *hash = decoder.hash()?;
    }
    let value = Descriptor {
        core,
        shards,
        evidence: decoder.hash()?,
        artifact: if decoder.bool()? {
            Some(decoder.hash()?)
        } else {
            None
        },
    };
    decoder.finish()?;
    Ok(value)
}
pub(super) fn core(value: &Core) -> Result<Vec<u8>, PartsError> {
    let mut encoder = Encoder::default();
    header(&mut encoder);
    encoder.bytes(&super::super::encode_manifest(&value.manifest)?)?;
    for bound in value.bounds {
        encoder.u32(u32::try_from(bound).map_err(|_| PartsError::LimitExceeded)?);
    }
    flags(&mut encoder, value.flags);
    super::super::catalog::encode_registries(&mut encoder, &value.catalog.registries)?;
    encoder.bytes(&super::super::ruleset::encode(&value.ruleset)?)?;
    encoder.bytes(&rows::encode(&value.catalog)?)?;
    let bytes = encoder.finish();
    if bytes.len() > super::super::codec::MAX_SECTION_BYTES {
        return Err(PartsError::LimitExceeded);
    }
    Ok(bytes)
}
pub(super) fn decode_core(bytes: &[u8], expected: Hash256) -> Result<Core, PartsError> {
    if hash(b"vizier-content-core-v1", bytes) != expected {
        return Err(PartsError::HashMismatch);
    }
    let mut decoder = Decoder::new(bytes)?;
    check_header(&mut decoder)?;
    let manifest = super::super::decode_manifest(section(&mut decoder)?)?;
    let mut bounds = [0; 8];
    for bound in &mut bounds {
        *bound = decoder.length(1_000_000)?;
    }
    let flags = decode_flags(&mut decoder)?;
    let registries = super::super::catalog::decode_registries(&mut decoder)?;
    let ruleset = super::super::ruleset::decode(section(&mut decoder)?)?;
    let catalog = rows::decode(section(&mut decoder)?, &registries, &bounds)?;
    decoder.finish()?;
    if ruleset.hash() != manifest.ruleset_hash || catalog.registry_hash() != manifest.registry_hash
    {
        return Err(PartsError::HashMismatch);
    }
    Ok(Core {
        catalog,
        ruleset,
        manifest,
        bounds,
        flags,
    })
}
fn flags(encoder: &mut Encoder, value: ReleaseFlags) {
    let (bits, player_actions, minimum_spell_limit, [prevention, epic, convoke]) = value.parts();
    encoder.u32(bits);
    encoder.u32(player_actions);
    // Bit 0 says that a spell limit follows, bit 1 that a static rule says
    // that damage can't be prevented, bit 2 that a spell has epic, bit 3 that
    // a program reads who convoked a spell.
    encoder.u8(
        u8::from(minimum_spell_limit.is_some())
            | u8::from(prevention) << 1
            | u8::from(epic) << 2
            | u8::from(convoke) << 3,
    );
    if let Some(limit) = minimum_spell_limit {
        encoder.u16(limit);
    }
}
fn decode_flags(decoder: &mut Decoder<'_>) -> Result<ReleaseFlags, PartsError> {
    let bits = decoder.u32()?;
    let player_actions = decoder.u32()?;
    let rest = decoder.u8()?;
    if rest > 15 {
        return Err(PartsError::InvalidFormat);
    }
    let minimum_spell_limit = if rest & 1 == 1 {
        Some(decoder.u16()?)
    } else {
        None
    };
    let flags = [rest & 2 == 2, rest & 4 == 4, rest & 8 == 8];
    ReleaseFlags::from_parts(bits, player_actions, minimum_spell_limit, flags)
        .ok_or(PartsError::InvalidFormat)
}
pub(super) fn shard(entries: &[IndexEntry]) -> Result<Vec<u8>, PartsError> {
    let mut encoder = Encoder::default();
    encoder.len(entries.len())?;
    for entry in entries {
        encoder.string(&entry.oracle)?;
        encoder.u32(entry.id.index());
        encoder.hash(entry.fragment);
    }
    Ok(encoder.finish())
}
pub(super) fn decode_shard(
    bytes: &[u8],
    expected: Hash256,
    shard_prefix: u8,
    card_bound: usize,
) -> Result<Vec<IndexEntry>, PartsError> {
    if hash(b"vizier-content-index-shard-v1", bytes) != expected {
        return Err(PartsError::HashMismatch);
    }
    let mut decoder = Decoder::new(bytes)?;
    let entries = decoder.vec(|decoder| {
        Ok(IndexEntry {
            oracle: decoder.string()?,
            id: crate::CardDefId::from_index(decoder.u32()?),
            fragment: decoder.hash()?,
        })
    })?;
    decoder.finish()?;
    if entries.len() > card_bound
        || entries
            .windows(2)
            .any(|pair| pair[0].oracle >= pair[1].oracle)
    {
        return Err(PartsError::InvalidIndex);
    }
    for entry in &entries {
        if prefix(&entry.oracle)? != shard_prefix || entry.id.index() as usize >= card_bound {
            return Err(PartsError::InvalidIndex);
        }
    }
    Ok(entries)
}
