#[cfg(test)]
pub(super) mod tests {
    use vizier_rules::{ActionKind, Operation, ProgramKind};

    use crate::{
        AbilityKind, CatalogRulesTextPolicy, ReminderPolicy, RulesTextRenderer, compile_catalog,
        compile_json_line, default_ruleset,
    };

    pub(crate) fn attached_creature_owner_hand_return_compiles_to_attached_move() {
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-00000000a342","name":"Generic Returning Aura","layout":"normal","mana_cost":"{2}{W}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\n{W}: Return enchanted creature to its owner's hand.","keywords":["Enchant"]}"#;
        let rules = default_ruleset().expect("ruleset");
        let compiled = compile_json_line(source, &rules).expect("Aura return compiles");
        let ability = compiled
            .abilities
            .iter()
            .find(|ability| ability.spec.kind == AbilityKind::Activated)
            .expect("activated Aura ability");
        assert_eq!(ability.program.kind, ProgramKind::Resolution);
        assert!(ability.program.operations.iter().any(|operation| matches!(
            operation,
            Operation::ApplyAction {
                kind: ActionKind::MoveAttachedObject,
                ..
            }
        )));
        let catalog = compile_catalog(
            &rules,
            vec![compiled],
            None,
            CatalogRulesTextPolicy::RequireComplete,
        )
        .expect("catalog")
        .catalog;
        let rendered = RulesTextRenderer::new(&catalog, ReminderPolicy::None)
            .render_card(catalog.cards[0].id)
            .plain_text(&catalog)
            .expect("render");
        assert_eq!(
            rendered,
            "Enchant creature\n{W}: Return enchanted creature to its owner's hand."
        );
    }
}
