use vizier_rules::{ActionKind, Operation};

use crate::{
    EffectCondition, EffectSpec, TargetSpecPredicate, compile_oracle_fixture, default_ruleset,
};

pub(crate) fn ice_vexing_arcanix_reaches_typed_card_name_compiler() {
    let source = r#"{"oracle_id":"2fd5b7e5-496c-4f6d-85e0-256afb7544d1","name":"Vexing Arcanix","layout":"normal","mana_cost":"{4}","type_line":"Artifact","oracle_text":"{3}, {T}: Target player chooses a card name, then reveals the top card of their library. If that card has the chosen name, that player puts it into their hand. Otherwise, they put it into their graveyard and this artifact deals 2 damage to them."}"#;
    let compiled = crate::compile_oracle_fixture(source, &default_ruleset().expect("ruleset"))
        .expect("Vexing Arcanix compiles");
    let ability = compiled
        .abilities
        .iter()
        .find(|ability| {
            matches!(
                ability.spec.effects.as_slice(),
                [EffectSpec::ScalarValueChoice(
                    crate::ability_spec::ValueChoiceSpec {
                        domain: vizier_rules::ScalarChoiceKind::CardName,
                        ..
                    }
                )]
            )
        })
        .expect("card-name ability");
    assert!(matches!(
        ability.spec.targets.as_slice(),
        [crate::TargetSpec {
            predicate: TargetSpecPredicate::Player,
            ..
        }]
    ));
    assert!(ability.program.operations.iter().any(|operation| {
        matches!(
            operation,
            Operation::Choose {
                kind: vizier_rules::DecisionKind::NameCard,
                out: vizier_rules::Register {
                    value_type: vizier_rules::ValueType::CardName,
                    ..
                },
                continuation_slot: 0,
                maximum: 1,
                ..
            }
        )
    }));
}

pub(crate) fn ice_chromatic_armor_reaches_typed_counter_and_color_compiler() {
    let source = r#"{"oracle_id":"65b3a40e-1d2b-4b24-996f-c935414ded7d","name":"Chromatic Armor","layout":"normal","mana_cost":"{1}{W}{U}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nAs this Aura enters, choose a color.\nThis Aura enters with a sleight counter on it.\nPrevent all damage that would be dealt to enchanted creature by sources of the last chosen color.\n{X}: Put a sleight counter on this Aura and choose a color. X is the number of sleight counters on this Aura."}"#;
    let compiled = crate::compile_oracle_fixture(source, &default_ruleset().expect("ruleset"))
        .expect("Chromatic Armor compiles");
    assert!(compiled.abilities.iter().any(|ability| {
        matches!(
            ability.spec.effects.as_slice(),
            [EffectSpec::EntersWithCounters {
                counter: crate::CounterKind::Sleight,
                count: crate::EntryCounterAmount::Expression(crate::NumberExpr::Constant(1)),
            }]
        )
    }));
    assert!(compiled.abilities.iter().any(|ability| {
        matches!(
            ability.spec.effects.as_slice(),
            [EffectSpec::StaticDamageInterception {
                source: crate::StaticDamageSource::LastChosenColor,
                ..
            }]
        )
    }));
    let ability = compiled
        .abilities
        .iter()
        .find(|ability| {
            matches!(
                ability.spec.effects.as_slice(),
                [
                    EffectSpec::ChangeSourceCounters {
                        counter: crate::CounterKind::Sleight,
                        ..
                    },
                    EffectSpec::ScalarValueChoice(crate::ability_spec::ValueChoiceSpec {
                        domain: vizier_rules::ScalarChoiceKind::Color,
                        ..
                    }),
                ]
            )
        })
        .expect("sleight color ability");
    assert_eq!(
        ability
            .spec
            .activation
            .as_ref()
            .and_then(|activation| activation.variable_mana_cost_counter),
        Some(crate::CounterKind::Sleight)
    );
    assert!(ability.program.operations.iter().any(|operation| {
        matches!(
            operation,
            Operation::Choose {
                kind: vizier_rules::DecisionKind::Color,
                out: vizier_rules::Register {
                    value_type: vizier_rules::ValueType::Color,
                    ..
                },
                continuation_slot: 0,
                maximum: 1,
                ..
            }
        )
    }));
    let counter = ability
        .program
        .operations
        .iter()
        .position(|operation| {
            matches!(
                operation,
                Operation::ProposeEvent {
                    kind: vizier_rules::ProposalKind::CounterChange,
                    ..
                }
            )
        })
        .expect("counter proposal");
    let choice = ability
        .program
        .operations
        .iter()
        .position(|operation| matches!(operation, Operation::Choose { .. }))
        .expect("choice");
    assert!(
        counter < choice,
        "counter change must commit before the color decision"
    );
}

pub(crate) fn ice_elvish_healer_reaches_typed_conditional_prevention_compiler() {
    let source = r#"{"oracle_id":"ea46835c-9dac-4e1e-8338-ad99136f511a","name":"Elvish Healer","layout":"normal","mana_cost":"{2}{W}","type_line":"Creature — Elf Cleric","oracle_text":"{T}: Prevent the next 1 damage that would be dealt to any target this turn. If it's a green creature, prevent the next 2 damage instead.","power":"1","toughness":"2"}"#;
    let compiled = compile_oracle_fixture(source, &default_ruleset().expect("ruleset"))
        .expect("Elvish Healer compiles");
    let ability = compiled
        .abilities
        .iter()
        .find(|ability| {
            matches!(
                ability.spec.effects.as_slice(),
                [EffectSpec::Conditional {
                    condition: EffectCondition::TargetIsGreenCreature,
                    ..
                }]
            )
        })
        .expect("conditional prevention ability");
    assert!(matches!(
        ability.spec.targets.as_slice(),
        [crate::TargetSpec {
            predicate: TargetSpecPredicate::Any,
            ..
        }]
    ));
    let operations = &ability.program.operations;
    assert!(operations.iter().any(|operation| matches!(
        operation,
        Operation::Query {
            kind: vizier_rules::QueryKind::TargetMatchesCharacteristics,
            ..
        }
    )));
    let Operation::If {
        then_operations,
        else_operations,
        ..
    } = &operations[operations.len() - 2]
    else {
        panic!("conditional prevention branch");
    };
    for (branch, expected) in [(then_operations, 2), (else_operations, 1)] {
        let [
            Operation::ApplyAction {
                kind: ActionKind::CreatePreventionShield,
                inputs,
                ..
            },
        ] = branch.as_slice()
        else {
            panic!("branch creates a standard prevention shield");
        };
        assert_eq!(inputs.len(), 2);
        assert!(operations.iter().any(|operation| matches!(operation,
            Operation::ConstInt { out, value } if *out == inputs[1] && *value == expected)));
    }
    assert!(!operations.iter().any(|operation| matches!(operation,
        Operation::ConstInt { value, .. } if *value < 0)));
}
