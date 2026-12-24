#[cfg(test)]
pub(crate) mod tests {
    pub(crate) fn genju_animation_is_typed_as_an_attached_black_spirit_with_a_granted_pump() {
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000066","name":"Generic Swamp Genju","layout":"normal","mana_cost":"{B}","type_line":"Enchantment — Aura","keywords":["Enchant"],"oracle_text":"Enchant Swamp\n{2}: Until end of turn, enchanted Swamp becomes a 2/2 black Spirit creature with \"{B}: This creature gets +1/+1 until end of turn.\" It's still a land.\nWhen enchanted Swamp is put into a graveyard, you may return this card from your graveyard to your hand."}"#;
        let compiled =
            crate::compiler::compile_oracle_fixture(source, &crate::default_ruleset().unwrap())
                .expect("attached land animation");
        let ruleset = crate::default_ruleset().expect("ruleset");
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
            .expect("linked ruleset");
        let catalog = crate::build_catalog(vec![compiled], &linked).expect("catalog");
        let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(
            report.plain_text(&catalog).expect("rendered text"),
            "Enchant Swamp\n{2}: Until end of turn, enchanted Swamp becomes a 2/2 black Spirit creature with \"{B}: This creature gets +1/+1 until end of turn.\" It's still a land.\nWhen enchanted Swamp is put into a graveyard, you may return this card from your graveyard to your hand."
        );
    }
}
