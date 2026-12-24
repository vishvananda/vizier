//! Optional keywords of each face of an Adventure or flip card. A catalog in
//! which every such face has the keywords of its card keeps its bytes.
use super::{
    ArtifactError, CardDefinition, Decoder, DefinitionCatalog, Encoder, FaceDefinition, decode_id,
    decode_ids, encode_id, encode_ids,
};
use crate::{FaceDefId, KeywordAbilityId, Layout};

const MARKER: u32 = 0xCA7A_01AD;

/// Layouts whose faces print their own keywords in this section.
const fn overridable(layout: Layout) -> bool {
    matches!(layout, Layout::Adventure | Layout::Flip)
}

fn needs_override(catalog: &DefinitionCatalog, face: &FaceDefinition) -> bool {
    catalog
        .card(face.card)
        .is_some_and(|card| overridable(card.layout) && face.keywords != card.keywords)
}

pub(super) fn encode_header(encoder: &mut Encoder, catalog: &DefinitionCatalog) -> bool {
    let present = catalog
        .faces
        .iter()
        .any(|face| needs_override(catalog, face));
    if present {
        encoder.u32(MARKER);
    }
    present
}

pub(super) fn decode_header<'a>(
    decoder: &mut Decoder<'a>,
    bytes: &'a [u8],
) -> Result<(bool, &'a [u8]), ArtifactError> {
    if bytes.get(..4) == Some(MARKER.to_le_bytes().as_slice()) {
        decoder.u32()?;
        Ok((true, &bytes[4..]))
    } else {
        Ok((false, bytes))
    }
}

pub(super) fn encode(
    encoder: &mut Encoder,
    catalog: &DefinitionCatalog,
) -> Result<(), ArtifactError> {
    let overrides = catalog
        .faces
        .iter()
        .filter(|face| needs_override(catalog, face))
        .collect::<Vec<_>>();
    super::encode_vec(encoder, &overrides, |encoder, face| {
        encode_id(encoder, face.id);
        encode_ids(encoder, &face.keywords)
    })
}

pub(super) fn decode(
    decoder: &mut Decoder<'_>,
    cards: &[CardDefinition],
    faces: &mut [FaceDefinition],
) -> Result<(), ArtifactError> {
    let overrides: Vec<(FaceDefId, Vec<KeywordAbilityId>)> =
        decoder.vec(|decoder| Ok((decode_id(decoder)?, decode_ids(decoder)?)))?;
    if overrides.is_empty() || overrides.windows(2).any(|pair| pair[0].0 >= pair[1].0) {
        return Err(ArtifactError::InvalidReference);
    }
    for (id, keywords) in &overrides {
        let face = &faces[faces
            .binary_search_by_key(id, |face| face.id)
            .map_err(|_| ArtifactError::InvalidReference)?];
        let card = &cards[cards
            .binary_search_by_key(&face.card, |card| card.id)
            .map_err(|_| ArtifactError::InvalidReference)?];
        if !overridable(card.layout)
            || *keywords == card.keywords
            || keywords
                .iter()
                .any(|keyword| !card.keywords.contains(keyword))
        {
            return Err(ArtifactError::InvalidReference);
        }
    }
    for (id, keywords) in overrides {
        let index = faces
            .binary_search_by_key(&id, |face| face.id)
            .map_err(|_| ArtifactError::InvalidReference)?;
        faces[index].keywords = keywords;
    }
    Ok(())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::{
        ArtifactError, Decoder, Encoder, FaceDefId, KeywordAbilityId, Layout, decode, encode_id,
        encode_ids,
    };

    pub(crate) fn a_flip_card_keeps_the_keywords_of_each_half() {
        let mut catalog = crate::test_packs::set("CHK").catalog;
        let keyword = catalog.registries.keywords.id_for("Trample").unwrap();
        let card = catalog
            .cards
            .iter()
            .position(|card| card.layout == Layout::Flip && card.keywords.is_empty())
            .unwrap();
        catalog.cards[card].keywords = vec![keyword];
        let flipped = catalog.cards[card].faces[1].index() as usize;
        catalog.faces[flipped].keywords = vec![keyword];
        catalog.faces[flipped].keyword_ordinals = vec![0];
        let bytes = super::super::encode(&catalog, true).unwrap();
        assert_eq!(super::super::decode(&bytes, true).unwrap(), catalog);
    }

    pub(crate) fn roundtrip_and_refuse_noncanonical_sections() {
        let mut catalog = crate::test_packs::set("ELD").catalog;
        let legacy = super::super::encode(&catalog, true).unwrap();
        assert_eq!(
            super::super::encode(&super::super::decode(&legacy, true).unwrap(), true).unwrap(),
            legacy
        );
        let card = catalog
            .cards
            .iter()
            .find(|card| card.layout == Layout::Adventure && !card.keywords.is_empty())
            .unwrap();
        let face_id = card.faces[1];
        let index = face_id.index() as usize;
        catalog.faces[index].keywords.clear();
        catalog.faces[index].keyword_ordinals.clear();
        let bytes = super::super::encode(&catalog, true).unwrap();
        let decoded = super::super::decode(&bytes, true).unwrap();
        assert_eq!(decoded, catalog);
        assert_eq!(super::super::encode(&decoded, true).unwrap(), bytes);

        // The optional section must be sparse, ordered, nonempty and limited to
        // printing keywords on Adventure faces, including an empty spell list.
        let normal = catalog
            .cards
            .iter()
            .find(|card| card.layout != Layout::Adventure)
            .unwrap()
            .default_face;
        for entries in [
            vec![],
            vec![(normal, vec![])],
            vec![(
                face_id,
                catalog.cards[catalog.faces[index].card.index() as usize]
                    .keywords
                    .clone(),
            )],
            vec![(face_id, vec![]), (face_id, vec![])],
            vec![(face_id, vec![KeywordAbilityId::from_index(u32::MAX)])],
            vec![(FaceDefId::from_index(u32::MAX), vec![])],
        ] {
            let mut encoder = Encoder::default();
            super::super::encode_vec(&mut encoder, &entries, |encoder, (id, keywords)| {
                encode_id(encoder, *id);
                encode_ids(encoder, keywords)
            })
            .unwrap();
            let bytes = encoder.finish();
            assert_eq!(
                decode(
                    &mut Decoder::new(&bytes).unwrap(),
                    &catalog.cards.to_vec(),
                    catalog.faces.clone().as_mut_slice()
                ),
                Err(ArtifactError::InvalidReference)
            );
        }
    }
}
