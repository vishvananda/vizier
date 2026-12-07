use crate::{CoverageStatus, ReminderPolicy, RulesTextRenderer};

fn source(text: &str) -> String {
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000f046",
        "name": "Generic Soulshift Subject", "layout": "normal",
        "type_line": "Creature — Human", "mana_cost": "{G}",
        "power": "1", "toughness": "1", "oracle_text": text, "keywords": if text.contains("Flying") { vec!["Flying", "Soulshift"] } else { vec!["Soulshift"] },
    });
    source.to_string()
}

fn compiled(text: &str) -> Result<crate::CompiledCard, Box<crate::CardCoverage>> {
    crate::compile_json_line(&source(text), &crate::default_ruleset().unwrap())
}

pub(crate) fn soulshift_compiles_renders_and_roundtrips_numbers_and_instances() {
    for text in [
        "Soulshift 0",
        "Soulshift 3",
        "Soulshift 7 (When this creature dies, you may return target Spirit card with mana value 7 or less from your graveyard to your hand.)",
        "Soulshift 1\nSoulshift 2",
        "Soulshift 1, soulshift 2",
        "Flying, soulshift 3",
    ] {
        let card = compiled(text).unwrap();
        assert_eq!(card.coverage.status, CoverageStatus::Parsed, "{text}");
        assert_eq!(
            card.abilities
                .iter()
                .filter(|ability| ability.syntax_form == "keyword.soulshift")
                .count(),
            if text.contains("Soulshift 1") { 2 } else { 1 }
        );
        let base = crate::default_ruleset().unwrap();
        let linked = crate::ruleset_for_cards(&base, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        let report = RulesTextRenderer::new(&catalog, ReminderPolicy::Standard)
            .render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        let rendered = report.plain_text(&catalog).unwrap();
        assert!(rendered.contains("Soulshift "), "{rendered}");
        assert_eq!(
            crate::normalize_oracle_for_comparison(
                &rendered,
                &if text.contains("Flying") {
                    vec!["Flying".into(), "Soulshift".into()]
                } else {
                    vec!["Soulshift".into()]
                }
            )
            .unwrap(),
            crate::normalize_oracle_for_comparison(
                text,
                &if text.contains("Flying") {
                    vec!["Flying".into(), "Soulshift".into()]
                } else {
                    vec!["Soulshift".into()]
                }
            )
            .unwrap()
        );
    }
}

pub(crate) fn soulshift_rejects_malformed_and_metadata_only_clauses() {
    for text in [
        "Soulshift",
        "Soulshift -1",
        "Soulshift X",
        "Soulshift 3 extra",
        "Soulshift 4294967296",
    ] {
        assert!(compiled(text).is_err(), "{text}");
    }
    let (ast, _, _) = super::soulshift(5);
    let crate::AbilityAst::TriggeredEffects {
        trigger,
        targets,
        effects,
        ..
    } = ast
    else {
        panic!("trigger");
    };
    assert_eq!(trigger.subject, crate::TriggerSubject::Source);
    assert_eq!(trigger.from_zone, Some(crate::AbilityZone::Battlefield));
    assert_eq!(trigger.to_zone, Some(crate::AbilityZone::Graveyard));
    assert!(
        matches!(&targets[0].predicate, crate::TargetSpecPredicate::SourceControllerZoneCardsWithSubtypesAndManaValue { maximum_mana_value: 5, required_subtypes, .. } if required_subtypes == &["Spirit"])
    );
    assert!(
        matches!(&effects[..], [crate::EffectSpec::Primitive(crate::EffectPrimitive::MoveTarget(movement))]
        if movement.optional && movement.destination == crate::ZoneMoveDestination::OwnerHand
            && movement.granted.is_none() && !movement.exile_on_departure)
    );
}

pub(crate) fn soulshift_artifact_roundtrip_preserves_target_bound_and_optional_move() {
    let text = source("Soulshift 7");
    let card = compiled("Soulshift 7").unwrap();
    let evidence = crate::draft_evidence(std::slice::from_ref(&card)).unwrap();
    let bytes = crate::compile_cardpack_artifact(&text, &evidence).unwrap();
    let loaded = crate::load_cardpack(&bytes).unwrap();
    assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
    assert!(matches!(&loaded.catalog.abilities[0].targets[0].predicate,
        crate::TargetPredicate::SourceControllerZoneCardsWithSubtypesAndManaValue {
            zone: crate::AbilityZone::Graveyard, maximum_mana_value: 7, required_subtypes, ..
        } if required_subtypes.len() == 1));
    let report = RulesTextRenderer::new(&loaded.catalog, ReminderPolicy::Standard)
        .render_card(loaded.catalog.cards[0].id);
    assert!(report.is_complete());
    assert!(
        report
            .plain_text(&loaded.catalog)
            .unwrap()
            .starts_with("Soulshift 7")
    );
}

pub(crate) fn soulshift_recognition_uses_oracle_without_metadata_and_composes_with_flying() {
    let base = crate::default_ruleset().unwrap();
    for text in ["Soulshift 7", "Flying, soulshift 3"] {
        let mut source: serde_json::Value = serde_json::from_str(&source(text)).unwrap();
        source["keywords"] = if text.contains("Flying") {
            serde_json::json!(["Flying"])
        } else {
            serde_json::json!([])
        };
        let card = crate::compile_json_line(&source.to_string(), &base).unwrap();
        assert!(
            card.abilities
                .iter()
                .any(|ability| ability.syntax_form == "keyword.soulshift")
        );
    }
}

pub(crate) fn soulshift_renderer_rejects_a_mandatory_move_mutant() {
    let base = crate::default_ruleset().unwrap();
    let card = compiled("Soulshift 3").unwrap();
    let linked = crate::ruleset_for_cards(&base, std::slice::from_ref(&card)).unwrap();
    let mut catalog = crate::build_catalog(vec![card], &linked).unwrap();
    let resolution = catalog.abilities[0].programs.resolution.unwrap();
    let program = &mut catalog.programs[resolution.index() as usize];
    for operation in &mut program.operations {
        if let vizier_rules::Operation::ApplyAction { kind, .. } = operation {
            *kind = vizier_rules::ActionKind::RelocateObject;
        }
    }
    let report =
        RulesTextRenderer::new(&catalog, ReminderPolicy::Standard).render_card(catalog.cards[0].id);
    assert!(!report.is_complete());
}
