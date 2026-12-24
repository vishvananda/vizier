use super::*;
use crate::{ActivationSourceDisposition, TargetChooser};
use vizier_rules::{Operation, ProposalKind};

fn source(kind: &str, subject: &str, cost: &str, identity: u32) -> String {
    serde_json::json!({
        "oracle_id": format!("00000000-0000-4000-8000-{identity:012}"),
        "name": format!("Generic Damage Source {identity}"),
        "layout": "normal", "mana_cost": "{2}", "type_line": kind,
        "power": if kind == "Creature" { Some("2") } else { None },
        "toughness": if kind == "Creature" { Some("4") } else { None },
        "oracle_text": format!("{cost}: {subject} deals 1 damage to any target and 1 damage to any target of an opponent's choice."),
    }).to_string()
}

#[test]
fn source_sacrificing_opponent_chosen_damage_preserves_contract() {
    let ruleset = default_ruleset().unwrap();
    for (kind, noun, identity) in [("Artifact", "artifact", 880), ("Creature", "creature", 881)] {
        let control = crate::compile_oracle_fixture(
            &source(kind, &format!("This {noun}"), "{T}", identity),
            &ruleset,
        )
        .unwrap();
        for (mana, counter) in [("", false), ("{1}, ", false), ("", true), ("{1}, ", true)] {
            let mut expected = control.abilities[0].spec.clone();
            if counter {
                // The structured authoring API still takes an effect. The
                // printed control supplies the executable program directly.
                expected.effects =
                    vec![EffectSpec::Primitive(crate::EffectPrimitive::DealDamage {
                        kind: (),
                        amount: NumberExpr::Constant(1),
                        recipient: EffectRecipient::Target,
                    })];
            }
            let activation = expected.activation.as_mut().unwrap();
            activation.source_disposition = ActivationSourceDisposition::Sacrifice;
            activation.mana_cost = if mana.is_empty() && counter {
                None
            } else {
                Some(crate::ManaCostExpr {
                    symbols: if mana.is_empty() {
                        vec![]
                    } else {
                        vec![ManaSymbol::Generic(1)]
                    },
                })
            };
            activation.source_counter_cost = counter.then_some(crate::SourceCounterCostSpec {
                counter: crate::CounterKind::PlusOnePlusOne,
                count: 1,
            });

            let cost = format!("{mana}{{T}}, Sacrifice this {noun}");
            let fixture = source(kind, "It", &cost, identity);
            let card = if counter {
                // Exercise synthetic compound costs through the typed authoring entry point.
                let mut source: crate::CardSource = serde_json::from_str(&fixture).unwrap();
                source.oracle_text = None;
                let ast = crate::ability_spec::activated_effects(
                    activation.clone(),
                    expected.targets.clone(),
                    expected.effects.clone(),
                    expected.duration.clone(),
                );
                crate::compile_structured_card(
                    source,
                    &[crate::StructuredAbility {
                        face_index: 0,
                        ordinal: 0,
                        ast,
                    }],
                    &ruleset,
                )
                .unwrap()
            } else {
                crate::compile_oracle_fixture(&fixture, &ruleset).unwrap()
            };
            let ability = &card.abilities[0];
            assert_eq!(ability.spec, expected, "{kind}, {cost}, counter {counter}");
            assert!(ability.spec.activation.as_ref().unwrap().taps_source);
            assert!(ability.spec.additional_costs.is_empty());
            assert_eq!(
                ability.spec.targets,
                vec![
                    TargetSpec {
                        count_binding: crate::TargetCountBinding::Fixed,
                        minimum: 1,
                        maximum: 1,
                        distinct: true,
                        predicate: TargetSpecPredicate::Any,
                        chooser: TargetChooser::AbilityController
                    },
                    TargetSpec {
                        count_binding: crate::TargetCountBinding::Fixed,
                        minimum: 1,
                        maximum: 1,
                        distinct: true,
                        predicate: TargetSpecPredicate::Any,
                        chooser: TargetChooser::OpponentChosenByAbilityController
                    },
                ]
            );
            ruleset.verify(&ability.program).unwrap();
            assert_eq!(ability.program, control.abilities[0].program);
            assert_eq!(
                ability
                    .program
                    .operations
                    .iter()
                    .filter(|op| matches!(
                        op,
                        Operation::ProposeEvent {
                            kind: ProposalKind::Damage,
                            ..
                        }
                    ))
                    .count(),
                2
            );
        }
    }
    let valid = source("Creature", "It", "{T}, Sacrifice this creature", 882);
    let pronoun = crate::compile_oracle_fixture(&valid, &ruleset).unwrap();
    let named_object =
        crate::compile_oracle_fixture(&valid.replace("It deals", "That creature deals"), &ruleset)
            .unwrap();
    assert_eq!(pronoun.abilities[0].spec, named_object.abilities[0].spec);
    assert_eq!(
        pronoun.abilities[0].program,
        named_object.abilities[0].program
    );
    for (from, to) in [
        ("It deals", "Its deals"),
        ("It deals", "This creatureling deals"),
        ("It deals", "It also deals"),
        ("It deals", "Itdeals"),
        ("It deals", "It deals deals"),
        ("choice.", "choice. Draw a card."),
        ("choice.", "choice and draw a card."),
        ("and 1 damage", "and 2 damage"),
        ("1 damage", "0 damage"),
        ("1 damage", "-1 damage"),
    ] {
        assert!(
            crate::compile_oracle_fixture(&valid.replace(from, to), &ruleset).is_err(),
            "{to}"
        );
    }
}

// This helper deliberately renders an artifact's typed catalog, which has no
// Oracle sidecar. Both source adapters and artifact admission verify the IR.
pub(super) fn assert_artifact_text(source: &str, expected: &str) {
    let ruleset = default_ruleset().unwrap();
    let original = crate::compile_oracle_fixture(source, &ruleset).unwrap();
    let evidence = crate::draft_evidence(std::slice::from_ref(&original)).unwrap();
    let bytes = crate::compile_oracle_fixture_artifact(source, &evidence).unwrap();
    let loaded = load_cardpack(&bytes).unwrap();
    assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
    let catalog = &loaded.catalog;
    let rendered = RulesTextRenderer::new(catalog, ReminderPolicy::None)
        .render_card(catalog.cards[0].id)
        .plain_text(catalog)
        .unwrap();
    assert_eq!(rendered, expected);
}

#[test]
fn source_sacrificing_opponent_chosen_damage_round_trips() {
    super::granted_ability::aura_granted_self_references_round_trip();
    exerting_damage_source_preserves_spelling_and_round_trips();
    let granted_source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000000887",
        "name": "Generic Land Damage Aura",
        "layout": "normal",
        "mana_cost": "{R}",
        "type_line": "Enchantment — Aura",
        "oracle_text": "Enchant land\nEnchanted land has \"{T}: This land deals 1 damage to any target.\"",
    })
    .to_string();
    assert_artifact_text(
        &granted_source,
        "Enchant land\nEnchanted land has \"{T}: This land deals 1 damage to any target.\"",
    );
    let mass_damage_source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000000888",
        "name": "Generic Land Mass Damage Aura",
        "layout": "normal",
        "mana_cost": "{B}",
        "type_line": "Enchantment — Aura",
        "oracle_text": "Enchant land\nEnchanted land has \"{T}: This land deals 1 damage to each creature and each player.\"",
    })
    .to_string();
    assert_artifact_text(
        &mass_damage_source,
        "Enchant land\nEnchanted land has \"{T}: This land deals 1 damage to each creature and each player.\"",
    );
    for (kind, noun) in [("Creature", "creature"), ("Artifact", "artifact")] {
        for identity in [883, 884] {
            for subject in [format!("This {noun}"), "It".into()] {
                for mana in ["", "{1}, "] {
                    let cost = format!("{mana}{{T}}, Sacrifice this {noun}");
                    assert_artifact_text(
                        &source(kind, &subject, &cost, identity),
                        &format!(
                            "{cost}: {subject} deals 1 damage to any target and 1 damage to any target of an opponent's choice."
                        ),
                    );
                }
            }
        }
    }
    for (cost, subject) in [
        ("{T}", "This artifact"),
        ("{T}, Remove a +1/+1 counter from this artifact", "It"),
        ("{T}, Exile this artifact", "This artifact"),
    ] {
        assert_artifact_text(
            &source("Artifact", subject, cost, 885),
            &format!(
                "{cost}: {subject} deals 1 damage to any target and 1 damage to any target of an opponent's choice."
            ),
        );
    }
    let aura_text = "Enchant creature you control\nEnchanted creature gets +2/+0.\n{R}, Sacrifice this Aura: This Aura deals 2 damage to any target.";
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000000887",
        "name": "Generic Sacrificed Aura Damager",
        "layout": "normal",
        "mana_cost": "{1}{R}",
        "type_line": "Enchantment — Aura",
        "oracle_text": aura_text,
    })
    .to_string();

    // Node lowering keeps the words the card prints, with the name of the
    // source or the pronoun for it.
    assert_artifact_text(&source, aura_text);
    let pronoun = aura_text.replace(": This Aura deals", ": It deals");
    assert_artifact_text(&source.replace(": This Aura deals", ": It deals"), &pronoun);
}

#[test]
fn singular_damage_trigger_counter_uses_indefinite_article() {
    const TEXT: &str = "Whenever this creature deals damage to a player, that player gets a poison counter. (A player with ten or more poison counters loses the game.)";
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000000886",
        "name": "Generic Poison Source",
        "layout": "normal",
        "mana_cost": "{2}{B}",
        "type_line": "Creature — Scorpion",
        "power": "1",
        "toughness": "1",
        "oracle_text": TEXT,
    })
    .to_string();

    assert_artifact_text(
        &source,
        "Whenever this creature deals damage to a player, that player gets a poison counter.",
    );
}

fn exerting_damage_source_preserves_spelling_and_round_trips() {
    for identity in [890, 891] {
        for target in [
            "any target",
            "target creature",
            "target player or planeswalker",
        ] {
            for subject in ["It", "This creature"] {
                let text = format!(
                    "{{T}}: This creature deals 1 damage to target player or planeswalker.\n\
                     {{T}}, Exert this creature: {subject} deals 1 damage to {target}. \
                     (An exerted creature won't untap during your next untap step.)"
                );
                let source = serde_json::json!({
                    "oracle_id": format!("00000000-0000-4000-8000-{identity:012}"),
                    "name": format!("Generic Exert Damage Source {identity}"),
                    "layout": "normal", "mana_cost": "{2}{R}",
                    "type_line": "Creature", "power": "3", "toughness": "1",
                    "oracle_text": text, "keywords": ["Exert"],
                })
                .to_string();
                let card: crate::CardSource = serde_json::from_str(&source).unwrap();
                let rules = crate::default_ruleset().unwrap();
                let compiler = crate::OracleGrammarCompiler::shared().unwrap();
                let (path, result) = compiler.compile_with_path(&card, &rules);
                assert_eq!(path, crate::oracle_node::CompilePath::Node);
                result.unwrap();
                assert_artifact_text(
                    &source,
                    &format!(
                        "{{T}}: This creature deals 1 damage to target player or planeswalker.\n\
                         {{T}}, Exert this creature: {subject} deals 1 damage to {target}."
                    ),
                );
            }
        }
    }
}
