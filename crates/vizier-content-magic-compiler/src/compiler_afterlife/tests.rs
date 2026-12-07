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
        assert_eq!(
            card.abilities
                .iter()
                .filter(|ability| ability.syntax_form == "keyword.afterlife")
                .count(),
            text.to_ascii_lowercase().matches("afterlife ").count()
        );
        let evidence = crate::draft_evidence(&[card]).unwrap();
        let bytes = crate::compile_cardpack_artifact(&source(text), &evidence).unwrap();
        let loaded = crate::load_cardpack(&bytes).unwrap();
        assert_eq!(loaded.catalog, catalog);
        assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
    }
}

fn afterlife_rejects_malformed_and_has_exact_death_effect() {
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
    let (ast, _, _) = super::afterlife(3);
    let crate::AbilityAst::TriggeredEffects {
        trigger,
        targets,
        effects,
        ..
    } = ast
    else {
        panic!("death trigger")
    };
    assert_eq!(trigger.from_zone, Some(crate::AbilityZone::Battlefield));
    assert_eq!(trigger.to_zone, Some(crate::AbilityZone::Graveyard));
    assert_eq!(trigger.subject, crate::TriggerSubject::Source);
    assert!(targets.is_empty());
    assert!(
        matches!(effects.as_slice(), [crate::EffectSpec::CreateToken {
        count: crate::ResolutionNumberExpression::Constant(3), token
    }] if token.colors == [crate::ManaColor::White, crate::ManaColor::Black]
        && token.keywords == [crate::GrantedKeyword::Flying] && token.power == 1 && token.toughness == 1)
    );
}

fn afterlife_renderer_refuses_changed_trigger_token_and_quantity() {
    let original = catalog("Afterlife 2");
    for mutation in 0..7 {
        let mut catalog = original.clone();
        match mutation {
            0 => {
                catalog.abilities[0].trigger.as_mut().unwrap().to_zone =
                    Some(crate::AbilityZone::Exile);
            }
            1 => catalog.tokens[0].keywords.clear(),
            2 => catalog.tokens[0].toughness = Some(crate::NumberExpr::Constant(2)),
            3 => catalog.tokens[0].colors = crate::ColorSet::default(),
            4 => {
                catalog.abilities[0].trigger.as_mut().unwrap().subject = crate::TriggerSubject::Any;
            }
            5 => {
                let id = catalog.abilities[0].programs.resolution.unwrap();
                let program = &mut catalog.programs[usize::try_from(id.index()).unwrap()];
                if let vizier_rules::Operation::ConstInt { value, .. } = &mut program.operations[0]
                {
                    *value = -1;
                }
            }
            6 => {
                let id = catalog.abilities[0].programs.resolution.unwrap();
                let program = &mut catalog.programs[usize::try_from(id.index()).unwrap()];
                program.operations.insert(
                    0,
                    vizier_rules::Operation::ConstInt {
                        out: vizier_rules::Register::new(9, vizier_rules::ValueType::Int),
                        value: 4,
                    },
                );
            }
            _ => unreachable!(),
        }
        let report = RulesTextRenderer::new(&catalog, ReminderPolicy::Standard)
            .render_card(catalog.cards[0].id);
        assert!(!report.is_complete(), "mutant {mutation}");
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
    afterlife_rejects_malformed_and_has_exact_death_effect();
    afterlife_renderer_refuses_changed_trigger_token_and_quantity();
    afterlife_metadata_and_normalization_preserve_quantities_and_clauses();
}
