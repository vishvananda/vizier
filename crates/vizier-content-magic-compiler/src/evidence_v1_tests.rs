use super::*;
use crate::{compile_oracle_fixture, default_ruleset};
const ID: &str = "00000000-0000-4000-8000-0000000000a1";

fn creature_source() -> serde_json::Value {
    serde_json::json!({
        "oracle_id": ID, "name": "Probe λ", "layout": "normal", "type_line": "Creature",
        "power": "2", "toughness": "3",
        "oracle_text": "Flying\nVigilance\nWhen this creature enters or dies, create a Food token.",
    })
}

fn cards() -> Vec<CompiledCard> {
    let rules = default_ruleset().unwrap();
    [
        creature_source(),
        serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-0000000000b2", "name": "Forest",
            "layout": "normal", "type_line": "Basic Land — Forest", "oracle_text": "",
        }),
    ]
    .iter()
    .map(|source| compile_oracle_fixture(&source.to_string(), &rules).unwrap())
    .collect()
}
fn evidence() -> Manifest {
    draft(
        &cards(),
        &crate::compiler_ruleset::stable_base_ruleset().unwrap(),
    )
    .unwrap()
}
#[test]
fn retained_graphs_round_trip_with_distinct_composites_and_origin_free_cards() {
    let expected = evidence();
    assert_eq!(expected.cards.len(), 2);
    assert_eq!(expected.syntax.uses().len(), 2);
    assert!(expected.syntax.uses().keys().all(|subject| {
        subject.oracle_id == ID && matches!(subject.binding, Binding::Frame { .. })
    }));
    assert_eq!(
        expected.syntax.forms().len(),
        syntax_evidence::inventory().len()
    );
    let retained = Manifest::from_text(&expected.to_text()).unwrap();
    assert_eq!(retained, expected);
    assert_eq!(retained.canonical_hash(), expected.canonical_hash());
    assert_eq!(retained.verify(&expected), Ok(()));
    let mut source = cards();
    source.reverse();
    assert_eq!(
        draft(
            &source,
            &crate::compiler_ruleset::stable_base_ruleset().unwrap()
        )
        .unwrap(),
        expected
    );
}
#[test]
fn retained_evidence_refuses_structural_corruption_and_foreign_carriers() {
    let json: serde_json::Value = serde_json::from_str(&evidence().to_text()).unwrap();
    for mutation in 0..12 {
        let mut value = json.clone();
        match mutation {
            0 => value["version"] = 0.into(),
            1 => value["game"] = "other".into(),
            2 => value["extra"] = true.into(),
            3 => value["cards"][0]["catalog_hash"] = "x".into(),
            4 => {
                let copy = value["cards"][0].clone();
                value["cards"].as_array_mut().unwrap().push(copy);
            }
            5 => {
                let copy = value["syntax"]["uses"][0].clone();
                value["syntax"]["uses"].as_array_mut().unwrap().push(copy);
            }
            6 => value["syntax"]["uses"][0]["carrier_hash"] = "0".repeat(64).into(),
            7 => value["syntax"]["uses"][0]["subject"]["binding"]["kind"] = "unknown".into(),
            8 => value["syntax"]["uses"][0]["subject"]["oracle_id"] = "foreign".into(),
            9 => value["syntax"]["uses"][0]["syntax"] = "unknown".into(),
            10 => value["syntax"]["uses"][0]["subject"]["binding"]["face_index"] = (-1).into(),
            11 => value["syntax"]["uses"][0]["subject"]["binding"]["clause_index"] = "".into(),
            _ => unreachable!(),
        }
        assert!(
            Manifest::from_text(&value.to_string()).is_err(),
            "mutation {mutation}"
        );
    }
    assert!(Manifest::from_text("vizier-evidence-v0\n").is_err());
    assert!(matches!(
        Manifest::from_text(&" ".repeat(MAX_BYTES + 1)),
        Err(Error::Capacity)
    ));
}
#[test]
fn retained_evidence_requires_complete_current_profile_graphs_and_bindings() {
    let expected = evidence();
    let original = expected.canonical_hash();
    for mutation in 0..6 {
        let mut value: serde_json::Value = serde_json::from_str(&expected.to_text()).unwrap();
        match mutation {
            0 => value["base_ruleset_hash"] = "0".repeat(64).into(),
            1 => value["cards"][0]["structured_import_hash"] = "0".repeat(64).into(),
            2 => value["cards"][0]["ruleset_hash"] = "0".repeat(64).into(),
            3 => {
                value["cards"].as_array_mut().unwrap().pop();
            }
            4 => {
                value["syntax"]["uses"].as_array_mut().unwrap().pop();
            }
            5 => value["syntax"]["registrations"][0]["fixtures"][0] = "foreign/fixture".into(),
            _ => unreachable!(),
        }
        let retained = Manifest::from_text(&value.to_string()).unwrap();
        assert!(retained.verify(&expected).is_err(), "mutation {mutation}");
        assert_ne!(retained.canonical_hash(), original);
    }
}

#[test]
fn historical_magic_artifact_and_evidence_are_refused() {
    let text = include_str!("../../../fixtures/cardpacks/legacy-evidence-v0/evidence.txt");
    let artifact = include_bytes!("../../../fixtures/cardpacks/legacy-evidence-v0/artifact.vzc");
    assert!(matches!(
        crate::EvidenceManifest::from_text(text),
        Err(crate::EvidenceError::Json(_))
    ));
    assert!(matches!(
        crate::EvidenceManifest::from_text(r#"{"version":0}"#),
        Err(crate::EvidenceError::Version(0))
    ));
    assert!(matches!(
        crate::load_cardpack(artifact),
        Err(crate::ArtifactError::UnsupportedArtifactVersion(89))
    ));
}

#[test]
fn printing_comparison_retains_all_rules_sensitive_frame_facts() {
    let rules = crate::compiler_ruleset::stable_base_ruleset().unwrap();
    let base = default_ruleset().unwrap();
    let admitted = |source: &serde_json::Value| {
        draft(
            &[compile_oracle_fixture(&source.to_string(), &base).unwrap()],
            &rules,
        )
        .unwrap()
    };
    let mut source = creature_source();
    let left = admitted(&source);
    source["id"] = "00000000-0000-4000-8000-0000000000a2".into();
    source["set"] = "NEW".into();
    source["collector_number"] = "42".into();
    source["games"] = serde_json::json!(["paper"]);
    source["scryfall_uri"] = "https://example.test/printing".into();
    let right = admitted(&source);
    assert_ne!(left.cards[ID].catalog_hash, right.cards[ID].catalog_hash);
    assert_eq!(
        left.cards[ID].semantic_catalog_hash,
        right.cards[ID].semantic_catalog_hash
    );
    assert_eq!(left.cards[ID].ruleset_hash, right.cards[ID].ruleset_hash);
    source["power"] = "7".into();
    source["toughness"] = "1".into();
    let changed = admitted(&source);
    assert_ne!(
        right.cards[ID].semantic_catalog_hash,
        changed.cards[ID].semantic_catalog_hash
    );
}
