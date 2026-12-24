use crate::{ReminderPolicy, RulesTextRenderer};

fn source(text: &str) -> String {
    serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000af71",
        "name": "Generic Afterlife Subject", "layout": "normal",
        "type_line": "Creature — Thrull", "power": "2", "toughness": "3",
        "oracle_text": text, "keywords": if text.contains("Flying") { vec!["Flying"] } else if text.contains("Vigilance") { vec!["Vigilance"] } else { vec![] },
    }).to_string()
}

fn catalog(text: &str) -> crate::DefinitionCatalog {
    let rules = crate::default_ruleset().unwrap();
    let card = crate::compile_json_line(&source(text), &rules).unwrap();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    crate::build_catalog(vec![card], &linked).unwrap()
}

fn afterlife_numbers_composition_and_artifact_roundtrip() {
    for text in [
        "Afterlife 0",
        "Afterlife 1",
        "Afterlife 2",
        "Afterlife 12",
        "Afterlife 1 (When this creature dies, create a 1/1 white and black Spirit creature token with flying.)",
        "Afterlife 2 (When this creature dies, create two 1/1 white and black Spirit creature tokens with flying.)",
        "Flying\nAfterlife 1",
        "Vigilance\nAfterlife 1",
        "Flying, afterlife 3",
        "Afterlife 1\nAfterlife 2",
        "Afterlife 1, afterlife 2",
    ] {
        let catalog = catalog(text);
        let report = RulesTextRenderer::new(&catalog, ReminderPolicy::Standard)
            .render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{text}: {:?}", report.errors);
        let rendered = report.plain_text(&catalog).unwrap();
        let keywords = [
            "Afterlife".to_owned(),
            "Flying".to_owned(),
            "Vigilance".to_owned(),
        ];
        assert_eq!(
            crate::normalize_oracle_for_comparison(&rendered, &keywords).unwrap(),
            crate::normalize_oracle_for_comparison(text, &keywords).unwrap(),
            "{text}"
        );
        let rules = crate::default_ruleset().unwrap();
        let card = crate::compile_json_line(&source(text), &rules).unwrap();
        let evidence = crate::draft_evidence(&[card]).unwrap();
        let bytes = crate::compile_cardpack_artifact(&source(text), &evidence).unwrap();
        let loaded = crate::load_cardpack(&bytes).unwrap();
        assert_eq!(loaded.catalog, catalog);
        assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
    }
}

fn afterlife_rejects_malformed() {
    for text in [
        "Afterlife",
        "Afterlife -1",
        "Afterlife X",
        "Afterlife 1 extra",
        "Afterlife 4294967296",
    ] {
        assert!(
            crate::compile_json_line(&source(text), &crate::default_ruleset().unwrap()).is_err(),
            "{text}"
        );
    }
}

fn afterlife_metadata_and_normalization_preserve_quantities_and_clauses() {
    let rules = crate::default_ruleset().unwrap();
    let mut input: serde_json::Value = serde_json::from_str(&source("Afterlife 2")).unwrap();
    input["keywords"] = serde_json::json!(["Afterlife"]);
    let card = crate::compile_json_line(&input.to_string(), &rules).unwrap();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    let report =
        RulesTextRenderer::new(&catalog, ReminderPolicy::Standard).render_card(catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    assert_eq!(report.plain_text(&catalog).unwrap(), "Afterlife 2");
    let keywords = ["Afterlife".to_owned()];
    let normalize = |text| crate::normalize_oracle_for_comparison(text, &keywords).unwrap();
    assert_eq!(
        normalize("Afterlife 1, afterlife 2"),
        normalize("Afterlife 1\nAfterlife 2")
    );
    assert_ne!(
        normalize("Afterlife 1, afterlife 2"),
        normalize("Afterlife 2\nAfterlife 2")
    );
    for text in ["Afterlife 2, draw a card.", "Afterlife 2 extra"] {
        assert_eq!(normalize(text), text);
    }
}

pub(crate) fn assertions() {
    afterlife_numbers_composition_and_artifact_roundtrip();
    afterlife_rejects_malformed();
    afterlife_metadata_and_normalization_preserve_quantities_and_clauses();
}

#[test]
fn afterlife_death_trigger_creates_the_printed_spirit_batch() {
    use vizier_rules::{Operation, ProposalKind};

    let rules = crate::default_ruleset().unwrap();
    let card = crate::compile_json_line(&source("Afterlife 2"), &rules).unwrap();
    let ability = &card.abilities[0];
    let trigger = ability.spec.trigger.as_ref().unwrap();
    assert_eq!(trigger.from_zone, Some(crate::AbilityZone::Battlefield));
    assert_eq!(trigger.to_zone, Some(crate::AbilityZone::Graveyard));
    assert_eq!(trigger.subject, crate::TriggerSubject::Source);
    assert_eq!(ability.tokens, [super::spirit()]);
    let operations = &ability.program.operations;
    let inputs = operations
        .iter()
        .find_map(|op| match op {
            Operation::ProposeEvent {
                kind: ProposalKind::CreateToken,
                inputs,
                ..
            } => Some(inputs),
            _ => None,
        })
        .expect("token creation proposal");
    assert_eq!(inputs.len(), 3);
    assert!(operations.iter().any(|op| matches!(op,
        Operation::ConstInt { out, value: 2 } if *out == inputs[2])));
}
