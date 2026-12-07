use crate::{AbilityAst, PermanentType, StaticPermanentSelector};

pub(crate) fn grant_lowered(
    selector: StaticPermanentSelector,
    (granted, granted_syntax, granted_mechanic): (AbilityAst, &'static str, &'static str),
) -> Option<(AbilityAst, &'static str, &'static str)> {
    let syntax = match selector.permanent_types.as_slice() {
        [PermanentType::Creature] => "static.attached_creature_grant_ability",
        [PermanentType::Land] => "static.attached_land_grant_ability",
        [] => "static.attached_permanent_grant_ability",
        _ => return None,
    };
    Some((
        AbilityAst::StaticGrantAbility {
            condition: None,
            selector,
            granted: Box::new(granted),
            granted_syntax,
            granted_mechanic,
            granted_ability_ordinal: 0,
        },
        syntax,
        "continuous.grant_ability",
    ))
}

#[cfg(test)]
pub(crate) mod tests {
    use crate::{AbilityAst, EffectRecipient, PermanentType, StaticObjectRelation};

    pub(crate) fn parses_activated_ability_granted_to_enchanted_creature() {
        let card = crate::compiler_activated_tests::compile_activation_fixture(
            "Enchant creature\nEnchanted creature has \"{1}{W}, {T}: You gain 3 life.\"",
            "Enchantment — Aura",
        );
        let ast = &card
            .abilities
            .iter()
            .find(|ability| matches!(ability.ast, AbilityAst::StaticGrantAbility { .. }))
            .expect("granted activated ability")
            .ast;
        let AbilityAst::StaticGrantAbility {
            selector, granted, ..
        } = ast
        else {
            panic!("static ability grant");
        };
        assert_eq!(selector.permanent_types, [PermanentType::Creature]);
        assert_eq!(
            selector.object_relation,
            StaticObjectRelation::AttachedToSource
        );
        let AbilityAst::ActivatedEffects {
            activation,
            effects,
            ..
        } = granted.as_ref()
        else {
            panic!("activated granted ability");
        };
        assert!(activation.taps_source);
        assert_eq!(effects.len(), 1);
    }

    pub(crate) fn parses_upkeep_discard_trigger_granted_to_enchanted_creature() {
        let source = r#"{"oracle_id":"20b8911e-6701-485c-ac62-2b3cc79ec288","name":"Coral Net","layout":"normal","type_line":"Enchantment — Aura","mana_cost":"{U}","oracle_text":"Enchant green or white creature\nEnchanted creature has \"At the beginning of your upkeep, sacrifice this creature unless you discard a card.\"","keywords":["Enchant"]}"#;
        let card = crate::compile_oracle_fixture(source, &crate::default_ruleset().unwrap())
            .expect("Coral Net");
        let ast = card
            .abilities
            .iter()
            .find_map(|ability| {
                matches!(ability.ast, AbilityAst::StaticGrantAbility { .. }).then_some(&ability.ast)
            })
            .expect("granted upkeep trigger");
        let AbilityAst::StaticGrantAbility {
            selector, granted, ..
        } = ast
        else {
            panic!("static granted ability");
        };
        assert_eq!(selector.permanent_types, [PermanentType::Creature]);
        let AbilityAst::TriggeredEffects {
            trigger, effects, ..
        } = granted.as_ref()
        else {
            panic!("granted triggered ability");
        };
        assert_eq!(trigger.step, Some(crate::TriggerStep::Upkeep));
        assert_eq!(
            effects.as_slice(),
            [crate::EffectSpec::MoveSourceToOwnerGraveyardAsSacrifice]
        );
    }
    pub(crate) fn enchanted_artifact_or_land_grants_the_typed_target_player_activation() {
        let card = crate::compiler_activated_tests::compile_activation_fixture(
            "Enchant artifact or land\nEnchanted permanent has \"{T}: Target player adds two mana of any one color. The next spell they cast this turn has cascade.\"",
            "Enchantment — Aura",
        );
        let ast = &card
            .abilities
            .iter()
            .find(|ability| matches!(ability.ast, AbilityAst::StaticGrantAbility { .. }))
            .expect("attached permanent ability")
            .ast;
        let AbilityAst::StaticGrantAbility {
            selector, granted, ..
        } = ast
        else {
            panic!("static grant ability");
        };
        assert!(selector.permanent_types.is_empty());
        assert_eq!(
            selector.object_relation,
            crate::StaticObjectRelation::AttachedToSource
        );
        let AbilityAst::ActivatedEffects {
            targets, effects, ..
        } = granted.as_ref()
        else {
            panic!("granted activated ability");
        };
        assert_eq!(targets[0].predicate, crate::TargetSpecPredicate::Player);
        assert!(matches!(
            effects[1],
            crate::EffectSpec::ScheduledSpellAbility {
                recipient: EffectRecipient::Target,
                ..
            }
        ));
    }
}
