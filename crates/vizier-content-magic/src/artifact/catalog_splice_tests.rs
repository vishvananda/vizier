use super::{ArtifactError, Decoder, Encoder, decode, encode, splice};
use crate::{CardTypeId, CostExprId, SpliceDefinition, SpliceQualification, SubtypeId};

fn catalog() -> crate::DefinitionCatalog {
    crate::load_cardpack(include_bytes!(
        "../../../../fixtures/cardpacks/supported-playtest.vzc"
    ))
    .expect("legacy catalog")
    .catalog
}

pub(super) fn splice_catalog_round_trips_alongside_other_casting_costs() {
    let original = catalog();
    let mut changed = original.clone();
    let index = changed
        .faces
        .iter()
        .position(|face| {
            !changed.cost(face.mana_cost).unwrap().symbols.is_empty()
                && !face.type_line.subtypes.is_empty()
        })
        .expect("face with cost and subtype");
    let face = &mut changed.faces[index];
    let qualification = SpliceQualification::Subtype(face.type_line.subtypes[0]);
    let cost = face.mana_cost;
    face.splice = vec![
        SpliceDefinition {
            additional_costs: Vec::new(),
            qualification,
            cost,
        },
        SpliceDefinition {
            additional_costs: Vec::new(),
            qualification: SpliceQualification::CardTypes(face.type_line.card_types.to_vec()),
            cost,
        },
    ];
    face.kicker_cost = Some(crate::KickerCost::once(cost));
    face.buyback = Some(crate::BuybackDefinition {
        mana_cost: cost,
        additional_costs: Vec::new(),
    });
    face.flashback_cost = Some(cost);
    face.madness_cost = Some(cost);
    let bytes = encode(&changed, false).expect("encode");
    let decoded = decode(&bytes, false).expect("decode");
    assert_eq!(changed.faces, decoded.faces);
    assert_ne!(original.canonical_hash(), decoded.canonical_hash());
    assert_eq!(changed.canonical_hash(), decoded.canonical_hash());
    let mut reversed = decoded.clone();
    reversed.faces[index].splice.reverse();
    assert_ne!(decoded.canonical_hash(), reversed.canonical_hash());
    assert_eq!(
        original.faces,
        decode(&encode(&original, false).unwrap(), false)
            .unwrap()
            .faces
    );
}

pub(super) fn splice_decoder_rejects_unknown_tags_and_invalid_references() {
    for tag in [4, 127, 255] {
        let bytes = [tag];
        assert_eq!(
            splice::decode(&mut Decoder::new(&bytes).unwrap()),
            Err(ArtifactError::InvalidReference)
        );
    }
    let mut changed = catalog();
    let index = changed
        .faces
        .iter()
        .position(|face| !changed.cost(face.mana_cost).unwrap().symbols.is_empty())
        .unwrap();
    let cost = changed.faces[index].mana_cost;
    let kind = changed.faces[index].type_line.card_types[0];
    for qualification in [
        SpliceQualification::Subtype(SubtypeId::from_index(u32::MAX)),
        SpliceQualification::CardTypes(Vec::new()),
        SpliceQualification::CardTypes(vec![kind, kind]),
        SpliceQualification::CardTypes(vec![CardTypeId::from_index(u32::MAX)]),
    ] {
        changed.faces[index].splice = vec![SpliceDefinition {
            additional_costs: Vec::new(),
            qualification,
            cost,
        }];
        assert_eq!(
            decode(&encode(&changed, false).unwrap(), false),
            Err(ArtifactError::InvalidReference)
        );
    }
    changed.faces[index].splice = vec![SpliceDefinition {
        additional_costs: Vec::new(),
        qualification: SpliceQualification::CardTypes(vec![kind]),
        cost: CostExprId::from_index(u32::MAX),
    }];
    assert_eq!(
        decode(&encode(&changed, false).unwrap(), false),
        Err(ArtifactError::InvalidReference)
    );
    let mut encoder = Encoder::default();
    splice::encode(&mut encoder, &changed.faces[index].splice[0]).unwrap();
    let mut bytes = encoder.finish();
    bytes.pop();
    assert!(splice::decode(&mut Decoder::new(&bytes).unwrap()).is_err());
}

#[test]
fn splice_and_escape_catalog_headers_remain_independent() {
    let original = catalog();
    for (escape, splice) in [(false, true), (true, false), (true, true)] {
        let mut changed = original.clone();
        let face = changed
            .faces
            .iter_mut()
            .find(|face| !face.type_line.card_types.is_empty())
            .unwrap();
        if escape {
            face.escape = Some(crate::EscapeDefinition {
                cost: face.mana_cost,
                exile_count: 1,
            });
        }
        if splice {
            let cost = CostExprId::from_index(
                u32::try_from(
                    changed
                        .costs
                        .iter()
                        .position(|cost| !cost.symbols.is_empty())
                        .unwrap(),
                )
                .unwrap(),
            );
            let face = &mut changed.faces[0];
            face.splice = vec![SpliceDefinition {
                additional_costs: Vec::new(),
                qualification: SpliceQualification::CardTypes(vec![
                    changed.registries.card_types.id_for("Instant").unwrap(),
                ]),
                cost,
            }];
        }
        let bytes = encode(&changed, false).unwrap();
        let decoded = decode(&bytes, false).unwrap();
        assert_eq!(changed, decoded);
        assert_eq!(encode(&decoded, false).unwrap(), bytes);
    }
}
