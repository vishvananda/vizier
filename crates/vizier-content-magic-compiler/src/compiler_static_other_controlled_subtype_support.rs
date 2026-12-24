pub(crate) fn assert_controlled_subtype_lords_render_canonical_oracle() {
    let examples = [
        (
            "Generic Spirit Captain",
            "Creature — Spirit Soldier",
            "Other Spirit creatures you control get +1/+1 and have hexproof. (They can't be the targets of spells or abilities your opponents control.)",
        ),
        (
            "Generic Spirit Banner",
            "Creature — Spirit",
            "Other Spirit creatures you control get +1/+0.",
        ),
        (
            "Generic Spirit Warden",
            "Creature — Spirit",
            "Other Spirit creatures you control get +0/+1.",
        ),
        (
            "Generic Merfolk Commander",
            "Creature — Merfolk Soldier",
            "Other Merfolk creatures you control get +1/+1.",
        ),
        (
            "Generic Goblin Chieftain",
            "Creature — Goblin",
            "Other Goblin creatures you control get +1/+1 and have haste.",
        ),
    ];

    let ruleset = crate::default_ruleset().expect("default ruleset");
    for (ordinal, (name, type_line, oracle_text)) in examples.into_iter().enumerate() {
        let oracle_id = format!("00000000-0000-4000-8000-00000000{:04x}", ordinal + 1);
        let source = format!(
            r#"{{"oracle_id":"{oracle_id}","name":"{name}","layout":"normal","mana_cost":"{{1}}","type_line":"{type_line}","oracle_text":"{oracle_text}","power":"2","toughness":"2"}}"#
        );
        let compiled =
            crate::compiler::compile_oracle_fixture(&source, &ruleset).expect("lord compiles");
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
            .expect("lord ruleset");
        let catalog = crate::build_catalog(vec![compiled], &linked).expect("lord catalog");
        let without_reminder = oracle_text.split(" (").next().unwrap();
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id)
            .plain_text(&catalog)
            .expect("lord without reminder");
        assert_eq!(rendered, without_reminder);
    }
}
