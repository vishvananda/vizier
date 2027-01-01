//! Flashback declares a graveyard casting cost on the spell's own face.
use super::CompilePath;

fn source(name: &str, text: &str) -> crate::CardSource {
    let (mana, kind) = match name {
        "Think Twice" => ("{1}{U}", "Instant"),
        "Firebolt" => ("{R}", "Sorcery"),
        "Ancient Grudge" => ("{1}{R}", "Instant"),
        _ => ("{U}", "Instant"),
    };
    serde_json::from_value(serde_json::json!({
        "oracle_id":"00000000-0000-4000-8000-00000000f101", "name":name,
        "layout":"normal", "mana_cost":mana, "type_line":kind,
        "oracle_text":text, "keywords":["Flashback"]
    }))
    .unwrap()
}

#[test]
fn mana_flashback_renders_the_spell_and_face_cost() {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    for (name, text) in [
        ("Think Twice", "Draw a card.\nFlashback {2}{U}"),
        (
            "Firebolt",
            "Firebolt deals 2 damage to any target.\nFlashback {4}{R}",
        ),
        ("Ancient Grudge", "Destroy target artifact.\nFlashback {G}"),
    ] {
        let card = source(name, text);
        let (path, result) = compiler.compile_with_path(&card, &rules);
        assert_eq!(path, CompilePath::Node, "{name}: {result:?}");
        let node = result.unwrap();
        assert!(
            node.abilities
                .iter()
                .all(|ability| ability.display.is_some())
        );
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&node)).unwrap();
        let catalog = crate::build_catalog(vec![node], &linked).unwrap();
        let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{name}: {:?}", report.errors);
        assert_eq!(report.plain_text(&catalog).unwrap(), text);
    }
}

/// A flashback cast announces its modes like any cast (rules 601.2b and
/// 702.34a). Entwine beside it still has no combined proof.
#[test]
fn a_modal_flashback_spell_keeps_its_modes_and_its_flashback_cost() {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let text = "Choose one —\n• Draw a card.\n• You gain 2 life.\nFlashback {2}{U}";
    let (path, result) = compiler.compile_with_path(&source("Permission Probe", text), &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let node = result.unwrap();
    assert_eq!(
        node.card.faces[0].flashback_cost.as_ref().unwrap().symbols,
        [
            crate::ManaSymbol::Generic(2),
            crate::ManaSymbol::Kind(crate::ManaKind::Blue)
        ]
    );
    let [spell] = node.abilities.as_slice() else {
        panic!("{:?}", node.abilities);
    };
    let choice = spell.spec.mode_choice.as_ref().unwrap();
    assert_eq!(
        (choice.minimum, choice.maximum, choice.modes.len()),
        (1, 1, 2)
    );
    assert_eq!(spell.modes.len(), 2);
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&node)).unwrap();
    let catalog = crate::build_catalog(vec![node], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    let text = "Choose one —\n• Draw a card.\n• You gain 2 life.\nEntwine {1}\nFlashback {2}{U}";
    let (path, result) = compiler.compile_with_path(&source("Permission Probe", text), &rules);
    assert!(result.is_err(), "{text}: {path:?}");
}

#[test]
fn flashback_refuses_changed_owner_zone_types_or_departure() {
    use oracle_ir_grammar::model::{ir, mtg_types::CardType};
    let source = || Box::new(ir::ObjectRef::Source);
    let rule = ir::CastingRule::Permission {
        origin: ir::CastingOrigin::Flashback,
        player: ir::PlayerRef::OwnerOf(source()),
        from: ir::ZoneScope::Players {
            players: ir::PlayerSet::One(ir::PlayerRef::OwnerOf(source())),
            zone: ir::EventZone::Graveyard,
        },
        require: ir::ObjectFilter::AnyOf(vec![
            ir::ObjectFilter::CardType(CardType::Instant),
            ir::ObjectFilter::CardType(CardType::Sorcery),
        ]),
        cost: ir::Cost {
            parts: vec![ir::CostPart::Mana(vec![ir::ManaSymbol::Generic(1)])],
        },
        leave_stack: Some(ir::Destination::Exile),
    };
    let check = |rule| {
        let ability = ir::Ability::Casting(rule);
        super::lower(0, &ability, std::slice::from_ref(&ability)).is_ok()
    };
    assert!(check(rule.clone()));
    let mut wrong_origin = rule.clone();
    let ir::CastingRule::Permission { origin, .. } = &mut wrong_origin else {
        unreachable!()
    };
    *origin = ir::CastingOrigin::Ordinary;
    assert!(!check(wrong_origin));
    let mut wrong_owner = rule.clone();
    let ir::CastingRule::Permission { player, .. } = &mut wrong_owner else {
        unreachable!()
    };
    *player = ir::PlayerRef::AbilityController;
    assert!(!check(wrong_owner));
    let mut wrong_zone = rule.clone();
    let ir::CastingRule::Permission {
        from: ir::ZoneScope::Players { zone, .. },
        ..
    } = &mut wrong_zone
    else {
        unreachable!()
    };
    *zone = ir::EventZone::Hand;
    assert!(!check(wrong_zone));
    let mut wrong_types = rule.clone();
    let ir::CastingRule::Permission { require, .. } = &mut wrong_types else {
        unreachable!()
    };
    *require = ir::ObjectFilter::Any;
    assert!(!check(wrong_types));
    let mut no_exile = rule.clone();
    let ir::CastingRule::Permission { leave_stack, .. } = &mut no_exile else {
        unreachable!()
    };
    *leave_stack = None;
    assert!(!check(no_exile));
    // Life is paid beside the mana (rules 118.9 and 702.34a). No payment
    // mills a card.
    let with_part = |part: ir::CostPart| {
        let mut extra_cost = rule.clone();
        let ir::CastingRule::Permission { cost, .. } = &mut extra_cost else {
            unreachable!()
        };
        cost.parts.push(part);
        extra_cost
    };
    assert!(check(with_part(ir::CostPart::Life(ir::Expr::Constant(1)))));
    assert!(!check(with_part(ir::CostPart::Mill {
        count: ir::Expr::Constant(1),
    })));
}

#[test]
fn mana_buyback_binds_its_optional_face_cost_without_bridge_effects() {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    for (name, text) in [
        (
            "Searing Touch",
            "Buyback {4}\nSearing Touch deals 1 damage to any target.",
        ),
        ("Buyback Probe", "Buyback {2}\nDraw a card."),
    ] {
        let card: crate::CardSource = serde_json::from_value(serde_json::json!({
            "oracle_id":"00000000-0000-4000-8000-00000000f103", "name":name,
            "layout":"normal", "mana_cost":"{R}", "type_line":"Instant",
            "oracle_text":text, "keywords":["Buyback"]
        }))
        .unwrap();
        let (path, result) = compiler.compile_with_path(&card, &rules);
        assert_eq!(path, CompilePath::Node, "{name}: {result:?}");
        let node = result.unwrap();
        assert!(
            node.abilities
                .iter()
                .all(|ability| ability.spec.effects.is_empty())
        );
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&node)).unwrap();
        let catalog = crate::build_catalog(vec![node], &linked).unwrap();
        let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(report.plain_text(&catalog).unwrap(), text);
    }
}

#[test]
fn buyback_refuses_variable_and_modal_costs() {
    use oracle_ir_grammar::model::ir;
    let ability = |parts| ir::Ability::Mechanic {
        mechanic: ir::Mechanic::Buyback,
        cost: Some(ir::Cost { parts }),
        amount: None,
        filter: None,
    };
    let accepts = |value| super::lower(0, &value, std::slice::from_ref(&value)).is_ok();
    assert!(accepts(ability(vec![ir::CostPart::Mana(vec![
        ir::ManaSymbol::Generic(3)
    ])])));
    assert!(accepts(ability(vec![ir::CostPart::Life(
        ir::Expr::Constant(4)
    )])));
    assert!(!accepts(ability(vec![ir::CostPart::Life(
        ir::Expr::Constant(0)
    )])));
    assert!(!accepts(ability(vec![ir::CostPart::Mana(vec![
        ir::ManaSymbol::X
    ])])));
    assert!(!accepts(ability(vec![ir::CostPart::Mana(vec![
        ir::ManaSymbol::Generic(0)
    ])])));
    assert!(!accepts(ability(vec![
        ir::CostPart::Mana(vec![ir::ManaSymbol::Generic(1)]),
        ir::CostPart::Life(ir::Expr::Constant(1))
    ])));
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let mut card = source(
        "Permission Probe",
        "Choose one —\n• Draw a card.\n• You gain 2 life.\nBuyback {2}",
    );
    card.keywords = vec!["Buyback".to_owned()];
    let (path, result) = compiler.compile_with_path(&card, &rules);
    assert!(result.is_err(), "{path:?}");
    card.oracle_text = Some("Convoke\nBuyback {2}\nDraw a card.".to_owned());
    card.keywords = vec!["Convoke".to_owned(), "Buyback".to_owned()];
    let (path, _) = compiler.compile_with_path(&card, &rules);
    assert!(matches!(path, CompilePath::Node), "{path:?}");
    card.keywords = vec!["Buyback".to_owned()];
    card.oracle_text =
        Some("Buyback {2}\nPermission Probe deals X damage to any target.".to_owned());
    card.mana_cost = Some("{X}{U}".to_owned());
    let (path, _) = compiler.compile_with_path(&card, &rules);
    assert!(matches!(path, CompilePath::Node), "{path:?}");
}

#[test]
fn paid_flash_binds_the_cost_to_one_spell() {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    for (kind, rest) in [
        ("Sorcery", "\nYou gain 1 life."),
        ("Creature", ""),
        ("Creature", "\nWhen this creature enters, draw a card."),
        (
            "Enchantment",
            "\nWhen this enchantment enters, draw a card.",
        ),
    ] {
        let text = format!(
            "You may cast this spell as though it had flash if you pay {{1}}{{U}} more to cast it.{rest}"
        );
        let source = super::tests::probe_source(kind, &text);
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert_eq!(path, CompilePath::Node, "{kind}: {result:?}");
        let node = result.unwrap();
        assert!(
            node.abilities
                .iter()
                .all(|ability| ability.spec.effects.is_empty())
        );
        // Payment changes announcement only; compare programs with and without it.
        let mut effects = node.abilities.as_slice();
        if kind != "Sorcery" {
            assert!(matches!(
                effects[0].program.operations.as_slice(),
                [vizier_rules::Operation::Return]
            ));
            effects = &effects[1..];
        }
        if rest.is_empty() {
            assert!(effects.is_empty());
        } else {
            let bare = super::tests::probe_source(kind, rest.trim_start());
            let (path, result) = compiler.compile_with_path(&bare, &rules);
            assert_eq!(path, CompilePath::Node);
            let bare = result.unwrap();
            assert_eq!(effects.len(), bare.abilities.len());
            for (actual, expected) in effects.iter().zip(&bare.abilities) {
                assert_eq!(actual.program, expected.program, "{kind}");
            }
        }
        assert!(matches!(&node.abilities[0].spec.additional_costs[..],
            [crate::AdditionalCostSpec::Extension(crate::AdditionalCostExtension::Flash(mana))]
                if mana.symbols.len() == 2));
    }
}

#[test]
fn paid_flash_refuses_variable_mana_and_other_payments() {
    use oracle_ir_grammar::model::ir;
    let accepts = |parts| {
        let rule = ir::CastingRule::Flash {
            additional_cost: Some(ir::Cost { parts }),
        };
        let ability = ir::Ability::Casting(rule);
        super::lower(0, &ability, std::slice::from_ref(&ability)).is_ok()
    };
    let mana = ir::CostPart::Mana(vec![ir::ManaSymbol::Generic(2)]);
    assert!(accepts(vec![mana.clone()]));
    assert!(!accepts(vec![]));
    assert!(!accepts(vec![ir::CostPart::Mana(vec![ir::ManaSymbol::X])]));
    assert!(!accepts(vec![
        mana,
        ir::CostPart::Life(ir::Expr::Constant(2))
    ]));
}

#[test]
fn behold_announces_a_subtype_witness_or_a_generic_payment() {
    use crate::{AdditionalCostExtension::Behold, AdditionalCostSpec};
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    for (kind, text, expected, alternative, flash) in [
        (
            "Instant",
            "As an additional cost to cast this spell, behold a Dragon or pay {1}.\nTarget creature gets -3/-3 until end of turn.",
            "Dragon",
            Some(1),
            false,
        ),
        (
            "Sorcery",
            "You may cast this spell as though it had flash if you behold a Dragon as an additional cost to cast it.\nNode Probe deals 4 damage to target creature or planeswalker.",
            "Dragon",
            None,
            true,
        ),
        (
            "Creature — Merfolk",
            "As an additional cost to cast this spell, behold a Merfolk or pay {2}.\nWhen this creature enters, create a 1/1 white and blue Merfolk creature token.",
            "Merfolk",
            Some(2),
            false,
        ),
    ] {
        let mut source = super::tests::probe_source(kind, text);
        source.keywords = vec!["Behold".into()];
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert_eq!(path, CompilePath::Node, "{kind}: {result:?}");
        let card = result.unwrap();
        let mut costs = card
            .abilities
            .iter()
            .flat_map(|ability| &ability.spec.additional_costs);
        let Some(AdditionalCostSpec::Extension(Behold {
            quality: vizier_content_magic::BeholdQuality::Subtype(subtype),
            or_pay,
            grants_flash,
            ..
        })) = costs.next()
        else {
            panic!("missing payment for {kind}")
        };
        assert_eq!(
            (subtype.as_str(), *or_pay, *grants_flash),
            (expected, alternative, flash)
        );
        assert!(costs.next().is_none());
        if flash {
            let [target] = card.abilities[0].spec.targets.as_slice() else {
                panic!("one damage target");
            };
            assert_eq!(
                target.predicate,
                crate::TargetSpecPredicate::PermanentTypes(vec![
                    crate::PermanentType::Creature,
                    crate::PermanentType::Planeswalker
                ])
            );
        }
    }
}

#[test]
fn behold_rejects_multiple_witnesses_unknown_subtypes_and_variable_alternatives() {
    use super::context::Lowering;
    use oracle_ir_grammar::model::ir;
    let witness = |count, subtype: &str| ir::Cost {
        parts: vec![ir::CostPart::Behold {
            count: ir::Expr::Constant(count),
            what: Box::new(ir::Operand::Term {
                family: "CardsInHand".into(),
                form: "IsCreatureType".into(),
                operands: vec![ir::Operand::Vocabulary {
                    family: "CreatureType".into(),
                    form: subtype.into(),
                }],
            }),
        }],
    };
    let accepts =
        |cost, flash| super::cost::behold_payment(&mut Lowering::default(), &cost, flash).is_ok();
    assert!(accepts(witness(1, "Dragon"), false));
    assert!(!accepts(witness(2, "Dragon"), false));
    assert!(!accepts(witness(1, "Island"), true));
    let choice = |symbol| ir::Cost {
        parts: vec![ir::CostPart::Choice(vec![
            witness(1, "Elf"),
            ir::Cost {
                parts: vec![ir::CostPart::Mana(vec![symbol])],
            },
        ])],
    };
    assert!(accepts(choice(ir::ManaSymbol::Generic(1)), false));
    assert!(!accepts(choice(ir::ManaSymbol::Generic(1)), true));
    assert!(!accepts(choice(ir::ManaSymbol::Generic(0)), false));
    assert!(!accepts(choice(ir::ManaSymbol::X), false));
    assert!(!accepts(choice(ir::ManaSymbol::Generic(65536)), false));
}

fn graveyard_land_rule() -> serde_json::Value {
    serde_json::json!({
        "kind":"Static", "args": {
            "kind":"Ordinary",
            "affected":{"Players":{"kind":"One","args":{"kind":"AbilityController"}}},
            "changes":[{"kind":"PlayerRule", "args":{"PlayPermission":{
                "action":"PlayLand",
                "cards":{"kind":"Zone","args":{
                    "scope":{"Players":{"players":{"kind":"One","args":{"kind":"Affected"}},"zone":"Graveyard"}},
                    "kind":"Card", "filter":{"kind":"CardType","args":"Land"}
                }},
                "origins":["Graveyard"], "filter":{"kind":"Any"},
                "terms":null, "cast_effects":null, "counter_payment":null
            }}}]
        }
    })
}

fn lower_permission(
    value: serde_json::Value,
) -> Result<super::NodeAbility, Vec<super::NodeRefusal>> {
    let ability: oracle_ir_grammar::model::ir::Ability = serde_json::from_value(value).unwrap();
    super::lower(0, &ability, std::slice::from_ref(&ability))
}

#[test]
fn graveyard_land_permission_compiles_and_preserves_catalog_metadata() {
    use vizier_content_magic::{StaticLandPlayPermission, decode_static_land_play_permission};
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let card = serde_json::from_value(serde_json::json!({
        "oracle_id":"33c722cf-b4bf-431f-aefd-ee96241a7fbf",
        "name":"Crucible of Worlds", "layout":"normal", "mana_cost":"{3}",
        "type_line":"Artifact", "oracle_text":"You may play lands from your graveyard."
    }))
    .unwrap();
    let (path, result) = compiler.compile_with_path(&card, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let node = result.unwrap();
    assert_eq!(node.abilities.len(), 1);
    assert_eq!(
        decode_static_land_play_permission(&node.abilities[0].program),
        Ok(StaticLandPlayPermission::FromGraveyard)
    );
    assert!(node.abilities[0].spec.effects.is_empty());
    assert!(node.abilities[0].display.is_some());
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&node)).unwrap();
    let catalog = crate::build_catalog(vec![node], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn graveyard_land_permission_refuses_unrepresented_operands() {
    let valid = graveyard_land_rule();
    assert!(lower_permission(valid.clone()).is_ok());
    let mut changes = Vec::new();
    let mut value = valid.clone();
    value["args"]["affected"]["Players"]["args"]["kind"] = "Active".into();
    changes.push(value);
    for (path, replacement) in [
        (vec!["origins"], serde_json::json!(["Graveyard", "Hand"])),
        (vec!["action"], serde_json::json!("CastSpell")),
        (
            vec!["cards", "args", "kind"],
            serde_json::json!("Permanent"),
        ),
        (
            vec!["cards", "args", "scope", "Players", "zone"],
            serde_json::json!("Hand"),
        ),
    ] {
        let mut value = valid.clone();
        let mut field = &mut value["args"]["changes"][0]["args"]["PlayPermission"];
        for segment in path {
            field = &mut field[segment];
        }
        *field = replacement;
        changes.push(value);
    }
    let lurrus: serde_json::Value = serde_json::from_str(include_str!(
        "../testdata/lurrus-static-cast-ability-s240.json"
    ))
    .unwrap();
    let mut timed = valid;
    timed["args"]["changes"][0]["args"]["PlayPermission"]["terms"] =
        lurrus["args"]["changes"][0]["args"]["PlayPermission"]["terms"].clone();
    // "During each of your turns, you may play a land from your graveyard."
    assert!(lower_permission(timed).is_ok());
    for value in changes {
        assert!(lower_permission(value.clone()).is_err(), "{value}");
    }
    // A land can also be a creature, so this filter names some lands.
    let mut creatures = graveyard_land_rule();
    creatures["args"]["changes"][0]["args"]["PlayPermission"]["cards"]["args"]["filter"] =
        serde_json::json!({"kind":"CardType", "args":"Creature"});
    assert!(lower_permission(creatures).is_ok());
}

#[test]
fn graveyard_cast_permission_checks_timing_cost_and_filter() {
    let source: serde_json::Value = serde_json::from_str(include_str!(
        "../testdata/lurrus-static-cast-ability-s240.json"
    ))
    .unwrap();
    let ability = lower_permission(source.clone()).unwrap();
    let super::NodeAbility::Static(node) = ability else {
        panic!("static permission")
    };
    assert_eq!(
        node.program,
        vizier_rules::graveyard_cast_permission::program(2)
    );
    let change = |path: &[&str], replacement: serde_json::Value| {
        let mut value = source.clone();
        let mut field = &mut value["args"]["changes"][0]["args"]["PlayPermission"];
        for segment in path {
            field = if let Ok(index) = segment.parse::<usize>() {
                &mut field[index]
            } else {
                &mut field[*segment]
            };
        }
        *field = replacement;
        value
    };
    for value in [
        change(&["terms", "limit"], serde_json::json!({"EachTurn":2})),
        change(&["terms", "cost"], serde_json::json!("Free")),
    ] {
        assert!(lower_permission(value.clone()).is_err(), "{value}");
    }
    // Operands that the fixed contract does not hold take the general
    // permission, never the fixed one.
    for value in [
        change(&["terms", "during"], serde_json::Value::Null),
        change(&["terms", "flash"], serde_json::json!(true)),
        change(
            &["cards", "args", "filter"],
            serde_json::json!({"kind":"CardType","args":"Creature"}),
        ),
        change(
            &["filter", "args", "1", "args", "test", "args", "comparison"],
            serde_json::json!("Less"),
        ),
    ] {
        let Ok(super::NodeAbility::Static(node)) = lower_permission(value.clone()) else {
            panic!("general permission: {value}")
        };
        assert!(
            vizier_content_magic::decode_static_play_permissions(&node.program).is_some(),
            "{value}"
        );
    }
}

#[test]
fn nonmana_buyback_binds_payment_and_spell_program() {
    use crate::{AdditionalCostSpec as Cost, NumberExpr, PermanentType, TargetSpecPredicate};
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    for (text, expected) in [
        (
            "Buyback—Sacrifice a land.\nYou gain 2 life.",
            Cost::Sacrifice(TargetSpecPredicate::PermanentTypes(vec![
                PermanentType::Land,
            ])),
        ),
        (
            "Buyback—Pay 4 life.\nYou gain 2 life.",
            Cost::PayLife(NumberExpr::Constant(4)),
        ),
    ] {
        let mut card = source("Buyback Probe", text);
        card.keywords = vec!["Buyback".to_owned()];
        let (path, result) = compiler.compile_with_path(&card, &rules);
        assert_eq!(path, CompilePath::Node, "{text}: {result:?}");
        let node = result.unwrap();
        let buyback = node.card.faces[0].buyback.as_ref().unwrap();
        assert!(buyback.mana_cost.symbols.is_empty());
        assert_eq!(buyback.additional_costs, [expected]);
        assert_eq!(node.abilities.len(), 1);
        assert!(!node.abilities[0].program.operations.is_empty());
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&node)).unwrap();
        let catalog = crate::build_catalog(vec![node], &linked).unwrap();
        let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(report.plain_text(&catalog).unwrap(), text);
    }
}

#[test]
fn flashback_variable_cost_keeps_spell_and_printed_metadata() {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let card: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"ee9f0b29-8a54-4cb8-8e2c-7bd67c2184ba",
        "name":"Devil's Play", "layout":"normal", "mana_cost":"{X}{R}",
        "type_line":"Sorcery", "keywords":["Flashback"],
        "oracle_text":"Devil's Play deals X damage to any target.\nFlashback {X}{R}{R}{R} (You may cast this card from your graveyard for its flashback cost. Then exile it.)"
    })).unwrap();
    let (path, result) = compiler.compile_with_path(&card, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let node = result.unwrap();
    let cost = node.card.faces[0].flashback_cost.as_ref().unwrap();
    assert_eq!(
        cost.symbols,
        vec![
            crate::ManaSymbol::Variable,
            crate::ManaSymbol::Kind(crate::ManaKind::Red),
            crate::ManaSymbol::Kind(crate::ManaKind::Red),
            crate::ManaSymbol::Kind(crate::ManaKind::Red)
        ]
    );
    assert_eq!(node.abilities.len(), 1);
    assert_eq!(node.abilities[0].spec.targets.len(), 1);
    assert!(!node.abilities[0].program.operations.is_empty());
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&node)).unwrap();
    let catalog = crate::build_catalog(vec![node], &linked).unwrap();
    let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    assert_eq!(
        report.plain_text(&catalog).unwrap(),
        "Devil's Play deals X damage to any target.\nFlashback {X}{R}{R}{R}"
    );
}

#[test]
fn flashback_variable_cost_without_face_x_is_refused() {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let mut card = source("Permission Probe", "Draw a card.\nFlashback {X}{U}");
    card.mana_cost = Some("{U}".to_owned());
    let (path, result) = compiler.compile_with_path(&card, &rules);
    assert!(result.is_err(), "{path:?}");
}

#[test]
fn graveyard_alternative_permission_checks_every_scope_and_term() {
    let permission = serde_json::json!({
        "kind":"Scoped", "zones":["Graveyard"], "condition":null,
        "ability":{"kind":"Static", "args":{
            "kind":"Ordinary", "affected":{"Players":{"kind":"One","args":{"kind":"AbilityController"}}},
            "changes":[{"kind":"PlayerRule","args":{"PlayPermission":{
                "action":"CastSpell", "cards":{"kind":"One","args":{"kind":"Source"}},
                "origins":["Graveyard"], "filter":{"kind":"Any"}, "cast_effects":null, "counter_payment":null,
                "terms":{"cost":{"Using":"Blitz"},"cast_filter":null,"condition":null,"during":null,"effects":[],"face_down":null,"flash":false,"into_exile":false,"limit":null,"may_look":false,"spend_as":null,"then":null}
            }}}]
        }}
    });
    // Scoped is encoded under args by the grammar.
    let permission = serde_json::json!({"kind":"Scoped", "args":{
        "zones":permission["zones"], "condition":null, "ability":permission["ability"]
    }});
    assert!(lower_permission(permission.clone()).is_ok());
    let mut wrong = permission.clone();
    wrong["args"]["zones"][0] = "Hand".into();
    assert!(lower_permission(wrong).is_err());
    let mut wrong = permission.clone();
    wrong["args"]["ability"]["args"]["affected"]["Players"]["args"]["kind"] = "Affected".into();
    assert!(lower_permission(wrong).is_err());
    let mut wrong = permission.clone();
    wrong["args"]["ability"]["args"]["changes"][0]["args"]["PlayPermission"]["origins"][0] =
        "Exile".into();
    assert!(lower_permission(wrong).is_err());
    let mut wrong = permission.clone();
    wrong["args"]["ability"]["args"]["changes"][0]["args"]["PlayPermission"]["terms"]["flash"] =
        true.into();
    assert!(lower_permission(wrong).is_err());
    let mut wrong = permission;
    wrong["args"]["ability"]["args"]["changes"][0]["args"]["PlayPermission"]["terms"]["cost"]["Using"] =
        "Flashback".into();
    assert!(lower_permission(wrong).is_err());
}

#[test]
fn graveyard_discard_cast_binds_face_and_preserves_metadata() {
    let text = "You may cast this card from your graveyard by discarding a card in addition to paying its other costs.";
    let input: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"00000000-0000-4000-8000-00000000f201", "name":"Graveyard Permission Probe",
        "layout":"normal", "mana_cost":"{2}", "type_line":"Artifact", "oracle_text":text
    }))
    .unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, card) = compiler.compile_with_path(&input, &rules);
    assert_eq!(path, CompilePath::Node, "{card:?}");
    let card = card.unwrap();
    assert_eq!(
        card.card.faces[0].graveyard_discard_permission,
        Some(vizier_content_magic::GraveyardDiscard::One)
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    assert_eq!(
        catalog.faces[0].graveyard_discard_permission,
        Some(vizier_content_magic::GraveyardDiscard::One)
    );
}

#[test]
fn mutate_graveyard_permission_rejects_changed_terms() {
    let permission = serde_json::json!({"kind":"Scoped", "args":{
        "zones":["Graveyard"], "condition":null,
        "ability":{"kind":"Static", "args":{
            "kind":"Ordinary", "affected":{"Players":{"kind":"One","args":{"kind":"AbilityController"}}},
            "changes":[{"kind":"PlayerRule","args":{"PlayPermission":{
                "action":"CastSpell", "cards":{"kind":"One","args":{"kind":"Source"}},
                "origins":["Graveyard"], "filter":{"kind":"Any"}, "cast_effects":null, "counter_payment":null,
                "terms":{"cost":{"Using":"Mutate"},"cast_filter":null,"condition":null,"during":null,"effects":[],"face_down":null,"flash":false,"into_exile":false,"limit":null,"may_look":false,"spend_as":null,"then":null}
            }}}]
        }}
    }});
    assert!(lower_permission(permission.clone()).is_ok());
    for pointer in [
        "/args/zones/0",
        "/args/ability/args/changes/0/args/PlayPermission/origins/0",
    ] {
        let mut wrong = permission.clone();
        *wrong.pointer_mut(pointer).unwrap() = "Exile".into();
        assert!(lower_permission(wrong).is_err());
    }
    let mut wrong = permission;
    *wrong
        .pointer_mut("/args/ability/args/changes/0/args/PlayPermission/terms/flash")
        .unwrap() = true.into();
    assert!(lower_permission(wrong).is_err());
}

#[test]
fn buyback_accepts_only_witnessed_spell_actions() {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let mut source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"a58adf82-d9e2-4b47-933e-68180f280ba2","name":"Mystic Speculation",
        "layout":"normal","type_line":"Sorcery","mana_cost":"{U}","keywords":["Buyback","Scry"],
        "oracle_text":"Buyback {2} (You may pay an additional {2} as you cast this spell. If you do, put this card into your hand as it resolves.)\nScry 3. (Look at the top three cards of your library, then put any number of them on the bottom and the rest on top in any order.)"
    })).unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    assert_eq!(
        card.card.faces[0]
            .buyback
            .as_ref()
            .unwrap()
            .mana_cost
            .symbols,
        [crate::ManaSymbol::Generic(2)]
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    crate::build_catalog(vec![card], &linked).unwrap();
    source.keywords.push("Mill".to_owned());
    assert!(compiler.compile(&source, &rules).is_err());
}
