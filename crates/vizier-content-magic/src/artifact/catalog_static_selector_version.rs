use super::{ArtifactError, Decoder, DefinitionCatalog, Encoder};
const EVOKE_MARKER: u32 = 0xCA7A_01A5;
const PREVIOUS_MARKER: u32 = 0xCA7A_0199;
const STATIC_SUPERTYPE_MARKER: u32 = 0xCA7A_019A;
const KICKER_MARKER: u32 = 0xCA7A_019B;
const KICKER_STATIC_SUPERTYPE_MARKER: u32 = 0xCA7A_019C;
const FLASHBACK_MARKER: u32 = 0xCA7A_019D;
const FLASHBACK_STATIC_SUPERTYPE_MARKER: u32 = 0xCA7A_019E;
const KICKER_FLASHBACK_MARKER: u32 = 0xCA7A_019F;
const KICKER_FLASHBACK_STATIC_SUPERTYPE_MARKER: u32 = 0xCA7A_01A0;
const SUSPEND_MARKER: u32 = 0xCA7A_01A1;
const BUYBACK_MARKER: u32 = 0xCA7A_01A4;
const BESTOW_MARKER: u32 = 0xCA7A_01A3;
const MADNESS_MARKER: u32 = 0xCA7A_01A2;
pub(super) fn encode_nonmutate_marker(
    encoder: &mut Encoder,
    catalog: &DefinitionCatalog,
) -> (bool, bool, bool, bool, bool, bool, bool, bool) {
    let static_supertype = catalog.abilities.iter().any(|ability| {
        ability
            .static_contributions
            .iter()
            .any(|contribution| contribution.selector.supertype.is_some())
    });
    let kicker = catalog.faces.iter().any(|face| face.kicker_cost.is_some());
    let flashback = catalog
        .faces
        .iter()
        .any(|face| face.flashback_cost.is_some());
    let suspend = catalog.faces.iter().any(|face| face.suspend.is_some());
    let madness = catalog.faces.iter().any(|face| face.madness_cost.is_some());
    let bestow = catalog.faces.iter().any(|face| face.bestow_cost.is_some());
    let buyback = catalog.faces.iter().any(|face| face.buyback.is_some());
    if catalog.faces.iter().any(|face| face.evoke_cost.is_some()) {
        encoder.u32(EVOKE_MARKER);
        encoder.u8(u8::from(static_supertype)
            | (u8::from(kicker) << 1)
            | (u8::from(flashback) << 2)
            | (u8::from(suspend) << 3)
            | (u8::from(madness) << 4)
            | (u8::from(bestow) << 5)
            | (u8::from(buyback) << 6));
        return (
            static_supertype,
            kicker,
            flashback,
            suspend,
            madness,
            bestow,
            buyback,
            true,
        );
    }
    if catalog.faces.iter().any(|face| face.buyback.is_some()) {
        encoder.u32(BUYBACK_MARKER);
        encoder.u8(u8::from(static_supertype)
            | (u8::from(kicker) << 1)
            | (u8::from(flashback) << 2)
            | (u8::from(suspend) << 3)
            | (u8::from(madness) << 4)
            | (u8::from(bestow) << 5));
        return (
            static_supertype,
            kicker,
            flashback,
            suspend,
            madness,
            bestow,
            true,
            false,
        );
    }
    if bestow {
        encoder.u32(BESTOW_MARKER);
        encoder.u8(u8::from(static_supertype)
            | (u8::from(kicker) << 1)
            | (u8::from(flashback) << 2)
            | (u8::from(suspend) << 3)
            | (u8::from(madness) << 4));
        return (
            static_supertype,
            kicker,
            flashback,
            suspend,
            madness,
            true,
            false,
            false,
        );
    }
    if madness {
        encoder.u32(MADNESS_MARKER);
        encoder.u8(u8::from(static_supertype)
            | (u8::from(kicker) << 1)
            | (u8::from(flashback) << 2)
            | (u8::from(suspend) << 3));
        return (
            static_supertype,
            kicker,
            flashback,
            suspend,
            true,
            false,
            false,
            false,
        );
    }
    if suspend {
        encoder.u32(SUSPEND_MARKER);
        encoder
            .u8(u8::from(static_supertype) | (u8::from(kicker) << 1) | (u8::from(flashback) << 2));
        return (
            static_supertype,
            kicker,
            flashback,
            true,
            false,
            false,
            false,
            false,
        );
    }
    let marker = match (static_supertype, kicker, flashback) {
        (false, false, false) => PREVIOUS_MARKER,
        (true, false, false) => STATIC_SUPERTYPE_MARKER,
        (false, true, false) => KICKER_MARKER,
        (true, true, false) => KICKER_STATIC_SUPERTYPE_MARKER,
        (false, false, true) => FLASHBACK_MARKER,
        (true, false, true) => FLASHBACK_STATIC_SUPERTYPE_MARKER,
        (false, true, true) => KICKER_FLASHBACK_MARKER,
        (true, true, true) => KICKER_FLASHBACK_STATIC_SUPERTYPE_MARKER,
    };
    encoder.u32(marker);
    (
        static_supertype,
        kicker,
        flashback,
        false,
        false,
        false,
        false,
        false,
    )
}
type DecodedMarkerFlags = (bool, bool, bool, bool, bool, bool, bool, bool, bool);

pub(super) fn decode_nonmutate_marker<'a>(
    decoder: &mut Decoder<'a>,
    bytes: &'a [u8],
) -> Result<DecodedMarkerFlags, ArtifactError> {
    let marker = decoder.u32()?;
    if marker == EVOKE_MARKER {
        let bits = decoder.u8()?;
        if bits & !127 != 0 {
            return Err(ArtifactError::InvalidReference);
        }
        return Ok((
            true,
            bits & 1 != 0,
            bits & 2 != 0,
            bits & 4 != 0,
            bits & 8 != 0,
            bits & 16 != 0,
            bits & 32 != 0,
            bits & 64 != 0,
            true,
        ));
    }
    if marker == BUYBACK_MARKER {
        let bits = decoder.u8()?;
        if bits & !63 != 0 {
            return Err(ArtifactError::InvalidReference);
        }
        return Ok((
            true,
            bits & 1 != 0,
            bits & 2 != 0,
            bits & 4 != 0,
            bits & 8 != 0,
            bits & 16 != 0,
            bits & 32 != 0,
            true,
            false,
        ));
    }
    let flags = match marker {
        PREVIOUS_MARKER => (true, false, false, false, false, false, false),
        STATIC_SUPERTYPE_MARKER => (true, true, false, false, false, false, false),
        KICKER_MARKER => (true, false, true, false, false, false, false),
        KICKER_STATIC_SUPERTYPE_MARKER => (true, true, true, false, false, false, false),
        FLASHBACK_MARKER => (true, false, false, true, false, false, false),
        FLASHBACK_STATIC_SUPERTYPE_MARKER => (true, true, false, true, false, false, false),
        KICKER_FLASHBACK_MARKER => (true, false, true, true, false, false, false),
        KICKER_FLASHBACK_STATIC_SUPERTYPE_MARKER => (true, true, true, true, false, false, false),
        BESTOW_MARKER => {
            let bits = decoder.u8()?;
            if bits & !31 != 0 {
                return Err(ArtifactError::InvalidReference);
            }
            (
                true,
                bits & 1 != 0,
                bits & 2 != 0,
                bits & 4 != 0,
                bits & 8 != 0,
                bits & 16 != 0,
                true,
            )
        }
        MADNESS_MARKER => {
            let bits = decoder.u8()?;
            if bits & !15 != 0 {
                return Err(ArtifactError::InvalidReference);
            }
            (
                true,
                bits & 1 != 0,
                bits & 2 != 0,
                bits & 4 != 0,
                bits & 8 != 0,
                true,
                false,
            )
        }
        SUSPEND_MARKER => {
            let bits = decoder.u8()?;
            if bits & !7 != 0 {
                return Err(ArtifactError::InvalidReference);
            }
            (
                true,
                bits & 1 != 0,
                bits & 2 != 0,
                bits & 4 != 0,
                true,
                false,
                false,
            )
        }
        _ => {
            *decoder = Decoder::new(bytes)?;
            (false, false, false, false, false, false, false)
        }
    };
    Ok((
        flags.0, flags.1, flags.2, flags.3, flags.4, flags.5, flags.6, false, false,
    ))
}

const MUTATE_MARKER: u32 = 0xCA7A_01A6;
type EncodedMarkerFlags = (bool, bool, bool, bool, bool, bool, bool, bool, bool);
type CombinedDecodedFlags = (bool, bool, bool, bool, bool, bool, bool, bool, bool, bool);
pub(super) fn encode_marker(
    encoder: &mut Encoder,
    catalog: &DefinitionCatalog,
) -> EncodedMarkerFlags {
    if catalog.faces.iter().any(|face| face.mutate.is_some()) {
        let static_supertype = catalog.abilities.iter().any(|ability| {
            ability
                .static_contributions
                .iter()
                .any(|contribution| contribution.selector.supertype.is_some())
        });
        let flags = [
            static_supertype,
            catalog.faces.iter().any(|face| face.kicker_cost.is_some()),
            catalog
                .faces
                .iter()
                .any(|face| face.flashback_cost.is_some()),
            catalog.faces.iter().any(|face| face.suspend.is_some()),
            catalog.faces.iter().any(|face| face.madness_cost.is_some()),
            catalog.faces.iter().any(|face| face.bestow_cost.is_some()),
            catalog.faces.iter().any(|face| face.buyback.is_some()),
            catalog.faces.iter().any(|face| face.evoke_cost.is_some()),
        ];
        encoder.u32(MUTATE_MARKER);
        encoder.u16(
            flags
                .iter()
                .enumerate()
                .fold(0, |bits, (i, enabled)| bits | (u16::from(*enabled) << i)),
        );
        return (
            flags[0], flags[1], flags[2], flags[3], flags[4], flags[5], flags[6], flags[7], true,
        );
    }
    let f = encode_nonmutate_marker(encoder, catalog);
    (f.0, f.1, f.2, f.3, f.4, f.5, f.6, f.7, false)
}
pub(super) fn decode_marker<'a>(
    decoder: &mut Decoder<'a>,
    bytes: &'a [u8],
) -> Result<CombinedDecodedFlags, ArtifactError> {
    if bytes.get(..4) == Some(&MUTATE_MARKER.to_le_bytes()) {
        decoder.u32()?;
        let b = decoder.u16()?;
        if b & !255 != 0 {
            return Err(ArtifactError::InvalidReference);
        }
        return Ok((
            true,
            b & 1 != 0,
            b & 2 != 0,
            b & 4 != 0,
            b & 8 != 0,
            b & 16 != 0,
            b & 32 != 0,
            b & 64 != 0,
            b & 128 != 0,
            true,
        ));
    }
    let f = decode_nonmutate_marker(decoder, bytes)?;
    Ok((f.0, f.1, f.2, f.3, f.4, f.5, f.6, f.7, f.8, false))
}
