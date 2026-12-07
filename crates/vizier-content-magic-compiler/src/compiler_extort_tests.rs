use crate::{
    CoverageStatus, ReminderPolicy, RulesTextRenderer, build_catalog, compile_json_line,
    default_ruleset, ruleset_for_cards,
};

fn source(text: &str, creature: bool) -> String {
    serde_json::json!({"oracle_id":"00000000-0000-4000-8000-0000000e0101",
        "name":"Generic Tithe Permanent", "layout":"normal",
        "type_line":if creature { "Creature" } else { "Enchantment" },
        "oracle_text":text, "keywords":if text.starts_with("Flying") {vec!["Flying", "Extort"]} else {vec!["Extort"]},
        "power":if creature {Some("2")} else {None},
        "toughness":if creature {Some("3")} else {None}})
    .to_string()
}

pub(crate) fn extort_compiles_renders_and_roundtrips_independent_instances() {
    let ruleset = default_ruleset().unwrap();
    for (text, count, creature) in [
        ("Extort", 1, true),
        ("Extort", 1, false),
        ("Flying\nExtort", 1, true),
        ("Extort\nExtort", 2, true),
        (
            "Extort (Whenever you cast a spell, you may pay {W/B}. If you do, each opponent loses 1 life and you gain that much life.)",
            1,
            true,
        ),
    ] {
        let mut source = source(text, creature);
        if !creature {
            let mut parsed: serde_json::Value = serde_json::from_str(&source).unwrap();
            parsed["keywords"] = serde_json::json!([]);
            source = parsed.to_string();
        }
        let compiled = compile_json_line(&source, &ruleset).unwrap();
        assert_eq!(compiled.coverage.status, CoverageStatus::Parsed);
        assert_eq!(compiled.abilities.len(), count);
        let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).unwrap();
        let bytes = crate::compile_cardpack_artifact(&source, &evidence).unwrap();
        let loaded = crate::load_cardpack(&bytes).unwrap();
        assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
        let report = RulesTextRenderer::new(&loaded.catalog, ReminderPolicy::None)
            .render_card(loaded.catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(
            report.plain_text(&loaded.catalog).unwrap(),
            text.split(" (").next().unwrap()
        );
    }
    for text in [
        "Extortion",
        "Extort {B}",
        "Whenever you cast a creature spell, extort.",
    ] {
        assert!(compile_json_line(&source(text, true), &ruleset).is_err());
    }
}

pub(crate) fn extort_renderer_refuses_changed_trigger_payment_or_loss() {
    let ruleset = default_ruleset().unwrap();
    let compiled = compile_json_line(&source("Extort", true), &ruleset).unwrap();
    let ruleset = ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).unwrap();
    let catalog = build_catalog(vec![compiled], &ruleset).unwrap();
    for mutation in 0..4 {
        let mut changed = catalog.clone();
        let ability = &mut changed.abilities[0];
        match mutation {
            0 => {
                ability.trigger.as_mut().unwrap().controller_scope =
                    crate::TriggerControllerScope::Any;
            }
            1 => {
                ability.resolution_payment.as_mut().unwrap().effect_on =
                    crate::ResolutionPaymentOutcome::Declined;
            }
            2 => ability.resolution_payment = None,
            _ => {
                let index = usize::try_from(ability.programs.resolution.unwrap().index()).unwrap();
                let vizier_rules::Operation::ConstInt { value, .. } =
                    &mut changed.programs[index].operations[1]
                else {
                    panic!("loss");
                };
                *value = 2;
            }
        }
        let report =
            RulesTextRenderer::new(&changed, ReminderPolicy::None).render_card(changed.cards[0].id);
        assert!(!report.is_complete(), "mutation {mutation} must be refused");
    }
}
