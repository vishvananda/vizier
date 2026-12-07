use crate::{
    ReminderPolicy, RulesTextRenderer, build_catalog, compile_oracle_fixture, default_ruleset,
    ruleset_for_cards,
};
use vizier_rules::{ActionKind, Operation};

const REMINDER: &str = " (Look at the top two cards of your library. Put one onto the battlefield face down as a 2/2 creature and the other into your graveyard. Turn it face up any time for its mana cost if it's a creature card.)";

#[test]
pub(crate) fn manifest_dread_forms_lower_render_and_round_trip_without_identity_dispatch() {
    let base = default_ruleset().unwrap();
    for (kind, text) in [
        ("Sorcery", "Manifest dread."),
        ("Instant", "Manifest dread."),
        ("Artifact", "{T}: Manifest dread."),
        (
            "Creature — Beast",
            "When this creature dies, manifest dread.",
        ),
        (
            "Creature — Human",
            "When this creature enters, manifest dread.",
        ),
        ("Artifact", "When this artifact enters, manifest dread."),
    ] {
        let full = format!("{text}{REMINDER}");
        let source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-00000000d001", "name":"Generic Dread Subject", "layout":"normal", "type_line":kind, "mana_cost":"{0}", "power":"4", "toughness":"3", "oracle_text":full, "keywords":["Manifest", "Manifest dread"]}).to_string();
        let compiled = compile_oracle_fixture(&source, &base).expect("generic dread compiles");
        assert_eq!(compiled.abilities[0].mechanic_id, "manifest-dread");
        let rules = ruleset_for_cards(&base, std::slice::from_ref(&compiled)).unwrap();
        let catalog = build_catalog(vec![compiled], &rules).unwrap();
        assert!(
            catalog
                .programs
                .iter()
                .any(
                    |program| program.operations.iter().any(|operation| matches!(
                        operation,
                        Operation::ApplyAction {
                            kind: ActionKind::ManifestFromInspectedLibraryTop,
                            continuation_slot: Some(0),
                            item_bound: 2,
                            ..
                        }
                    ))
                )
        );
        for (policy, expected) in [
            (ReminderPolicy::None, text),
            (ReminderPolicy::Standard, full.as_str()),
        ] {
            let report = RulesTextRenderer::new(&catalog, policy).render_card(catalog.cards[0].id);
            assert!(report.is_complete(), "{text}: {:?}", report.errors);
            assert_eq!(report.plain_text(&catalog).unwrap(), expected);
        }
    }
}

#[test]
pub(crate) fn manifest_dread_refuses_nearby_unsupported_meanings() {
    let base = default_ruleset().unwrap();
    for text in [
        "Manifest dreadful.",
        "Manifest dread from your hand.",
        "Manifest dread twice.",
        "Target player manifests dread.",
        "When another creature dies, manifest dread.",
    ] {
        let source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-00000000d002", "name":"Generic Dread Near Miss", "layout":"normal", "type_line":"Creature — Beast", "power":"2", "toughness":"2", "oracle_text":text}).to_string();
        assert!(compile_oracle_fixture(&source, &base).is_err(), "{text}");
    }
}

#[test]
pub(crate) fn manifest_dread_artifact_preserves_its_tag_and_implicit_creature_vocabulary() {
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-00000000d003","name":"Generic Dread Artifact Proof","layout":"normal","mana_cost":"{0}","type_line":"Sorcery","oracle_text":"Manifest dread.","keywords":["Manifest", "Manifest dread"]}"#;
    let compiled = compile_oracle_fixture(source, &default_ruleset().unwrap()).unwrap();
    let evidence = crate::draft_evidence(&[compiled]).unwrap();
    let encoded = crate::compile_oracle_fixture_artifact(source, &evidence).unwrap();
    let decoded = crate::load_cardpack(&encoded).unwrap();
    assert!(
        decoded
            .catalog
            .registries
            .card_types
            .id_for("Creature")
            .is_some()
    );
    assert!(
        decoded
            .catalog
            .programs
            .iter()
            .any(|program| program.operations.iter().any(|op| matches!(
                op,
                Operation::ApplyAction {
                    kind: ActionKind::ManifestFromInspectedLibraryTop,
                    ..
                }
            )))
    );
    assert_eq!(ActionKind::ManifestFromInspectedLibraryTop.tag(), 175);
    assert_eq!(crate::encode_cardpack(&decoded).unwrap(), encoded);
}
