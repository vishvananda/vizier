use crate::{ReminderPolicy, RulesTextRenderer};

fn source(text: &str, spell: bool) -> String {
    let mut source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-00000000b055",
        "name":"Generic Haunt Subject", "layout":"normal", "mana_cost":"{1}{W}",
        "type_line":if spell {"Sorcery"} else {"Creature"}, "oracle_text":text, "keywords":["Haunt"]});
    if !spell {
        source["power"] = "2".into();
        source["toughness"] = "3".into();
    }
    source.to_string()
}

#[test]
fn haunt_compiles_renders_and_artifact_roundtrips() {
    let base = crate::default_ruleset().unwrap();
    let cry = r#"{"oracle_id":"2b455d6a-dfee-4828-8873-094caf85c584","name":"Cry of Contrition","layout":"normal","mana_cost":"{B}","type_line":"Sorcery","oracle_text":"Target player discards a card.\nHaunt (When this spell card is put into a graveyard after resolving, exile it haunting target creature.)\nWhen the creature this card haunts dies, target player discards a card.","keywords":["Haunt"]}"#;
    let exact = crate::compile_oracle_fixture(cry, &base).expect("exact printed Cry of Contrition");
    assert!(exact.coverage.diagnostics.is_empty());
    let rules = crate::ruleset_for_cards(&base, std::slice::from_ref(&exact)).unwrap();
    let catalog = crate::build_catalog(vec![exact.clone()], &rules).unwrap();
    let report =
        RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    assert_eq!(
        report.plain_text(&catalog).unwrap(),
        "Target player discards a card.\nHaunt\nWhen the creature this card haunts dies, target player discards a card."
    );
    let evidence = crate::draft_evidence(&[exact]).unwrap();
    let bytes = crate::compile_oracle_fixture_artifact(cry, &evidence).unwrap();
    let loaded = crate::load_cardpack(&bytes).unwrap();
    assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
    for (spell, text, count) in [
        (
            true,
            "Target player discards a card.\nHaunt\nWhen the creature this card haunts dies, target player discards a card.",
            3,
        ),
        (false, "Haunt", 1),
        (
            true,
            "Destroy target enchantment.\nHaunt\nWhen the creature this card haunts dies, destroy target enchantment.",
            3,
        ),
        (
            false,
            "Haunt\nWhen this creature enters or the creature it haunts dies, destroy target enchantment.",
            3,
        ),
    ] {
        let json = source(text, spell);
        let card = crate::compile_oracle_fixture(&json, &base).unwrap();
        assert!(
            card.coverage.diagnostics.is_empty(),
            "{:?}",
            card.coverage.diagnostics
        );
        assert_eq!(card.abilities.len(), count);
        assert!(
            card.abilities
                .iter()
                .any(|ability| ability.program == vizier_content_magic::haunt_program::program())
        );
        let rules = crate::ruleset_for_cards(&base, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card.clone()], &rules).unwrap();
        let report =
            RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
        assert!(
            report.is_complete(),
            "{:?}\n{:?}",
            report.errors,
            catalog.abilities
        );
        assert_eq!(report.plain_text(&catalog).unwrap(), text);
        let evidence = crate::draft_evidence(&[card]).unwrap();
        let bytes = crate::compile_oracle_fixture_artifact(&json, &evidence).unwrap();
        let loaded = crate::load_cardpack(&bytes).unwrap();
        assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
    }
}

#[test]
fn printed_seize_the_soul_compiles_renders_and_roundtrips() {
    let source = r#"{"id": "29bf245f-e8e0-4d32-8cd7-06d832609910", "oracle_id": "91557f08-15b1-4e3e-90fd-cec35ed0868a", "name": "Seize the Soul", "layout": "normal", "mana_cost": "{2}{B}{B}", "type_line": "Instant", "oracle_text": "Destroy target nonwhite, nonblack creature. Create a 1/1 white Spirit creature token with flying.\nHaunt (When this spell card is put into a graveyard after resolving, exile it haunting target creature.)\nWhen the creature this card haunts dies, destroy target nonwhite, nonblack creature. Create a 1/1 white Spirit creature token with flying.", "colors": ["B"], "color_identity": ["B"], "keywords": ["Haunt"], "set": "gpt", "collector_number": "61"}"#;
    let base = crate::default_ruleset().unwrap();
    let compiled = crate::compile_oracle_fixture(source, &base).expect("complete printed Seize");
    assert!(
        compiled.coverage.diagnostics.is_empty(),
        "{:?}",
        compiled.coverage.diagnostics
    );
    let rules = crate::ruleset_for_cards(&base, std::slice::from_ref(&compiled)).unwrap();
    let catalog = crate::build_catalog(vec![compiled.clone()], &rules).unwrap();
    let death = catalog
        .abilities
        .iter()
        .find(|ability| {
            ability.trigger.as_ref().is_some_and(|trigger| {
                trigger.observation_condition
                    == Some(vizier_content_magic::TriggerObservationCondition::HauntedCreatureDies)
            })
        })
        .expect("linked death trigger");
    let spell = catalog
        .abilities
        .iter()
        .find(|ability| ability.trigger.is_none())
        .unwrap();
    assert_eq!(death.targets, spell.targets);
    let resolution = catalog.program(death.programs.resolution.unwrap()).unwrap();
    assert_eq!(
        resolution.kind,
        vizier_rules::ProgramKind::TriggerResolution
    );
    assert_eq!(death.captures, resolution.captures);
    let report =
        RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    assert_eq!(
        report.plain_text(&catalog).unwrap(),
        "Destroy target nonwhite, nonblack creature. Create a 1/1 white Spirit creature token with flying.\nHaunt\nWhen the creature this card haunts dies, destroy target nonwhite, nonblack creature. Create a 1/1 white Spirit creature token with flying."
    );
    let evidence = crate::draft_evidence(&[compiled]).unwrap();
    let bytes = crate::compile_oracle_fixture_artifact(source, &evidence).unwrap();
    let loaded = crate::load_cardpack(&bytes).unwrap();
    assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
}

#[test]
fn haunt_rejects_near_miss_syntax() {
    let base = crate::default_ruleset().unwrap();
    for text in ["Haunt 2", "Haunt target creature", "Haunt extra"] {
        assert!(crate::compile_oracle_fixture(&source(text, false), &base).is_err());
    }
}

pub(crate) fn assert_support() {
    haunt_compiles_renders_and_artifact_roundtrips();
    haunt_rejects_near_miss_syntax();
}
