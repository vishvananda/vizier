use crate::{
    ReminderPolicy, RulesTextRenderer, build_catalog, compile_oracle_fixture, default_ruleset,
    ruleset_for_cards,
};

fn source(text: &str) -> String {
    serde_json::json!({"oracle_id":"00000000-0000-4000-8000-00000000d168",
        "name":"Generic Disguise Subject", "layout":"normal", "mana_cost":"{7}",
        "type_line":"Creature — Beast", "oracle_text":text, "power":"4", "toughness":"5",
        "keywords":["Disguise"]})
    .to_string()
}

pub(crate) fn disguise_costs_compile_with_granted_only_typed_ward() {
    let base = default_ruleset().expect("ruleset");
    for cost in ["{0}", "{U}", "{5}", "{2}{B}", "{4}{R/G}{R/G}", "{X}{3}{W}"] {
        let card =
            crate::compiler::compile_oracle_fixture(&source(&format!("Disguise {cost}")), &base)
                .expect("disguise");
        let action = &card.abilities[0];
        assert_eq!(action.mechanic_id, "disguise");
        assert!(action.intrinsic);
        assert_eq!(
            action.spec.effects,
            [crate::EffectSpec::turn_source_face_up()]
        );
        let symbols = crate::source::parse_mana_cost(cost).unwrap();
        let expected = crate::catalog_builder::parse_mana_cost(&symbols).unwrap();
        assert_eq!(
            action
                .spec
                .activation
                .as_ref()
                .and_then(|activation| activation.mana_cost.as_ref()),
            Some(&expected)
        );
        let mut morph = action.ast.clone();
        let crate::AbilityAst::ActivatedEffects { effects, .. } = &mut morph else {
            panic!("face-up special action");
        };
        effects.clear();
        assert_ne!(
            crate::hash::ability_ast_hash(&action.ast),
            crate::hash::ability_ast_hash(&morph)
        );
        let ward = &card.abilities[1];
        assert!(!ward.intrinsic);
        assert_eq!(ward.mechanic_id, "disguise.ward");
        assert_eq!(
            ward.spec.trigger.as_ref().expect("trigger").event,
            crate::TriggerEventKind::BecomesTarget
        );
        assert!(ward.program.operations.iter().any(|op| matches!(
            op,
            vizier_rules::Operation::ApplyAction {
                kind: vizier_rules::ActionKind::CounterStackObject,
                ..
            }
        )));
        let ruleset = ruleset_for_cards(&base, std::slice::from_ref(&card)).expect("ruleset");
        let catalog = build_catalog(vec![card], &ruleset).expect("typed catalog");
        assert_eq!(catalog.faces[0].abilities.len(), 1, "ward is not printed");
    }
}

pub(crate) fn disguise_near_misses_reject() {
    let base = default_ruleset().expect("ruleset");
    for text in [
        "Disguise",
        "Disguised {U}",
        "Disguise {Q}",
        "Disguise {U}: Draw a card.",
        "Disguise {T}",
    ] {
        assert!(
            compile_oracle_fixture(&source(text), &base).is_err(),
            "{text}"
        );
    }
}

pub(crate) fn disguise_renders_its_cost_without_face_up_ward() {
    let base = default_ruleset().expect("ruleset");
    let text = "Disguise {4}{R/G}{R/G} (You may cast this card face down for {3} as a 2/2 creature with ward {2}. Turn it face up any time for its disguise cost.)";
    let card = compile_oracle_fixture(&source(text), &base).expect("disguise");
    let ruleset = ruleset_for_cards(&base, std::slice::from_ref(&card)).expect("ruleset");
    let catalog = build_catalog(vec![card], &ruleset).expect("catalog");
    let report =
        RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    assert_eq!(
        report.plain_text(&catalog).expect("text"),
        "Disguise {4}{R/G}{R/G}"
    );
}

pub(crate) fn assert_disguise_regressions() {
    disguise_costs_compile_with_granted_only_typed_ward();
    disguise_near_misses_reject();
    disguise_renders_its_cost_without_face_up_ward();
}
