//! Diagnostics for otherwise blank faces.
#[cfg(test)]
use vizier_rules::Ruleset;

#[cfg(test)]
pub(super) fn assert_cycling_dual_intrinsic_mana(ruleset: &Ruleset) {
    // Reminder text must not replace the two subtype abilities with a third
    // choice ability, including when other rules text is present.
    for produced_mana in [None, Some(vec!["G", "U"])] {
        let mut source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000000901",
            "name": "Generic Cycling Dual Land",
            "layout": "normal",
            "type_line": "Land — Forest Island",
            "oracle_text": "({T}: Add {G} or {U}.)\nThis land enters tapped.\nCycling {2} ({2}, Discard this card: Draw a card.)",
            "keywords": ["Cycling"]
        });
        if let Some(kinds) = produced_mana {
            source["produced_mana"] = serde_json::json!(kinds);
        }
        let compiled =
            crate::compile_oracle_fixture(&source.to_string(), ruleset).expect("cycling dual");
        assert_eq!(compiled.abilities.len(), 4);
        let mana = compiled
            .abilities
            .iter()
            .filter(|ability| {
                ability
                    .spec
                    .activation
                    .as_ref()
                    .is_some_and(|activation| activation.mana_ability)
            })
            .collect::<Vec<_>>();
        assert_eq!(mana.len(), 2);
        for ability in &mana {
            assert_eq!(ability.syntax_form, "structured.basic_land_mana");
        }
        assert!(
            compiled
                .abilities
                .iter()
                .any(|ability| ability.source == "Cycling {2}")
        );
    }
}

#[cfg(all(test, feature = "oracle-grammar"))]
pub(super) fn assert_retained_land_evidence(ruleset: &Ruleset) {
    let retained = crate::EvidenceManifest::from_text(include_str!(
        "../../../fixtures/cardpacks/sets/SOC-playtest.evidence"
    ))
    .expect("retained evidence");
    let identities = retained.card_ids();
    let source = include_str!("../../../fixtures/cards/sets/SOC/candidates.jsonl")
        .lines()
        .filter(|line| {
            let source: crate::CardSource = serde_json::from_str(line).expect("source");
            identities.contains(&source.oracle_id)
        })
        .collect::<Vec<_>>()
        .join("\n");
    let cards = crate::published_test_sources::compile(&source, ruleset);
    let expected = crate::draft_evidence(&cards).expect("current evidence");
    retained.verify(&expected).unwrap();
}
