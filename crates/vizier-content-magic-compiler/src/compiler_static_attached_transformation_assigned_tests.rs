pub(crate) fn imprisoned_moon_oracle_text_compiles_through_generic_owners() {
    use vizier_rules::{ContributionKind as Kind, Operation};
    let text = "Enchant creature, land, or planeswalker\nEnchanted permanent is a colorless land with \"{T}: Add {C}\" and loses all other card types and abilities.";
    let source = serde_json::json!({
        "oracle_id": "339a7418-9a29-4eae-a3c2-ea590d175936",
        "name": "Imprisoned in the Moon",
        "layout": "normal",
        "type_line": "Enchantment — Aura",
        "oracle_text": text,
        "keywords": ["Enchant"]
    })
    .to_string();
    let rules = crate::default_ruleset().expect("ruleset");
    let compiled = crate::compile_json_line(&source, &rules)
        .unwrap_or_else(|failure| panic!("Oracle compilation failed: {:#?}", failure.diagnostics));
    // The host loses its old abilities. The separate grant remains
    // linked to exactly one nonintrinsic mana ability on the same card.
    let changes: Vec<_> = compiled
        .abilities
        .iter()
        .flat_map(|a| &a.program.operations)
        .filter_map(|op| {
            if let Operation::EmitContribution { kind, .. } = op {
                Some(*kind)
            } else {
                None
            }
        })
        .collect();
    assert_eq!(
        changes,
        [
            Kind::RemoveAllAbilities,
            Kind::ChangeCardTypes,
            Kind::SetColorSet,
            Kind::GrantAbility
        ]
    );
    let granted: Vec<_> = compiled.abilities.iter().filter(|a| !a.intrinsic).collect();
    assert!(
        matches!(granted.as_slice(), [ability] if ability.spec.activation.as_ref().is_some_and(|a|a.mana_ability && a.taps_source))
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&compiled))
        .expect("link compiled card ruleset");
    let catalog = crate::build_catalog(vec![compiled], &linked).expect("build catalog");
    let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    assert_eq!(
        report.plain_text(&catalog).expect("rendered Oracle text"),
        text
    );
}
