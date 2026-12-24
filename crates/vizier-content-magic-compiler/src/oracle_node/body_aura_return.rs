use oracle_ir_grammar::model::ir;

/// Collect one fact per instruction; branch scopes retain their own facts.
pub(in super::super) fn aura_return_facts(
    body: &ir::Program,
) -> Option<Vec<super::super::bindings::AuraReturnFact>> {
    body.instructions
        .iter()
        .map(|instruction| {
            if let ir::Instruction::Effect { operation, result } = instruction {
                super::super::operation::aura_return_fact(operation, result.0)
            } else {
                super::super::flow::aura_return_fact(instruction)
            }
        })
        .collect()
}

/// Validate the deployed procedure's receipt slots after each node is lowered.
pub(in super::super) fn aura_return_damage(body: &ir::Program) -> Option<i64> {
    aura_return_fact_damage(&aura_return_facts(body)?)
}

fn aura_return_fact_damage(facts: &[super::super::bindings::AuraReturnFact]) -> Option<i64> {
    use super::super::bindings::AuraReturnFact as F;
    let [
        F::Choose(choice),
        F::SelectedBranch {
            selected,
            then,
            otherwise,
        },
    ] = facts
    else {
        return None;
    };
    let [F::MoveAttached { selected: host, .. }] = then.as_slice() else {
        return None;
    };
    let [
        F::MoveNonAura(arrival),
        F::NoteController(noted),
        F::Change { result, damage },
    ] = otherwise.as_slice()
    else {
        return None;
    };
    (choice == selected && choice == host && arrival == noted && arrival == result)
        .then_some(*damage)
}

#[cfg(test)]
mod aura_return_fact_tests {
    use super::super::super::CompilePath;
    use oracle_ir_grammar::model::ir;

    #[test]
    fn aura_return_choice_checks_chooser_candidates_and_receipt() {
        let mut value = serde_json::json!({"kind":"ChooseObjects","args":{
            "player":{"kind":"ControllerOf","args":{"kind":"EventSubject"}},
            "objects":{"kind":"Zone","args":{"kind":"Permanent","scope":{"Shared":"Battlefield"},"filter":{"kind":"AllOf","args":[
                {"kind":"CardType","args":"Creature"},
                {"kind":"CouldBeEnchantedBy","args":{"kind":"AuraAfterEnchantedLeft","args":{"aura":{"kind":"Source"},"host":{"kind":"EventSubject"}}}}
            ]}}},
            "count":{"AsManyAsCan":{"kind":"Constant","args":1}},"constraints":[]
        }});
        let parse = |value: &serde_json::Value| {
            serde_json::from_value::<ir::Operation>(value.clone()).unwrap()
        };
        assert_eq!(
            super::super::super::operation::aura_return_fact(&parse(&value), 7),
            Some(super::super::super::bindings::AuraReturnFact::Choose(7))
        );
        value["args"]["player"] = serde_json::json!({"kind":"AbilityController"});
        assert!(super::super::super::operation::aura_return_fact(&parse(&value), 7).is_none());
        value["args"]["player"] =
            serde_json::json!({"kind":"ControllerOf","args":{"kind":"EventSubject"}});
        value["args"]["objects"]["args"]["filter"]["args"][1]["args"]["args"]["host"] =
            serde_json::json!({"kind":"Source"});
        assert!(super::super::super::operation::aura_return_fact(&parse(&value), 7).is_none());
    }

    #[test]
    fn aura_return_facts_require_matching_receipts() {
        use super::super::super::bindings::AuraReturnFact as F;
        let facts = |selected, noted, changed| {
            vec![
                F::Choose(3),
                F::SelectedBranch {
                    selected,
                    then: vec![F::MoveAttached {
                        result: 9,
                        selected: 3,
                    }],
                    otherwise: vec![
                        F::MoveNonAura(4),
                        F::NoteController(noted),
                        F::Change {
                            result: changed,
                            damage: 1,
                        },
                    ],
                },
            ]
        };
        assert_eq!(super::aura_return_fact_damage(&facts(3, 4, 4)), Some(1));
        assert_eq!(super::aura_return_fact_damage(&facts(2, 4, 4)), None);
        assert_eq!(super::aura_return_fact_damage(&facts(3, 5, 4)), None);
        assert_eq!(super::aura_return_fact_damage(&facts(3, 4, 5)), None);
    }

    #[test]
    fn takklemaggot_node_return_program_and_companion() {
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let rules = crate::default_ruleset().unwrap();
        let source: crate::CardSource = serde_json::from_value(serde_json::json!({
            "oracle_id":"31d01633-86f8-4a3f-9c28-f6968e056ba3", "name":"Takklemaggot",
            "layout":"normal", "mana_cost":"{2}{B}{B}", "type_line":"Enchantment — Aura",
            "keywords":["Enchant"],
            "oracle_text": concat!("Enchant creature\n", "At the beginning of the upkeep of enchanted creature's controller, put a -0/-1 counter on that creature.\n", "When enchanted creature dies, that creature's controller chooses a creature that this card could enchant. If the player does, return this card to the battlefield under your control attached to that creature. If they don't, return this card to the battlefield under your control as a non-Aura enchantment. It loses \"enchant creature\" and gains \"At the beginning of that player's upkeep, this enchantment deals 1 damage to that player.\"")
        })).unwrap();
        let (path, card) = compiler.compile_with_path(&source, &rules);
        assert_eq!(
            path,
            CompilePath::Node,
            "{:?}",
            compiler.audit_nodes(&source)
        );
        let card = card.unwrap();
        let compiled_death = card
            .abilities
            .iter()
            .find(|ability| {
                vizier_content_magic::aura_reincarnation::decode(&ability.program).is_some()
            })
            .unwrap();
        let compiled_ordinal =
            vizier_content_magic::aura_reincarnation::decode(&compiled_death.program).unwrap();
        assert!(
            card.abilities
                .iter()
                .any(|ability| ability.ordinal == compiled_ordinal && !ability.intrinsic)
        );
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
        let death = catalog
            .abilities
            .iter()
            .find(|ability| {
                ability.trigger.as_ref().is_some_and(|trigger| {
                    trigger.event == crate::TriggerEventKind::ZoneChange
                        && trigger.subject == crate::TriggerSubject::AttachedObject
                })
            })
            .unwrap();
        assert_eq!(
            death.trigger.as_ref().unwrap().captures,
            [crate::TriggerCapture::ZoneChangePredecessor]
        );
        let program = catalog.program(death.programs.resolution.unwrap()).unwrap();
        let ordinal = vizier_content_magic::aura_reincarnation::decode(program).unwrap();
        let granted = catalog
            .ability(catalog.ability_on_owner(death.owner, ordinal).unwrap())
            .unwrap();
        let trigger = granted.trigger.as_ref().unwrap();
        assert_eq!(
            trigger.controller_scope,
            crate::TriggerControllerScope::ChosenPlayer
        );
        assert_eq!(trigger.step, Some(crate::TriggerStep::Upkeep));
        assert_eq!(
            catalog
                .program(granted.programs.resolution.unwrap())
                .unwrap(),
            &crate::compiler_effects::player_effect_trigger(
                1,
                false,
                vizier_rules::ProposalKind::Damage
            )
        );
        let mut invalid = catalog.clone();
        let aura = invalid
            .abilities
            .iter_mut()
            .find(|ability| ability.traits.contains(&crate::AbilityTrait::AuraSpell))
            .unwrap();
        aura.targets[0].predicate = crate::TargetPredicate::Player;
        assert!(vizier_content_magic::validate_catalog(&invalid, &linked).is_err());
        let mut invalid = catalog.clone();
        let companion = invalid
            .abilities
            .iter_mut()
            .find(|ability| ability.ordinal == ordinal)
            .unwrap();
        companion.trigger.as_mut().unwrap().controller_scope = crate::TriggerControllerScope::Any;
        assert!(vizier_content_magic::validate_catalog(&invalid, &linked).is_err());
    }
}
