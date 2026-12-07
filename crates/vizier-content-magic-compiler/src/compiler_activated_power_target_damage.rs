#[cfg(test)]
pub(crate) mod tests {
    use crate::{
        AbilityAst, EffectPrimitive, EffectRecipient, EffectSpec, NumberExpr, NumberVariable,
        TargetSpecPredicate,
    };

    fn assert_combat_damage_ability(ability: &crate::CompiledAbility) {
        assert_eq!(
            ability.syntax_form,
            "activated.source_power_damage_to_combat_creature"
        );
        assert_eq!(
            ability.mechanic_id,
            "damage.source_power_to_combat_creature"
        );
        let AbilityAst::ActivatedEffects {
            activation,
            targets,
            effects,
            ..
        } = &ability.ast
        else {
            panic!("activated effects");
        };
        assert!(activation.taps_source);
        assert_eq!(targets.len(), 1);
        assert_eq!(
            targets[0].predicate,
            TargetSpecPredicate::AttackingOrBlockingCreature
        );
        assert!(matches!(
            effects.as_slice(),
            [EffectSpec::Primitive(EffectPrimitive::DealDamage {
                amount: NumberExpr::Variable(NumberVariable::Star),
                recipient: EffectRecipient::Target,
                ..
            })]
        ));
    }

    pub(crate) fn compiles_and_renders_the_granted_combat_damage_ability() {
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000998","name":"Generic Combat Ability Aura","layout":"normal","mana_cost":"{3}{W}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nEnchanted creature has \"{T}: This creature deals damage equal to its power to target attacking or blocking creature.\"","keywords":["Enchant"]}"#;
        let ruleset = crate::default_ruleset().expect("ruleset");
        let compiled = crate::compile_json_line(source, &ruleset).expect("Aura compiles");
        let granted = compiled
            .abilities
            .iter()
            .find(|ability| {
                !ability.intrinsic && ability.spec.kind == crate::AbilityKind::Activated
            })
            .expect("granted combat damage ability");
        assert_combat_damage_ability(granted);
        let compiled_abilities = compiled
            .abilities
            .iter()
            .map(|ability| format!("{:#?}", ability.ast))
            .collect::<Vec<_>>();
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
            .expect("linked ruleset");
        let catalog = crate::build_catalog(vec![compiled], &linked).expect("catalog");
        let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        let rendered = report.plain_text(&catalog).expect("rendered rules text");

        assert_eq!(
            rendered,
            "Enchant creature\nEnchanted creature has \"{T}: This creature deals damage equal to its power to target attacking or blocking creature.\"",
            "compiled abilities: {compiled_abilities:#?}"
        );
    }
}
