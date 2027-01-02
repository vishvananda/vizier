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
    let names = value
        .catalog
        .card_name_shapes
        .as_ref()
        .ok_or(PartsError::MissingCardNameTable)?;
    encoder.u32(u32::try_from(names.entries().len()).map_err(|_| PartsError::LimitExceeded)?);
    for &entry in names.entries() {
        encoder.u16(entry);
    }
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
    let mut catalog = rows::decode(section(&mut decoder)?, &registries, &bounds)?;
    if decoder.remaining() == 0 {
        return Err(PartsError::MissingCardNameTable);
    }
    let count = registries.card_names.entries().len();
    if usize::try_from(decoder.u32()?).ok() != Some(count) {
        return Err(PartsError::InvalidFormat);
    }
    let mut names = Vec::with_capacity(count);
    for _ in 0..count {
        names.push(decoder.u16()?);
    }
    catalog.card_name_shapes = Some(crate::card_name_shapes::CardNameShapes::from_entries(names));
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
/// The flags of `ReleaseFlags::more` that the first byte holds.
const FIRST_FLAGS: u32 = 0x3F;
/// A nonzero second byte holds the next eight flags. Zero, previously
/// invalid, introduces the next sixteen flags in a little-endian word.
const LAST_SHORT: u32 = 0x3FFF;

fn flags(encoder: &mut Encoder, value: ReleaseFlags) {
    let (bits, player_actions, minimum_spell_limit, more) = value.parts();
    encoder.u32(bits);
    encoder.u32(player_actions);
    // Bit 0 announces a spell limit and bit 7 announces the flag tail.
    // Bits 1 through 6 store the first six flags.
    let [first, ..] = (more & FIRST_FLAGS).to_le_bytes();
    let [low, high, ..] = (more >> 6).to_le_bytes();
    let tail = u16::from_le_bytes([low, high]);
    encoder.u8(u8::from(minimum_spell_limit.is_some()) | first << 1 | u8::from(tail != 0) << 7);
    if more > LAST_SHORT {
        encoder.u8(0);
        encoder.u16(tail);
    } else if tail != 0 {
        encoder.u8(low);
    }
    if let Some(limit) = minimum_spell_limit {
        encoder.u16(limit);
    }
}
fn decode_flags(decoder: &mut Decoder<'_>) -> Result<ReleaseFlags, PartsError> {
    let bits = decoder.u32()?;
    let player_actions = decoder.u32()?;
    let rest = decoder.u8()?;
    let second = if rest & 0x80 == 0 {
        0
    } else {
        match decoder.u8()? {
            0 => {
                let tail = decoder.u16()?;
                // Refuse a longer spelling of a short value.
                if u8::try_from(tail).is_ok() {
                    return Err(PartsError::InvalidFormat);
                }
                tail
            }
            second => u16::from(second),
        }
    };
    let more = u32::from(rest >> 1) & FIRST_FLAGS | u32::from(second) << 6;
    let minimum_spell_limit = if rest & 1 == 1 {
        Some(decoder.u16()?)
    } else {
        None
    };
    ReleaseFlags::from_parts(bits, player_actions, minimum_spell_limit, more)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_flag_beside_the_first_word_keeps_its_place() {
        let known = (0..22)
            .map(|place| 1_u32 << place)
            .filter(|bit| ReleaseFlags::from_parts(0, 0, None, *bit).is_some());
        let mut count = 0;
        for bit in known {
            count += 1;
            for limit in [None, Some(3)] {
                let value = ReleaseFlags::from_parts(0, 0, limit, bit).unwrap();
                let mut encoder = Encoder::default();
                flags(&mut encoder, value);
                let bytes = encoder.finish();
                let wide = usize::from(bit > FIRST_FLAGS) + 2 * usize::from(bit > LAST_SHORT);
                assert_eq!(bytes.len(), 9 + wide + 2 * usize::from(limit.is_some()));
                let mut decoder = Decoder::new(&bytes).unwrap();
                assert_eq!(decode_flags(&mut decoder).unwrap(), value);
                decoder.finish().unwrap();
            }
        }
        assert!(count > 6);
    }

    #[test]
    fn extended_flags_preserve_short_forms_and_the_spell_limit() {
        // Include all admitted bits together to exercise both ends of each byte.
        let known = (0..22)
            .map(|place| 1_u32 << place)
            .filter(|bit| ReleaseFlags::from_parts(0, 0, None, *bit).is_some())
            .fold(0, |bits, bit| bits | bit);
        for (bits, expected) in [
            (0, &[1_u8][..]),
            (0x3f, &[0x7f]),
            (0x40, &[0x81, 1]),
            (0x1fff, &[0xff, 0x7f]),
        ] {
            let value = ReleaseFlags::from_parts(0, 0, Some(3), bits).unwrap();
            let mut encoder = Encoder::default();
            flags(&mut encoder, value);
            let bytes = encoder.finish();
            assert_eq!(&bytes[8..bytes.len() - 2], expected);
        }
        // The second byte is literal through bit 13. A zero escape below
        // appears only for words containing a flag above it.
        for (bits, expected) in [
            (0x3fff, &[0xfe_u8, 0xff][..]),
            (0x4000, &[0x80, 0, 0, 1]),
            (0x8000, &[0x80, 0, 0, 2]),
            (0xffff, &[0xfe, 0, 0xff, 3]),
            (0x1_0000, &[0x80, 0, 0, 4]),
            (0x1_ffff, &[0xfe, 0, 0xff, 7]),
        ] {
            let bytes = [&[0_u8; 8][..], expected].concat();
            let mut decoder = Decoder::new(&bytes).unwrap();
            if let Some(value) = ReleaseFlags::from_parts(0, 0, None, bits) {
                assert_eq!(decode_flags(&mut decoder).unwrap(), value);
                decoder.finish().unwrap();
                let mut encoder = Encoder::default();
                flags(&mut encoder, value);
                assert_eq!(encoder.finish(), bytes);
            } else {
                assert!(decode_flags(&mut decoder).is_err());
            }
        }
        let value = ReleaseFlags::from_parts(0, 0, Some(3), known).unwrap();
        let mut encoder = Encoder::default();
        flags(&mut encoder, value);
        let bytes = encoder.finish();
        let mut decoder = Decoder::new(&bytes).unwrap();
        assert_eq!(decode_flags(&mut decoder).unwrap(), value);
        decoder.finish().unwrap();
    }

    #[test]
    fn extended_flags_refuse_truncation_overlong_encodings_and_out_of_range_bits() {
        for tail in [
            &[0x80_u8][..],
            &[0x80, 0],
            &[0x80, 0, 1],
            &[0x80, 0, 0, 0],
            &[0x80, 0, 0xff, 0],
            &[0x80, 0, 0, 0x80],
            &[0x80, 0, 0xff, 0xff],
            &[0x81, 0, 0, 2, 3],
        ] {
            let bytes = [&[0_u8; 8][..], tail].concat();
            let mut decoder = Decoder::new(&bytes).unwrap();
            assert!(decode_flags(&mut decoder).is_err(), "{tail:?}");
        }
    }
}
