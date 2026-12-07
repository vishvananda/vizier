use crate::{AbilityAst, StaticPermanentSelector};

pub(crate) fn grant_frenzy(
    selector: StaticPermanentSelector,
    amount: u32,
) -> (AbilityAst, &'static str, &'static str) {
    let trigger = crate::compiler_triggers::unblocked_pump_turn::unblocked_pump(
        crate::NumberExpr::Constant(i64::from(amount)),
        crate::NumberExpr::Constant(0),
        false,
    );
    let (ast, _, mechanic) = crate::compiler_granted_ability::object_set_grant(selector, trigger);
    (ast, "static.grant_frenzy_subtype", mechanic)
}

#[cfg(test)]
pub(crate) mod tests {
    use crate::{AbilityAst, EffectSpec, GrantedKeyword, TriggerEventKind, TriggerSubject};

    fn granted_keyword(
        ability: &crate::CompiledAbility,
        expected: GrantedKeyword,
        creatures_only: bool,
    ) {
        let effects = &ability.spec.effects;
        assert!(
            matches!(effects.as_slice(), [EffectSpec::StaticPowerToughness {
            power: 0,
            toughness: 0,
            selector,
            keyword: Some(keyword),
        }] if selector.permanent_types == (if creatures_only { vec![crate::PermanentType::Creature] } else { Vec::new() })
            && selector.subtypes == ["Sliver"]
            && selector.object_relation == crate::StaticObjectRelation::Any
            && *keyword == expected)
        );
    }

    pub(crate) fn all_sliver_creatures_gain_trample() {
        let compiled = crate::compiler_activated_tests::compile_activation_fixture(
            "All Sliver creatures have trample.",
            "Creature — Sliver",
        );
        granted_keyword(&compiled.abilities[0], GrantedKeyword::Trample, true);
    }

    pub(crate) fn all_slivers_gain_shroud() {
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000009503","name":"Generic Sliver Shroud Lord","layout":"normal","mana_cost":"{W}{U}","type_line":"Creature — Sliver","oracle_text":"All Slivers have shroud. (They can't be the targets of spells or abilities.)","power":"2","toughness":"2","keywords":[],"collector_number":"127"}"#;
        let compiled =
            crate::compile_json_line(source, &crate::default_ruleset().expect("ruleset"))
                .expect("Shroud grant compiles");
        granted_keyword(&compiled.abilities[0], GrantedKeyword::Shroud, false);
        let evidence =
            crate::draft_evidence(std::slice::from_ref(&compiled)).expect("draft evidence");
        let bytes = crate::compile_cardpack_artifact(source, &evidence)
            .expect("Shroud grant artifact compiles");
        let loaded = crate::load_cardpack(&bytes).expect("Shroud grant artifact loads");
        let rendered =
            crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::Standard)
                .render_card(loaded.catalog.cards[0].id)
                .plain_text(&loaded.catalog)
                .expect("Shroud rules text renders");
        assert_eq!(
            rendered,
            "All Slivers have shroud. (They can't be the targets of spells or abilities.)"
        );
    }

    fn assert_frenzy_grant(ast: &AbilityAst) {
        let AbilityAst::StaticGrantAbility {
            condition: None,
            selector,
            granted,
            ..
        } = ast
        else {
            panic!("expected a granted ability");
        };
        assert_eq!(selector.permanent_types, [crate::PermanentType::Creature]);
        assert_eq!(selector.subtypes, ["Sliver"]);
        let AbilityAst::TriggeredEffects {
            trigger,
            duration,
            effects,
            ..
        } = granted.as_ref()
        else {
            panic!("expected a triggered ability");
        };
        assert_eq!(trigger.event, TriggerEventKind::AttackerUnblocked);
        assert_eq!(trigger.subject, TriggerSubject::Source);
        assert_eq!(*duration, Some(crate::EffectDuration::UntilEndOfTurn));
        assert!(matches!(
            effects.as_slice(),
            [EffectSpec::Pump {
                power: crate::NumberExpr::Constant(1),
                toughness: crate::NumberExpr::Constant(0),
                recipient: crate::EffectRecipient::Source,
            }]
        ));
    }

    pub(crate) fn compiles_frenzy_oracle_reminder_as_a_granted_trigger() {
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000009501","name":"Generic Sliver Lord","layout":"normal","mana_cost":"{1}{B}","type_line":"Creature — Sliver","oracle_text":"All Sliver creatures have frenzy 1. (Whenever a Sliver attacks and isn't blocked, it gets +1/+0 until end of turn.)","power":"1","toughness":"1","keywords":[],"collector_number":"85"}"#;
        let compiled =
            crate::compile_json_line(source, &crate::default_ruleset().expect("ruleset"))
                .expect("Frenzy reminder compiles");
        assert_frenzy_grant(&compiled.abilities[0].ast);
        assert!(matches!(
            compiled.abilities.first(),
            Some(crate::CompiledAbility {
                ast: AbilityAst::StaticGrantAbility { .. },
                ..
            })
        ));
        assert!(matches!(
            compiled.abilities.get(1),
            Some(crate::CompiledAbility {
                ast: AbilityAst::TriggeredEffects { .. },
                ..
            })
        ));
        let evidence =
            crate::draft_evidence(std::slice::from_ref(&compiled)).expect("draft evidence");
        let bytes = crate::compile_cardpack_artifact(source, &evidence)
            .expect("Frenzy cardpack artifact compiles");
        let loaded = crate::load_cardpack(&bytes).expect("Frenzy cardpack loads");
        let rendered =
            crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::Standard)
                .render_card(loaded.catalog.cards[0].id)
                .plain_text(&loaded.catalog)
                .expect("Frenzy rules text renders");
        assert!(
            rendered.contains("All Sliver creatures have frenzy 1. (Whenever a Sliver attacks and isn't blocked, it gets +1/+0 until end of turn.)"),
            "{rendered}"
        );
        assert!(!rendered.contains("have \"Whenever"), "{rendered}");
    }
}
