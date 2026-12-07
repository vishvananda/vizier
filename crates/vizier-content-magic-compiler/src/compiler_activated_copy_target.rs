#[cfg(test)]
pub(crate) mod tests {
    use crate::{AbilityAst, EffectSpec, SpellCopySpec, TargetSpecPredicate};

    pub(crate) fn compiles_oracle_activated_copy_on_an_enchanted_creature() {
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000991","name":"Generic Copy Grant Aura","layout":"normal","mana_cost":"{1}{R}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nEnchanted creature has \"{R}, {T}: Copy target instant or sorcery spell you control. You may choose new targets for the copy.\"","keywords":["Enchant"]}"#;
        let compiled =
            crate::compile_json_line(source, &crate::default_ruleset().expect("ruleset"))
                .expect("Aura with activated copy compiles");

        assert!(compiled.abilities.iter().any(|ability| matches!(
            &ability.ast,
            AbilityAst::StaticGrantAbility { granted, .. }
                if matches!(granted.as_ref(), AbilityAst::ActivatedEffects {
                    activation,
                    targets,
                    effects,
                    ..
                } if activation.taps_source && targets.len() == 1 && targets[0].predicate == TargetSpecPredicate::SpellCardTypesControlledBySourceController(vec![
                    "Instant".to_owned(), "Sorcery".to_owned()
                ]) && effects.as_slice() == [EffectSpec::CopyTargetSpell(SpellCopySpec::Target { replacement_colors: None })])
        )));
    }

    pub(crate) fn compiles_assigned_dual_casting_oracle_identity() {
        let source = r#"{"oracle_id":"4d22b01b-63dd-4698-a221-0acaefb2000b","name":"Dual Casting","layout":"normal","mana_cost":"{1}{R}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nEnchanted creature has \"{R}, {T}: Copy target instant or sorcery spell you control. You may choose new targets for the copy.\"","keywords":["Enchant"]}"#;
        let compiled =
            crate::compile_json_line(source, &crate::default_ruleset().expect("ruleset"))
                .expect("assigned Dual Casting Oracle identity compiles");

        assert_eq!(
            compiled.coverage.status,
            crate::CoverageStatus::Parsed,
            "{:?}",
            compiled.coverage
        );
        assert!(compiled.abilities.iter().any(|ability| matches!(
            &ability.ast,
            AbilityAst::StaticGrantAbility { granted, .. }
                if matches!(granted.as_ref(), AbilityAst::ActivatedEffects {
                    effects,
                    ..
                } if effects.as_slice() == [EffectSpec::CopyTargetSpell(SpellCopySpec::Target { replacement_colors: None })])
        )));

        let evidence = crate::draft_evidence(std::slice::from_ref(&compiled))
            .expect("Dual Casting draft evidence");
        let artifact = crate::compile_cardpack_artifact(source, &evidence)
            .expect("Dual Casting cardpack artifact");
        crate::load_cardpack(&artifact).expect("Dual Casting cardpack loads");
    }
    pub(crate) fn preserves_colors_roundtrips_and_rejects_changed_contracts() {
        let text = "{R}, {T}: Copy target instant or sorcery spell you control. You may choose new targets for the copy.";
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000000991", "name": "Generic Spell Copier",
            "layout": "normal", "type_line": "Creature", "power": "1", "toughness": "1", "oracle_text": text,
        }).to_string();
        let ruleset = crate::default_ruleset().unwrap();
        let card = crate::compile_oracle_fixture(&source, &ruleset).unwrap();
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).unwrap();
        let evidence = crate::draft_evidence(std::slice::from_ref(&card)).unwrap();
        let bytes = crate::compile_oracle_fixture_artifact(&source, &evidence).unwrap();
        let loaded = crate::load_cardpack(&bytes).unwrap();
        assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(report.plain_text(&catalog).unwrap(), text);
        let id = catalog.abilities[0].programs.resolution.unwrap();
        let program = catalog.program(id).unwrap();
        let [
            vizier_rules::Operation::ConstBool { value: false, .. },
            vizier_rules::Operation::ConstInt { value: 0, .. },
            vizier_rules::Operation::ConstBool { value: true, .. },
            vizier_rules::Operation::ApplyAction {
                kind: vizier_rules::ActionKind::CopyTargetSpell,
                ..
            },
            vizier_rules::Operation::Return,
        ] = program.operations.as_slice()
        else {
            panic!("color-preserving copy");
        };
        for operation in [0, 1, 2] {
            let mut changed = catalog.clone();
            let program = &mut changed.programs[usize::try_from(id.index()).unwrap()];
            match &mut program.operations[operation] {
                vizier_rules::Operation::ConstBool { value, .. } => *value = !*value,
                vizier_rules::Operation::ConstInt { value, .. } => *value = 1,
                _ => unreachable!(),
            }
            assert!(
                !crate::RulesTextRenderer::new(&changed, crate::ReminderPolicy::None)
                    .render_card(changed.cards[0].id)
                    .is_complete()
            );
        }
    }
}
