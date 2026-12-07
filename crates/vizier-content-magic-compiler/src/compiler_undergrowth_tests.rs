// Recipient impact: this composes the existing graveyard selector, count, life/damage
// proposals and entry-counter action. Foundation life/damage/entry/zero cases cover
// native behavior. Initial views, targeting/payment, wire round trips and recipient
// roots remain unverified by these native cases; no PlayerView admission is claimed.
pub(crate) fn counted_forms_compile_render_and_roundtrip_without_card_identity() {
    let rules = crate::default_ruleset().unwrap();
    for body in [
        "When this creature enters, you gain 1 life for each creature card in your graveyard.",
        "When this creature enters, it deals 1 damage to target opponent for each creature card in your graveyard.",
        "This creature enters with a +1/+1 counter on it for each creature card in your graveyard.",
        "This creature enters with a number of +1/+1 counters on it equal to the number of creature cards in your graveyard.",
    ] {
        for word in [false, true] {
            let text = if word {
                format!("Undergrowth — {body}")
            } else {
                body.to_owned()
            };
            let source = serde_json::json!({
                "oracle_id":"00000000-0000-4000-8000-00000000d601", "name":"Generic Graveyard Observer", "layout":"normal",
                "type_line":"Creature", "mana_cost":"{2}{G}", "oracle_text":text, "power":"2", "toughness":"3",
                "keywords":if word { vec!["Undergrowth"] } else { vec![] }
            }).to_string();
            let compiled = crate::compile_json_line(&source, &rules).unwrap();
            assert_eq!(compiled.abilities.len(), 1, "ability words add no rule");
            let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).unwrap();
            let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&compiled)).unwrap();
            let catalog = crate::build_catalog(vec![compiled], &linked).unwrap();
            let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
                .render_card(catalog.cards[0].id);
            assert!(report.is_complete(), "{:?}", report.errors);
            assert_eq!(report.plain_text(&catalog).unwrap(), text);
            let bytes = crate::compile_cardpack_artifact(&source, &evidence).unwrap();
            let loaded = crate::load_cardpack(&bytes).unwrap();
            assert_eq!(loaded.catalog.canonical_hash(), catalog.canonical_hash());
        }
    }
}
