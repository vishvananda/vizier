#[cfg(test)]
pub(crate) mod tests {
    use crate::{PermanentType, ResolutionSacrificeOutcome, TargetSpecPredicate};

    const CLAUSE: &str = "When this creature enters, you may sacrifice an artifact. If you do, this creature deals 4 damage divided as you choose among any number of targets.";

    pub(crate) fn links_optional_artifact_sacrifice_to_triggered_divided_damage() {
        let source = r#"{"oracle_id":"e93089b1-e790-402b-a994-69a7e422e4f2","name":"Kuldotha Flamefiend","layout":"normal","mana_cost":"{4}{R}{R}","type_line":"Creature — Elemental","oracle_text":"When this creature enters, you may sacrifice an artifact. If you do, this creature deals 4 damage divided as you choose among any number of targets.","power":"4","toughness":"4","set":"mbs","collector_number":"69","colors":["R"]}"#;
        let ruleset = crate::compiler_ruleset::stable_base_ruleset().unwrap();
        let compiled = crate::compile_oracle_fixture(source, &ruleset).expect("linked trigger");
        let ability = &compiled.abilities[0];
        let sacrifice = ability
            .spec
            .trigger
            .as_ref()
            .expect("trigger")
            .resolution_sacrifice
            .as_ref()
            .expect("trigger must carry the optional sacrifice");
        assert_eq!(
            sacrifice.predicate,
            TargetSpecPredicate::PermanentTypes(vec![PermanentType::Artifact])
        );
        assert_eq!(sacrifice.minimum, 0);
        assert_eq!(sacrifice.effect_on, ResolutionSacrificeOutcome::Sacrificed);
        assert_eq!(ability.spec.targets.len(), 1);
        assert!(ability.spec.effects.is_empty());
        assert_eq!(
            vizier_content_magic::chosen_damage_division(&ability.program),
            Some((1, crate::NumberExpr::Constant(4)))
        );

        assert_eq!(
            ability.program.kind,
            vizier_rules::ProgramKind::TriggerResolution
        );
        let linked_rules = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
            .expect("linked ruleset");
        let catalog = crate::build_catalog(vec![compiled], &linked_rules).expect("catalog");
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(rendered.plain_text(&catalog).expect("rules text"), CLAUSE);

        let sibling = source
            .replace(
                "e93089b1-e790-402b-a994-69a7e422e4f2",
                "00000000-0000-4000-8000-000000000221",
            )
            .replace("Kuldotha Flamefiend", "Generic Flame Elemental")
            .replace("deals 4 damage", "deals 2 damage");
        let compiled = crate::compile_oracle_fixture(&sibling, &ruleset).expect("generic sibling");
        assert_eq!(
            vizier_content_magic::chosen_damage_division(&compiled.abilities[0].program),
            Some((1, crate::NumberExpr::Constant(2)))
        );
    }
}
