use super::super::codec::Decoder;
use super::{ArtifactError, decode, encode};
use crate::{EscapeDefinition, GiftKind};

pub(crate) fn gift_catalog_roundtrip_preserves_other_costs_and_commits_the_kind() {
    let original = crate::load_cardpack(include_bytes!(
        "../../../../fixtures/cardpacks/supported-playtest.vzc"
    ))
    .expect("base pack")
    .catalog;
    let bytes = encode(&original, false).expect("legacy encoding");
    assert_eq!(
        encode(&decode(&bytes, false).unwrap(), false).unwrap(),
        bytes
    );
    let mut changed = original.clone();
    changed.faces[0].escape = Some(EscapeDefinition {
        cost: changed.faces[0].mana_cost,
        exile_count: 3,
    });
    let mut hashes = std::collections::BTreeSet::new();
    for kind in [
        GiftKind::Food,
        GiftKind::Card,
        GiftKind::TappedFish,
        GiftKind::ExtraTurn,
        GiftKind::Treasure,
        GiftKind::Octopus,
    ] {
        changed.faces[0].gift = Some(kind);
        let decoded =
            decode(&encode(&changed, false).unwrap(), false).expect("gift and escape together");
        assert_eq!(decoded.faces, changed.faces);
        assert_ne!(original.canonical_hash(), decoded.canonical_hash());
        assert!(
            hashes.insert(decoded.canonical_hash()),
            "gift kind must change the hash"
        );
    }
}

pub(crate) fn gift_catalog_refuses_unknown_tags_and_noncanonical_sections() {
    let mut faces = crate::load_cardpack(include_bytes!(
        "../../../../fixtures/cardpacks/supported-playtest.vzc"
    ))
    .unwrap()
    .catalog
    .faces;
    for tag in [0, 7, 255] {
        let bytes = [1, 0, 0, 0, 1, tag];
        assert_eq!(
            super::gift::decode(
                &mut Decoder::new(&bytes).unwrap(),
                &mut faces.as_mut_slice()[..1]
            ),
            Err(ArtifactError::InvalidReference),
        );
    }
    for bytes in [&[0, 0, 0, 0][..], &[1, 0, 0, 0, 0][..]] {
        assert_eq!(
            super::gift::decode(
                &mut Decoder::new(bytes).unwrap(),
                &mut faces.as_mut_slice()[..1]
            ),
            Err(ArtifactError::InvalidReference),
        );
    }
}

#[test]
fn gift_marker_roundtrips_with_and_without_splice_and_keyword_ordinals() {
    super::adventure_keywords::tests::roundtrip_and_refuse_noncanonical_sections();
    let original = crate::load_cardpack(include_bytes!(
        "../../../../fixtures/cardpacks/supported-playtest.vzc"
    ))
    .unwrap()
    .catalog;
    for splice in [false, true] {
        for ordinals in [false, true] {
            let mut catalog = original.clone();
            for face in &mut catalog.faces {
                face.keyword_ordinals.clear();
                face.splice.clear();
            }
            let cost = crate::CostExprId::from_index(
                u32::try_from(
                    catalog
                        .costs
                        .iter()
                        .position(|cost| !cost.symbols.is_empty())
                        .unwrap(),
                )
                .unwrap(),
            );
            catalog.faces[0].gift = Some(GiftKind::Card);
            if splice {
                catalog.faces[0].splice.push(crate::SpliceDefinition {
                    additional_costs: Vec::new(),
                    qualification: crate::SpliceQualification::CardTypes(vec![
                        catalog.registries.card_types.id_for("Instant").unwrap(),
                    ]),
                    cost,
                });
            }
            if ordinals {
                for face in &mut catalog.faces {
                    face.keyword_ordinals = vec![0; face.keywords.len()];
                }
            }
            let bytes = encode(&catalog, false).unwrap();
            assert_eq!(
                decode(&bytes, false).unwrap(),
                catalog,
                "splice={splice}, ordinals={ordinals}"
            );
        }
    }
}
