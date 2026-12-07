use super::*;

const SOURCE: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000000396","name":"Generic Mana Ward","layout":"normal","mana_cost":"{1}{U}","type_line":"Enchantment — Aura","oracle_text":"Enchant enchantment\nAt the beginning of the upkeep of enchanted enchantment's controller, that player may pay any amount of mana. This Aura deals 2 damage to that player. Prevent X of that damage, where X is the amount of mana that player paid this way."}"#;

#[test]
fn variable_payment_renders_the_damage_and_prevention_terms() {
    let ruleset = default_ruleset().unwrap();
    for amount in [2, 5] {
        let source = SOURCE.replace("deals 2 damage", &format!("deals {amount} damage"));
        let compiled = crate::compile_oracle_fixture(&source, &ruleset).unwrap();
        let linked = ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).unwrap();
        let catalog = crate::build_catalog(vec![compiled], &linked).unwrap();
        let text = RulesTextRenderer::new(&catalog, ReminderPolicy::None)
            .render_card(catalog.cards[0].id)
            .plain_text(&catalog)
            .unwrap();
        let source: CardSource = serde_json::from_str(&source).unwrap();
        assert_eq!(source.oracle_text.as_ref(), Some(&text));
    }
}

#[test]
fn variable_payment_renderer_rejects_missing_or_different_unpaid_damage() {
    let ruleset = default_ruleset().unwrap();
    let compiled = crate::compile_oracle_fixture(SOURCE, &ruleset).unwrap();
    let linked = ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).unwrap();
    let catalog = crate::build_catalog(vec![compiled], &linked).unwrap();
    let alternate = catalog.abilities[1]
        .resolution_payment
        .as_ref()
        .unwrap()
        .alternate_program
        .unwrap();
    let alternate_index = usize::try_from(alternate.index()).unwrap();
    for mutation in 0..4 {
        let mut changed = catalog.clone();
        match mutation {
            0 => {
                changed.abilities[1]
                    .resolution_payment
                    .as_mut()
                    .unwrap()
                    .alternate_program = None;
            }
            1 => {
                let program = &mut changed.programs[alternate_index];
                let vizier_rules::Operation::ConstInt { value, .. } = &mut program.operations[0]
                else {
                    panic!("constant damage");
                };
                *value += 1;
            }
            2 => {
                let program = &mut changed.programs[alternate_index];
                let vizier_rules::Operation::ProposeEvent { inputs, .. } =
                    &mut program.operations[1]
                else {
                    panic!("damage proposal");
                };
                inputs.swap(0, 1);
            }
            _ => {
                changed.abilities[1]
                    .resolution_payment
                    .as_mut()
                    .unwrap()
                    .preparation_program = Some(alternate);
            }
        }
        let report =
            RulesTextRenderer::new(&changed, ReminderPolicy::None).render_card(changed.cards[0].id);
        assert!(
            !report.is_complete(),
            "mutation {mutation} must not render unchanged Oracle text"
        );
    }
}
