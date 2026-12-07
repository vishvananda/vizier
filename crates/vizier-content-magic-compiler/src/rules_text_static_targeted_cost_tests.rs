use crate::{ReminderPolicy, RulesTextRenderer, default_ruleset, ruleset_for_cards};

pub(super) fn assert_targeted_activation_cost_reduction_renders_oracle_text() {
    let source = r#"{"oracle_id":"70538676-2ffb-4cad-827e-b55e81088678","name":"Dwarven Mauler","layout":"normal","mana_cost":"{R}","type_line":"Creature — Dwarf Warrior","oracle_text":"Equip abilities you activate that target this creature cost {2} less to activate.","power":"2","toughness":"1"}"#;
    let ruleset = default_ruleset().expect("ruleset");
    let compiled =
        crate::compile_oracle_fixture(source, &ruleset).expect("targeted reduction card");
    let linked =
        ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).expect("linked ruleset");
    let catalog = crate::build_catalog(vec![compiled], &linked).expect("catalog");
    let report =
        RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);

    assert!(report.is_complete(), "{:?}", report.errors);
    assert_eq!(
        report.plain_text(&catalog).expect("plain text"),
        "Equip abilities you activate that target this creature cost {2} less to activate."
    );
}

pub(super) fn assert_equip_keyword_renders_from_the_typed_action() {
    let source = r#"{"oracle_id":"70538676-2ffb-4cad-827e-b55e81088679","name":"Generic Equipping Artifact","layout":"normal","mana_cost":"{2}","type_line":"Artifact — Equipment","oracle_text":"Equip {4}","keywords":["Equip"]}"#;
    let ruleset = default_ruleset().expect("ruleset");
    let compiled = crate::compile_oracle_fixture(source, &ruleset).expect("Equip card");
    let linked =
        ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).expect("linked ruleset");
    let catalog = crate::build_catalog(vec![compiled], &linked).expect("catalog");
    let report =
        RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    assert_eq!(report.plain_text(&catalog).expect("text"), "Equip {4}");
}
