//! Tests of casting mechanics and casting rules.

use crate::CardSource;
use crate::gather::Gather as _;

fn source(type_line: &str, text: &str, keywords: &[&str]) -> CardSource {
    serde_json::from_value(serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000c001",
        "name": "Casting Probe",
        "layout": "normal",
        "mana_cost": "{2}",
        "type_line": type_line,
        "oracle_text": text,
        "power": "2",
        "toughness": "2",
        "keywords": keywords,
    }))
    .expect("card source")
}

#[test]
fn affinity_qualities_render_from_the_linked_catalog() {
    let ruleset = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    for text in [
        "Affinity for artifacts",
        "Affinity for creatures",
        "Affinity for tokens",
        "Affinity for Forests",
        "Affinity for Gates",
        "Affinity for Towns",
        "Affinity for Slivers",
        "Affinity for Equipment",
    ] {
        let source = source("Artifact Creature — Golem", text, &["Affinity"]);
        let (path, node) = compiler.compile_with_path(&source, &ruleset);
        let node = node.unwrap_or_else(|e| panic!("{text}: {e:?}"));
        assert_eq!(path, super::CompilePath::Node, "{text}");
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&node)).unwrap();
        let catalog = crate::build_catalog(vec![node], &linked).unwrap();
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id)
            .plain_text(&catalog)
            .unwrap();
        assert_eq!(rendered, text);
    }
}

#[test]
fn affinity_does_not_erase_extra_quality_constraints() {
    // The extra quality stays in the count, not in a permanent type.
    let audits = super::tests::audit("Creature — Kraken", "Affinity for snow lands");
    assert!(audits.iter().all(|a| a.refusals.is_empty()), "{audits:?}");
}

#[test]
fn printed_affinity_foretell_and_split_second_cards_take_the_node_path() {
    let inputs = [
        serde_json::json!({"oracle_id":"06df923f-916e-49f4-960a-7b3fb108c704","name":"Into Thin Air","layout":"normal","mana_cost":"{5}{U}","type_line":"Instant","oracle_text":"Affinity for artifacts (This spell costs {1} less to cast for each artifact you control.)\nReturn target artifact to its owner's hand.","keywords":["Affinity"]}),
        serde_json::json!({"oracle_id":"17df0fda-d726-4c9d-bf44-6f2e3a347117","name":"Angelic Observer","layout":"normal","mana_cost":"{5}{W}","type_line":"Creature — Angel Advisor","power":"3","toughness":"3","oracle_text":"Affinity for Citizens (This spell costs {1} less to cast for each Citizen you control.)\nFlying","keywords":["Flying","Affinity"]}),
        serde_json::json!({"oracle_id":"38ece0fa-2c94-4eae-b6ab-74b783862f3e","name":"Doomskar","layout":"normal","mana_cost":"{3}{W}{W}","type_line":"Sorcery","oracle_text":"Destroy all creatures.\nForetell {1}{W}{W} (During your turn, you may pay {2} and exile this card from your hand face down. Cast it on a later turn for its foretell cost.)","keywords":["Foretell"]}),
        serde_json::json!({"oracle_id":"61e3709e-7ecd-4a59-bca1-019d16795740","name":"Travel the Overworld","layout":"normal","mana_cost":"{5}{U}{U}","type_line":"Sorcery","oracle_text":"Affinity for Towns (This spell costs {1} less to cast for each Town you control.)\nDraw four cards.","keywords":["Affinity"]}),
        serde_json::json!({"oracle_id":"3e39224c-72ce-4ecc-aa17-12c071ea1f3e","name":"Krosan Grip","layout":"normal","mana_cost":"{2}{G}","type_line":"Instant","oracle_text":"Split second (As long as this spell is on the stack, players can't cast spells or activate abilities that aren't mana abilities.)\nDestroy target artifact or enchantment.","keywords":["Split second"]}),
    ];
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let ruleset = crate::default_ruleset().unwrap();
    for value in inputs {
        let source: CardSource = serde_json::from_value(value).unwrap();
        let (path, result) = compiler.compile_with_path(&source, &ruleset);
        assert_eq!(path, super::CompilePath::Node, "{}", source.name);
        let card = result.unwrap();
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).unwrap();
        crate::build_catalog(vec![card], &linked).unwrap();
    }
}

#[test]
fn fixed_energy_additional_cast_cost_uses_the_shared_typed_cost() {
    let text = "As an additional cost to cast this spell, pay {E}{E}.\nDraw a card.";
    let source = super::tests::probe_source("Sorcery", text);
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let ruleset = crate::default_ruleset().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &ruleset);
    assert_eq!(
        path,
        super::CompilePath::Node,
        "{:?}",
        super::tests::audit("Sorcery", text)
    );
    let card = result.unwrap();
    let spell = card
        .abilities
        .iter()
        .find(|ability| matches!(&ability.ast, crate::AbilityAst::SpellEffects(_)))
        .unwrap();
    assert_eq!(
        spell.spec.additional_costs.as_slice(),
        &[crate::AdditionalCostSpec::Extension(
            crate::AdditionalCostExtension::PayPlayerCounters {
                counter: crate::CounterKind::Energy,
                count: 2
            }
        )]
    );
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert_eq!(rendered.plain_text(&catalog).unwrap(), text);
}

#[test]
fn energy_casting_cost_refuses_unrepresented_elections_and_alternatives() {
    use oracle_ir_grammar::model::ir::{
        Ability, CastingRule, Cost, CostPart, CostRepetition, Expr,
    };
    let energy = || Cost {
        parts: vec![CostPart::Energy(Expr::Constant(2))],
    };
    let announced = || Cost {
        parts: vec![CostPart::Energy(Expr::AnnouncedX)],
    };
    let lowers = |rule: CastingRule| {
        let ability = Ability::Casting(rule.clone());
        let mut lowering = super::context::Lowering::default();
        let lowered = super::casting::lower(&mut lowering, &ability, &rule).is_ok();
        assert_eq!(lowered, lowering.into_refusals().is_empty(), "{rule:?}");
        lowered
    };
    // A fixed amount of energy is an alternative cost like any other part
    // (rules 107.14 and 118.9).
    assert!(lowers(CastingRule::AlternativeCost(energy())));
    // So is one that the caster may pay (rule 601.2b).
    assert!(lowers(CastingRule::AdditionalCost {
        cost: energy(),
        optional: true,
        repetition: CostRepetition::Once,
    }));
    // The caster announces the X of an alternative cost, and the counters of
    // the caster bound it (rules 107.14 and 601.2b).
    assert!(lowers(CastingRule::AlternativeCost(announced())));
    for rule in [
        CastingRule::AlternativeCostWithFlash(energy()),
        CastingRule::AdditionalCost {
            cost: energy(),
            optional: false,
            repetition: CostRepetition::TargetsBeyond(1),
        },
        CastingRule::AdditionalCost {
            cost: announced(),
            optional: false,
            repetition: CostRepetition::Once,
        },
    ] {
        assert!(!lowers(rule));
    }
}

#[test]
fn paid_creature_input_keeps_the_casting_line_and_uses_its_original_power() {
    use vizier_rules::{Operation, QueryKind, ValueType};
    let text = "As an additional cost to cast this spell, sacrifice a creature.\nDraw cards equal to the sacrificed creature's power.";
    let source = super::tests::probe_source("Sorcery", text);
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let ruleset = crate::default_ruleset().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &ruleset);
    assert_eq!(path, super::CompilePath::Node);
    let card = result.unwrap();
    let [ability] = card.abilities.as_slice() else {
        panic!("one assembled spell")
    };
    assert!(matches!(ability.spec.additional_costs.as_slice(),
        [crate::AdditionalCostSpec::Sacrifice(crate::TargetSpecPredicate::PermanentTypes(types))]
            if types == &[crate::PermanentType::Creature]));
    let [_, paid] = ability.program.parameters.as_slice() else {
        panic!("{:?}", ability.program)
    };
    assert_eq!(paid.value_type, ValueType::Object);
    assert!(ability.program.operations.iter().any(|op| matches!(op,
        Operation::Query { kind: QueryKind::ObjectPower, inputs, .. } if inputs == &[*paid])));
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert_eq!(rendered.plain_text(&catalog).unwrap(), text);
}

#[test]
fn paid_spell_does_not_charge_the_land_on_the_reverse_face() {
    let source = include_str!("../../../../fixtures/cards/sets/ZNR/candidates.jsonl")
        .lines()
        .find(|line| line.contains("f8410804-632b-4f18-9a73-6dccc7e4582d"))
        .expect("Kazuul's Fury");
    let ruleset = crate::default_ruleset().unwrap();
    let card = crate::compile_oracle_fixture(source, &ruleset).unwrap();
    assert!(
        card.abilities
            .iter()
            .all(crate::catalog_builder::display::is_node_lowered)
    );
    let mut paid = card
        .abilities
        .iter()
        .filter(|a| !a.spec.additional_costs.is_empty());
    let spell = paid.next().expect("front casting cost");
    assert_eq!(spell.spec.kind, crate::AbilityKind::Spell);
    assert!(paid.next().is_none());
}

#[test]
fn paid_damage_before_a_draw_uses_the_resumable_damage_prefix() {
    use vizier_content_magic::paid_creature_damage_draw;
    let source = super::tests::probe_source(
        "Instant",
        "As an additional cost to cast this spell, sacrifice a creature.\nNode Probe deals damage equal to the sacrificed creature's power to any target. Draw a card.",
    );
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let ruleset = crate::default_ruleset().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &ruleset);
    assert_eq!(path, super::CompilePath::Node);
    let card = result.unwrap();
    let program = &card.abilities[0].program;
    assert_eq!(program, &paid_creature_damage_draw::program(1));
    let (paid, cards) = paid_creature_damage_draw::decode(program).unwrap();
    assert_eq!(cards, 1);
    assert_eq!(paid.value_type, vizier_rules::ValueType::Object);
    let mut wrong_source = program.clone();
    wrong_source.parameters.swap(0, 1);
    assert!(paid_creature_damage_draw::decode(&wrong_source).is_none());
}

#[test]
fn alternative_mana_costs_bind_the_printed_face_without_bridge_effects() {
    use super::CompilePath;
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    for (keyword, text) in [
        ("Sneak", "Sneak {U}\nDraw a card."),
        ("Freerunning", "Freerunning {1}{U}\nDraw a card."),
        ("Mayhem", "Draw a card.\nMayhem {U}"),
        ("Prowl", "Prowl {U}\nDraw a card."),
        ("Harmonize", "Draw a card.\nHarmonize {5}{U}"),
        ("Spectacle", "Spectacle {U}\nDraw a card."),
        (
            "Escape",
            "Draw a card.\nEscape—{2}{U}, Exile five other cards from your graveyard.",
        ),
    ] {
        let card = source("Sorcery", text, &[keyword]);
        let (path, actual) = compiler.compile_with_path(&card, &rules);
        assert_eq!(path, CompilePath::Node, "{keyword}");
        let actual = actual.unwrap();
        assert_eq!(actual.abilities.len(), 1);
        assert!(actual.abilities[0].spec.effects.is_empty());
    }
}

#[test]
fn additional_costs_keep_mana_targets_and_permanent_payments() {
    use crate::{
        AdditionalCostExtension as Ext, AdditionalCostSpec as Cost, NumberExpr, PermanentType,
        TargetSpecPredicate as Predicate,
    };
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    for (kind, text, expected) in [
        (
            "Instant",
            "As an additional cost to cast this spell, sacrifice a creature or enchantment or pay {2}.\nCasting Probe deals 5 damage to target creature. If that creature would die this turn, exile it instead.",
            Cost::Extension(Ext::SacrificePermanentOrPay {
                predicate: Predicate::PermanentTypes(vec![
                    PermanentType::Creature,
                    PermanentType::Enchantment,
                ]),
                amount: 2,
            }),
        ),
        (
            "Sorcery",
            "As an additional cost to cast this spell, sacrifice a creature or pay {3}{B}.\nExile target creature or planeswalker.",
            Cost::Extension(Ext::SacrificePermanentOrPayMana {
                predicate: Predicate::PermanentTypes(vec![PermanentType::Creature]),
                mana: crate::ManaCostExpr {
                    symbols: vec![
                        crate::ManaSymbol::Generic(3),
                        crate::ManaSymbol::Kind(crate::ManaKind::Black),
                    ],
                },
            }),
        ),
        (
            "Sorcery",
            "As an additional cost to cast this spell, sacrifice an artifact or creature or pay {4}.\nDestroy target creature.",
            Cost::Extension(Ext::SacrificePermanentOrPay {
                predicate: Predicate::PermanentTypes(vec![
                    PermanentType::Artifact,
                    PermanentType::Creature,
                ]),
                amount: 4,
            }),
        ),
        (
            "Sorcery",
            "As an additional cost to cast this spell, exile a creature you control.\nExile target creature or planeswalker.",
            Cost::Exile(Predicate::SourceControllerPermanentTypes(vec![
                PermanentType::Creature,
            ])),
        ),
        (
            "Instant",
            "As an additional cost to cast this spell, pay 3 life.\nCounter target creature spell.",
            Cost::PayLife(NumberExpr::Constant(3)),
        ),
    ] {
        let input = source(kind, text, &[]);
        let (path, result) = compiler.compile_with_path(&input, &rules);
        assert_eq!(path, super::CompilePath::Node, "{text}: {result:?}");
        let card = result.unwrap();
        let spell = &card.abilities[0];
        assert_eq!(spell.spec.additional_costs, [expected], "{text}");
        assert_eq!(spell.spec.targets.len(), 1, "{text}");
        assert!(!spell.program.operations.is_empty(), "{text}");
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{text}: {:?}", rendered.errors);
        assert_eq!(rendered.plain_text(&catalog).unwrap(), text);
    }
}

#[test]
fn additional_return_on_a_permanent_retains_the_owner_destination() {
    let text = "As an additional cost to cast this spell, return a permanent you control to its owner's hand.\nFlying";
    let input = source("Enchantment Creature — Nightmare", text, &["Flying"]);
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = compiler.compile_with_path(&input, &rules);
    assert_eq!(path, super::CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    assert!(card.abilities.iter().any(|ability| matches!(
        ability.spec.additional_costs.as_slice(),
        [crate::AdditionalCostSpec::Extension(
            crate::AdditionalCostExtension::ReturnPermanentsToHand {
                predicate: crate::TargetSpecPredicate::Permanent,
                count: crate::NumberExpr::Constant(1)
            }
        )]
    )));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert_eq!(rendered.plain_text(&catalog).unwrap(), text);
}

#[test]
fn additional_cost_choices_refuse_lost_quantity_and_mana_symbols() {
    use oracle_ir_grammar::model::{ir, mtg_types::CardType};
    let sacrifice = |count| ir::Cost {
        parts: vec![ir::CostPart::Sacrifice {
            choose: Some(ir::Count::Exactly(ir::Expr::Constant(count))),
            objects: ir::ObjectSet::Zone {
                scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                kind: ir::ObjectKind::Permanent,
                filter: ir::ObjectFilter::CardType(CardType::Creature),
            },
        }],
    };
    for (count, symbols) in [
        (2, vec![ir::ManaSymbol::Generic(3)]),
        (1, vec![ir::ManaSymbol::X]),
        (1, vec![]),
    ] {
        let rule = ir::CastingRule::AdditionalCost {
            cost: ir::Cost {
                parts: vec![ir::CostPart::Choice(vec![
                    sacrifice(count),
                    ir::Cost {
                        parts: vec![ir::CostPart::Mana(symbols)],
                    },
                ])],
            },
            optional: false,
            repetition: ir::CostRepetition::Once,
        };
        let ability = ir::Ability::Casting(rule.clone());
        let mut lowering = super::context::Lowering::default();
        assert!(super::casting::lower(&mut lowering, &ability, &rule).is_err());
        assert!(!lowering.into_refusals().is_empty());
    }
}

#[test]
fn additional_return_checks_quantity_controller_and_destination() {
    use oracle_ir_grammar::model::ir;
    let controller =
        ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(ir::PlayerRef::AbilityController));
    let selection = |count, filter| ir::CostObjectSelection {
        choose: Some(ir::Count::Exactly(ir::Expr::Constant(count))),
        objects: ir::ObjectSet::Zone {
            scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
            kind: ir::ObjectKind::Permanent,
            filter,
        },
    };
    let destination = ir::MovementDestination::OwnersHand(ir::CardArrival::default());
    let part = |selections| ir::CostPart::Move {
        selections,
        destination: destination.clone(),
    };
    let two = part(vec![selection(2, controller.clone())]);
    let ir::CostPart::Move {
        selections,
        destination,
    } = &two
    else {
        unreachable!()
    };
    let mut lowering = super::context::Lowering::default();
    assert_eq!(
        super::cost::casting_move(&mut lowering, &two, selections, destination).unwrap(),
        crate::AdditionalCostSpec::Extension(
            crate::AdditionalCostExtension::ReturnPermanentsToHand {
                predicate: crate::TargetSpecPredicate::Permanent,
                count: crate::NumberExpr::Constant(2),
            }
        )
    );
    for invalid in [
        part(vec![selection(0, controller)]),
        part(vec![selection(1, ir::ObjectFilter::Any)]),
    ] {
        let ir::CostPart::Move {
            selections,
            destination,
        } = &invalid
        else {
            unreachable!()
        };
        let mut lowering = super::context::Lowering::default();
        assert!(
            super::cost::casting_move(&mut lowering, &invalid, selections, destination).is_err()
        );
    }
}

#[test]
fn additional_sacrifice_or_mana_preserves_announced_target_program() {
    let text = "As an additional cost to cast this spell, sacrifice a creature or pay {3}{B}.\nExile target creature or planeswalker.";
    let input = source("Sorcery", text, &[]);
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, node) = compiler.compile_with_path(&input, &rules);
    assert_eq!(path, super::CompilePath::Node);
    let node = node.unwrap();
    let plain = source("Sorcery", "Exile target creature or planeswalker.", &[]);
    let (path, plain) = compiler.compile_with_path(&plain, &rules);
    assert_eq!(path, super::CompilePath::Node);
    assert_eq!(
        node.abilities[0].program,
        plain.unwrap().abilities[0].program
    );
}

#[test]
fn additional_hand_exile_refuses_permanent_payment_slot() {
    use oracle_ir_grammar::model::ir;
    let part = ir::CostPart::Move {
        selections: vec![ir::CostObjectSelection {
            choose: Some(ir::Count::Exactly(ir::Expr::Constant(1))),
            objects: ir::ObjectSet::Zone {
                scope: ir::ZoneScope::Players {
                    zone: ir::EventZone::Hand,
                    players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                },
                kind: ir::ObjectKind::Card,
                filter: ir::ObjectFilter::Any,
            },
        }],
        destination: ir::MovementDestination::Exile {
            visibility: ir::ExileVisibility::FaceUp,
            arrival: ir::ExileArrival::default(),
        },
    };
    let ir::CostPart::Move {
        selections,
        destination,
    } = &part
    else {
        unreachable!()
    };
    let mut lowering = super::context::Lowering::default();
    assert!(super::cost::casting_move(&mut lowering, &part, selections, destination).is_err());
    assert!(!lowering.into_refusals().is_empty());
}

#[test]
fn flashback_retains_the_mandatory_discard_and_alternative_mana() {
    use super::CompilePath;
    let input = source(
        "Instant",
        "As an additional cost to cast this spell, discard a card.\nDraw two cards.\nFlashback {3}{R}",
        &["Flashback"],
    );
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = compiler.compile_with_path(&input, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    assert!(card.card.faces[0].flashback_cost.is_some());
    let spell = card
        .abilities
        .iter()
        .find(|ability| matches!(ability.ast, crate::AbilityAst::SpellEffects(_)))
        .unwrap();
    assert_eq!(
        spell.spec.additional_costs,
        [crate::AdditionalCostSpec::Extension(
            crate::AdditionalCostExtension::DiscardChosenCard
        )]
    );
    assert!(!spell.program.operations.is_empty());
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    crate::build_catalog(vec![card], &linked).unwrap();
}

#[test]
fn permanent_sacrifice_cost_keeps_its_typed_payment() {
    use super::CompilePath;
    let input = source(
        "Artifact",
        "As an additional cost to cast this spell, sacrifice an artifact or creature.\nWard {2}",
        &["Ward"],
    );
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = compiler.compile_with_path(&input, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    assert!(card.abilities.iter().any(
        |ability| matches!(ability.spec.additional_costs.as_slice(),
        [crate::AdditionalCostSpec::Sacrifice(crate::TargetSpecPredicate::PermanentTypes(types))]
            if types == &[crate::PermanentType::Artifact, crate::PermanentType::Creature])
    ));
}

#[test]
fn flashback_with_more_than_one_mandatory_cost_line_refuses_assembly() {
    let input = source(
        "Instant",
        "As an additional cost to cast this spell, discard a card.\nAs an additional cost to cast this spell, pay 1 life.\nDraw two cards.\nFlashback {3}{R}",
        &["Flashback"],
    );
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    assert!(compiler.compile(&input, &rules).is_err());
}

#[test]
fn buyback_and_storm_keep_distinct_program_and_face_cost() {
    use super::CompilePath;
    let input = source(
        "Sorcery",
        "Buyback {2}\nCreatures you control get +1/+0 until end of turn.\nStorm",
        &["Buyback", "Storm"],
    );
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = compiler.compile_with_path(&input, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    assert!(card.card.faces[0].buyback.is_some());
    assert!(
        card.abilities
            .iter()
            .any(|ability| ability.mechanic_id == "keyword.storm")
    );
    assert!(card.abilities.iter().any(|ability| matches!(
        ability.ast,
        crate::AbilityAst::SpellEffects(_)
    ) && !ability.program.operations.is_empty()));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    crate::build_catalog(vec![card], &linked).unwrap();
}

#[test]
fn reinforce_and_scavenge_keep_separate_activation_zones() {
    use super::CompilePath;
    let input = source(
        "Creature — Beast",
        "Trample\nReinforce 2—{1}{G}\nScavenge {5}{G}{G}",
        &["Trample", "Reinforce", "Scavenge"],
    );
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = compiler.compile_with_path(&input, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    assert!(
        card.abilities
            .iter()
            .any(|ability| ability.mechanic_id.starts_with("keyword.reinforce"))
    );
    assert!(
        card.abilities
            .iter()
            .any(|ability| ability.mechanic_id.starts_with("keyword.scavenge"))
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    crate::build_catalog(vec![card], &linked).unwrap();
}

#[test]
fn aftermath_sacrifice_is_bound_only_to_its_face() {
    use super::CompilePath;
    let input: CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"00000000-0000-4000-8000-00000000c002", "name":"Start Probe // Finish Probe", "layout":"split", "keywords":["Aftermath"],
        "card_faces":[
            {"name":"Start Probe", "mana_cost":"{1}{W}", "type_line":"Sorcery", "oracle_text":"Create two 1/1 white Warrior creature tokens with vigilance."},
            {"name":"Finish Probe", "mana_cost":"{2}{B}", "type_line":"Sorcery", "oracle_text":"Aftermath\nAs an additional cost to cast this spell, sacrifice a creature.\nDestroy target creature."}
        ]
    })).unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = compiler.compile_with_path(&input, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let paid = card
        .abilities
        .iter()
        .filter(|ability| !ability.spec.additional_costs.is_empty())
        .gather::<Vec<_>>();
    assert_eq!(paid.len(), 1);
    assert_eq!(paid[0].face_index, 1);
    assert!(matches!(
        paid[0].spec.additional_costs.as_slice(),
        [crate::AdditionalCostSpec::Sacrifice(_)]
    ));
    assert_eq!(paid[0].spec.targets.len(), 1);
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    crate::build_catalog(vec![card], &linked).unwrap();
}

#[test]
fn transforming_creature_payment_stays_on_front_face() {
    use super::CompilePath;
    let input: CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"00000000-0000-4000-8000-00000000c003", "name":"Timing Probe // Night Probe", "layout":"transform", "keywords":["Daybound", "Nightbound"],
        "card_faces":[
            {"name":"Timing Probe", "mana_cost":"{2}{G}", "type_line":"Creature — Human Werewolf", "power":"2", "toughness":"3", "oracle_text":"You may cast this spell as though it had flash if you pay {2} more to cast it.\nDaybound"},
            {"name":"Night Probe", "type_line":"Creature — Werewolf", "power":"3", "toughness":"4", "oracle_text":"Nightbound"}
        ]
    })).unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = compiler.compile_with_path(&input, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let paid = card
        .abilities
        .iter()
        .filter(|a| !a.spec.additional_costs.is_empty())
        .gather::<Vec<_>>();
    assert_eq!(paid.len(), 1);
    assert_eq!(paid[0].face_index, 0);
    assert!(matches!(
        paid[0].spec.additional_costs.as_slice(),
        [crate::AdditionalCostSpec::Extension(
            crate::AdditionalCostExtension::Flash(_)
        )]
    ));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    crate::build_catalog(vec![card], &linked).unwrap();
}

#[test]
fn buyback_scry_keeps_face_cost_and_single_spell_program() {
    use super::CompilePath;
    let input: CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"a58adf82-d9e2-4b47-933e-68180f280ba2", "name":"Mystic Speculation",
        "layout":"normal", "mana_cost":"{U}", "type_line":"Sorcery",
        "oracle_text":"Buyback {2}\nScry 3.", "keywords":["Buyback"]
    }))
    .unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = compiler.compile_with_path(&input, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let buyback = card.card.faces[0].buyback.as_ref().unwrap();
    assert_eq!(buyback.mana_cost.symbols, [crate::ManaSymbol::Generic(2)]);
    assert!(buyback.additional_costs.is_empty());
    assert_eq!(card.abilities.len(), 1);
    assert!(card.abilities[0].spec.additional_costs.is_empty());
    let operations = &card.abilities[0].program.operations;
    assert!(
        operations
            .iter()
            .any(|op| matches!(op, vizier_rules::Operation::ConstInt { value: 3, .. }))
    );
    assert!(operations.iter().any(|op| matches!(
        op,
        vizier_rules::Operation::ApplyAction {
            kind: vizier_rules::ActionKind::ReorderRegionTop,
            ..
        }
    )));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    crate::build_catalog(vec![card], &linked).unwrap();
}

#[test]
fn alternate_casting_cost_keeps_nonmana_payments() {
    use super::CompilePath;
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    for (text, keyword) in [
        ("Blitz—{2}{B}{B}, Pay 2 life.", "Blitz"),
        ("Blitz—{2}{R}{R}, Discard a card.", "Blitz"),
        ("Warp—{B}, Pay 2 life.", "Warp"),
    ] {
        let card = source("Creature — Human", text, &[keyword]);
        let (path, result) = compiler.compile_with_path(&card, &rules);
        assert_eq!(path, CompilePath::Node, "{text}: {result:?}");
        let node = result.unwrap();
        let cast = &node.abilities[0];
        assert!(cast.spec.activation.as_ref().unwrap().mana_cost.is_some());
        assert_eq!(cast.spec.additional_costs.len(), 1);
        if text.contains("Discard") {
            assert_eq!(
                cast.spec.additional_costs[0],
                crate::AdditionalCostSpec::Extension(
                    crate::AdditionalCostExtension::DiscardChosenCard
                )
            );
        } else {
            assert_eq!(
                cast.spec.additional_costs[0],
                crate::AdditionalCostSpec::PayLife(crate::NumberExpr::Constant(2))
            );
        }
    }
}

#[test]
fn alternate_casting_cost_refuses_unrepresented_components() {
    use oracle_ir_grammar::model::ir;
    let lower = |mechanic, parts| {
        let ability = ir::Ability::Mechanic {
            mechanic,
            cost: Some(ir::Cost { parts }),
            amount: None,
            filter: None,
        };
        super::lower(0, &ability, std::slice::from_ref(&ability)).is_ok()
    };
    let mana = || ir::CostPart::Mana(vec![ir::ManaSymbol::Generic(1)]);
    assert!(!lower(
        ir::Mechanic::Warp,
        vec![
            mana(),
            ir::CostPart::Discard {
                count: ir::Expr::Constant(1),
                filter: ir::ObjectFilter::Any,
                random: false
            }
        ]
    ));
    assert!(!lower(
        ir::Mechanic::Blitz,
        vec![mana(), ir::CostPart::Life(ir::Expr::Constant(0))]
    ));
    assert!(!lower(
        ir::Mechanic::Blitz,
        vec![
            mana(),
            ir::CostPart::Life(ir::Expr::Constant(2)),
            ir::CostPart::Life(ir::Expr::Constant(1))
        ]
    ));
}

#[test]
fn graveyard_alternative_permissions_bind_the_named_cost() {
    use super::CompilePath;
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    for (text, keyword, mechanic) in [
        (
            "Blitz—{2}{B}{B}, Pay 2 life.\nYou may cast this card from your graveyard using its blitz ability.",
            "Blitz",
            "blitz",
        ),
        (
            "Blitz—{2}{R}{R}, Discard a card.\nYou may cast this card from your graveyard using its blitz ability.",
            "Blitz",
            "blitz",
        ),
        (
            "You may cast this card from your graveyard using its warp ability.\nWarp—{B}, Pay 2 life.",
            "Warp",
            "warp",
        ),
    ] {
        let card = source("Creature — Human", text, &[keyword]);
        let (path, result) = compiler.compile_with_path(&card, &rules);
        assert_eq!(path, CompilePath::Node, "{text}: {result:?}");
        let node = result.unwrap();
        let actual = node
            .abilities
            .iter()
            .find(|ability| ability.mechanic_id == mechanic && ability.spec.activation.is_some())
            .unwrap();
        assert!(actual.intrinsic);
        assert_eq!(actual.spec.additional_costs.len(), 1);
        assert!(actual.spec.activation.as_ref().unwrap().mana_cost.is_some());
        assert_eq!(
            actual.spec.activation.as_ref().unwrap().active_zones,
            Some(vec![
                crate::AbilityZone::Hand,
                crate::AbilityZone::Graveyard
            ])
        );
    }
}

#[test]
fn graveyard_permission_preserves_an_independent_keyword_and_presented_cost() {
    use super::CompilePath;
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let mut card = source(
        "Creature — Drix Warlock",
        "Haste\nYou may cast this card from your graveyard using its warp ability.\nWarp—{B}, Pay 2 life. (You may cast this card from your hand or graveyard for its warp cost. If you do, exile this creature at the beginning of the next end step, then you may cast it from exile on a later turn.)",
        &["Haste", "Warp"],
    );
    card.oracle_id = "3c307122-bc18-41f1-87d5-ae6b3ca9b8b9".to_owned();
    card.name = "Timeline Culler".to_owned();
    card.mana_cost = Some("{B}{B}".into());
    let (path, result) = compiler.compile_with_path(&card, &rules);
    assert_eq!(path, CompilePath::Node);
    let node = result.unwrap();
    let activation = node
        .abilities
        .iter()
        .find_map(|a| a.spec.activation.as_ref())
        .unwrap();
    assert_eq!(
        activation.active_zones,
        Some(vec![
            crate::AbilityZone::Hand,
            crate::AbilityZone::Graveyard
        ])
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&node)).unwrap();
    let catalog = crate::build_catalog(vec![node], &linked).unwrap();
    let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    assert_eq!(
        report.plain_text(&catalog).unwrap(),
        "Haste\nYou may cast this card from your graveyard using its warp ability.\nWarp—{B}, Pay 2 life."
    );
}

#[test]
fn graveyard_alternative_permission_requires_a_unique_matching_procedure() {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    for text in [
        "You may cast this card from your graveyard using its blitz ability.",
        "Warp {B}\nYou may cast this card from your graveyard using its blitz ability.",
        "Blitz {B}\nBlitz {R}\nYou may cast this card from your graveyard using its blitz ability.",
    ] {
        let card = source("Creature — Human", text, &[]);
        let (_, result) = compiler.compile_with_path(&card, &rules);
        assert!(result.is_err(), "{text}");
    }
}

#[test]
fn aura_additional_sacrifice_binds_to_the_enchant_spell() {
    use super::CompilePath;
    use vizier_rules::{ContributionKind, Operation};
    let card: CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"e4fb97b5-0d4a-4c9a-bd51-42ff723b5854", "name":"Grafted Identity",
        "layout":"normal", "mana_cost":"{2}{U}{U}", "type_line":"Enchantment — Aura", "keywords":["Enchant"],
        "oracle_text":"As an additional cost to cast this spell, sacrifice a creature.\nEnchant creature\nYou control enchanted creature.\nEnchanted creature gets +1/+1."
    })).unwrap();
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = grammar.compile_with_path(&card, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let compiled = result.unwrap();
    let spell = compiled
        .abilities
        .iter()
        .find(|ability| !ability.spec.additional_costs.is_empty())
        .unwrap();
    assert_eq!(spell.spec.targets.len(), 1);
    assert!(matches!(
        spell.spec.additional_costs.as_slice(),
        [crate::AdditionalCostSpec::Sacrifice(_)]
    ));
    for expected in [
        ContributionKind::SetController,
        ContributionKind::ModifyPowerToughness,
    ] {
        assert!(
            compiled
                .abilities
                .iter()
                .any(|ability| ability.program.operations.iter().any(
                    |op| matches!(op, Operation::EmitContribution { kind, .. } if *kind == expected)
                ))
        );
    }
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&compiled)).unwrap();
    let catalog = crate::build_catalog(vec![compiled], &linked).unwrap();
    let aura = catalog
        .abilities
        .iter()
        .find(|ability| {
            ability
                .traits
                .contains(&vizier_content_magic::AbilityTrait::AuraSpell)
        })
        .unwrap();
    assert_eq!(aura.targets.len(), 1);
    assert_eq!(aura.additional_costs.len(), 1);
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    assert_eq!(
        report.plain_text(&catalog).unwrap(),
        card.oracle_text.unwrap()
    );
}

#[test]
fn aura_refuses_multiple_additional_casting_cost_declarations() {
    let input = source(
        "Enchantment — Aura",
        "As an additional cost to cast this spell, sacrifice a creature.\nAs an additional cost to cast this spell, sacrifice an artifact.\nEnchant creature\nEnchanted creature gets +1/+1.",
        &["Enchant"],
    );
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = compiler.compile_with_path(&input, &rules);
    assert!(result.is_err(), "{path:?}");
}

#[test]
fn self_name_battlefield_casting_restriction_is_scoped() {
    use super::casting::no_source_named_permanent;
    use oracle_ir_grammar::model::ir;
    let condition: ir::Condition = serde_json::from_value(serde_json::json!({
        "kind":"Compare", "args":{
            "left":{"kind":"CountObjects","args":{"kind":"Zone","args":{
                "scope":{"Shared":"Battlefield"}, "kind":"Permanent",
                "filter":{"kind":"Name","args":"Tidal Influence"}
            }}},
            "test":{"kind":"Compare","args":{"comparison":"Equal","value":{"kind":"Constant","args":0}}}
        }
    })).unwrap();
    assert!(no_source_named_permanent(
        &condition,
        Some("Tidal Influence")
    ));
    assert!(!no_source_named_permanent(&condition, Some("Another name")));
    assert!(!no_source_named_permanent(&condition, None));
    let mut wrong = serde_json::to_value(&condition).unwrap();
    wrong["args"]["test"]["args"]["value"]["args"] = serde_json::json!(1);
    let wrong: ir::Condition = serde_json::from_value(wrong).unwrap();
    assert!(!no_source_named_permanent(&wrong, Some("Tidal Influence")));
}

#[test]
fn tidal_influence_casting_restriction_compiles_normally() {
    use super::CompilePath;
    let source: CardSource = serde_json::from_str(r#"{"oracle_id":"b1393388-b8b3-4c54-a086-f5e6d9908972","name":"Tidal Influence","layout":"normal","mana_cost":"{2}{U}","type_line":"Enchantment","oracle_text":"Cast this spell only if no permanents named Tidal Influence are on the battlefield.\nThis enchantment enters with a tide counter on it.\nAt the beginning of your upkeep, put a tide counter on this enchantment.\nAs long as there is exactly one tide counter on this enchantment, all blue creatures get -2/-0.\nAs long as there are exactly three tide counters on this enchantment, all blue creatures get +2/+0.\nWhenever there are four or more tide counters on this enchantment, remove all tide counters from it."}"#).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, card) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{card:?}");
    let card = card.unwrap();
    assert!(
        card.card
            .casting_restrictions
            .contains(&crate::CardCastingRestriction::NoPermanentNamedOnBattlefield)
    );
    let rules = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &rules).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &rules).unwrap();
}
