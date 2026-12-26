use super::*;
use crate::oracle_node::CompilePath;

#[test]
fn attached_prohibitions_compile_normal_with_program_and_metadata() {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    for (name, id, cost, text, keyword, restriction) in [
        (
            "Artifact Ward",
            "9bd3a4bb-cc12-4e5f-a33f-77ab0c7788db",
            "{W}",
            "Enchant creature\nEnchanted creature can't be blocked by artifact creatures.\nPrevent all damage that would be dealt to enchanted creature by artifact sources.\nEnchanted creature can't be the target of abilities from artifact sources.",
            false,
            RestrictionKind::CantBeTargetedByPermanentTypes,
        ),
        (
            "Consecrate Land",
            "4627691c-4ed4-4add-9cc3-2e019be2f9fd",
            "{W}",
            "Enchant land\nEnchanted land has indestructible and can't be enchanted by other Auras.",
            true,
            RestrictionKind::AuraAttachment,
        ),
        (
            "Spectral Shield",
            "37d9c065-598d-4ee3-abfc-625bd6169ff1",
            "{1}{W}{U}",
            "Enchant creature\nEnchanted creature gets +0/+2 and can't be the target of spells.",
            false,
            RestrictionKind::CantBeTargetedByPermanentTypes,
        ),
    ] {
        let card: crate::CardSource = serde_json::from_value(serde_json::json!({
            "oracle_id": id, "name": name, "layout": "normal", "mana_cost": cost,
            "type_line": "Enchantment — Aura", "oracle_text": text,
            "keywords": if keyword { vec!["Enchant", "Indestructible"] } else { vec!["Enchant"] },
        }))
        .unwrap();
        let (path, result_card) = compiler.compile_with_path(&card, &rules);
        assert_eq!(path, CompilePath::Node, "{name}: {result_card:?}");
        let result_card = result_card.unwrap();
        let ability = result_card.abilities.iter().find(|ability| ability.program.operations.iter().any(|op| matches!(op, Operation::EmitRestriction { kind, .. } if *kind == restriction))).unwrap();
        assert!(ability.spec.effects.is_empty());
        assert!(
            ability
                .static_selector
                .as_ref()
                .is_some_and(crate::StaticPermanentSelector::attached_to_source)
        );
        let operations = crate::decode_static_operations(&ability.program).unwrap();
        match name {
            "Artifact Ward" => assert_eq!(
                operations,
                vec![crate::StaticOperation::CantBeTargetedByPermanentTypes {
                    origin: crate::StaticTargetingOrigin::Ability,
                    permanent_types: vec![PermanentType::Artifact]
                }]
            ),
            // The pump is a contribution of its own.
            "Spectral Shield" => assert_eq!(
                operations,
                vec![crate::StaticOperation::CantBeTargetedByPermanentTypes {
                    origin: crate::StaticTargetingOrigin::Spell,
                    permanent_types: vec![]
                }]
            ),
            "Consecrate Land" => assert_eq!(
                operations,
                vec![crate::StaticOperation::AuraAttachmentRestriction {
                    source_attachment_exempt: true,
                    preserve_existing: false
                }]
            ),
            _ => panic!("unexpected test witness"),
        }
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&result_card)).unwrap();
        let catalog = crate::build_catalog(vec![result_card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}

#[test]
fn attached_prohibition_operands_are_exact() {
    use ir::ObjectFilter as F;
    let aura = F::Subtype(SubType::Aura);
    let other = F::AllOf(vec![
        aura.clone(),
        F::Not(Box::new(F::SameObject(ir::ObjectRef::Source))),
    ]);
    assert_eq!(
        aura_attachment(&mut Lowering::default(), &aura, false).unwrap(),
        Rule::AuraAttachment {
            exempt_source: false,
            preserve_existing: false
        }
    );
    assert_eq!(
        aura_attachment(&mut Lowering::default(), &other, true).unwrap(),
        Rule::AuraAttachment {
            exempt_source: true,
            preserve_existing: true
        }
    );
    for bad in [
        F::Subtype(SubType::Equipment),
        F::Not(Box::new(aura)),
        F::AllOf(vec![other, F::CardType(CardType::Artifact)]),
    ] {
        assert!(aura_attachment(&mut Lowering::default(), &bad, false).is_err());
    }
    let source = F::AbilityOf(Box::new(F::CardType(CardType::Artifact)));
    let not_spell = F::Not(Box::new(F::OnStack(ir::StackTrait::Spell)));
    assert_eq!(
        targeting(
            &mut Lowering::default(),
            &F::AllOf(vec![not_spell, source.clone()])
        )
        .unwrap(),
        Rule::TargetingByAbilityOf(PermanentType::Artifact)
    );
    assert!(targeting(&mut Lowering::default(), &source).is_err());
    assert!(targeting(&mut Lowering::default(), &F::CardType(CardType::Artifact)).is_err());
    assert!(
        targeting(
            &mut Lowering::default(),
            &F::AllOf(vec![source, F::OnStack(ir::StackTrait::Spell)])
        )
        .is_err()
    );
}

#[test]
fn attached_prohibition_equipment_uses_its_host() {
    let mut card = crate::oracle_node::tests::probe_source(
        "Artifact — Equipment",
        "Equipped creature can't be the target of spells.\nEquip {1}",
    );
    card.keywords = vec!["Equip".into()];
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = compiler.compile_with_path(&card, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    assert!(card.abilities.iter().any(|ability|
        ability.static_selector.as_ref().is_some_and(crate::StaticPermanentSelector::attached_to_source)
        && matches!(crate::decode_static_operations(&ability.program).as_deref(),
            Ok([crate::StaticOperation::CantBeTargetedByPermanentTypes { origin: crate::StaticTargetingOrigin::Spell, permanent_types }]) if permanent_types.is_empty())));
}

#[test]
fn combat_group_attack_limit_and_haste_operands_are_exact() {
    let group = |comparison, amount, others_only| ir::RuleChange::CombatGroup {
        role: ir::CombatRole::Attacker,
        participants: ir::ObjectFilter::Any,
        others_only,
        comparison,
        amount: ir::Expr::Constant(amount),
    };
    assert_eq!(
        lower(
            &mut Lowering::default(),
            &group(ir::Comparison::Equal, 1, false)
        )
        .unwrap(),
        Rule::AttacksAlone
    );
    assert!(
        lower(
            &mut Lowering::default(),
            &group(ir::Comparison::Equal, 2, false)
        )
        .is_err()
    );
    assert!(
        lower(
            &mut Lowering::default(),
            &group(ir::Comparison::Equal, 1, true)
        )
        .is_err()
    );
    let haste = ir::RuleChange::AttackException {
        ignore: ir::AttackCheck::SummoningSickness,
        defenders: ir::AttackDefenders::Any,
    };
    assert_eq!(
        lower(&mut Lowering::default(), &haste).unwrap(),
        Rule::IgnoreSummoningSickness
    );
    let directed = ir::RuleChange::AttackException {
        ignore: ir::AttackCheck::SummoningSickness,
        defenders: ir::AttackDefenders::Players(ir::PlayerSet::All),
    };
    assert!(lower(&mut Lowering::default(), &directed).is_err());
}

#[test]
fn combat_cost_power_payment_normal_compile() {
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"306fd9d2-5ded-4857-90f4-e62d73c6aed2", "name":"Hipparion", "layout":"normal", "mana_cost":"{1}{W}", "type_line":"Creature — Horse", "power":"1", "toughness":"3", "oracle_text":"This creature can't block creatures with power 3 or greater unless you pay {1}."
    })).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = crate::OracleGrammarCompiler::shared()
        .unwrap()
        .compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    assert!(
        card.abilities[0]
            .program
            .operations
            .iter()
            .any(|op| matches!(
                op,
                Operation::EmitRestriction {
                    kind: RestrictionKind::CantBlockAttackerPowerAtLeastUnlessPaid,
                    ..
                }
            ))
    );
    assert!(card.abilities[0].spec.effects.is_empty());
    assert_eq!(
        crate::decode_static_restriction(&card.abilities[0].program),
        Ok(
            crate::StaticRestriction::CantBlockAttackerPowerAtLeastUnlessPaid {
                minimum_power: 3,
                generic_cost: 1
            }
        )
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn combat_cost_power_filter_and_payer_are_exact() {
    let filter = ir::ObjectFilter::AllOf(vec![
        ir::ObjectFilter::CardType(CardType::Creature),
        ir::ObjectFilter::Property {
            property: ir::Property::Power,
            test: ir::NumberTest::Compare {
                comparison: ir::Comparison::GreaterOrEqual,
                value: ir::Expr::Constant(3),
            },
        },
    ]);
    let cost = ir::Cost {
        parts: vec![ir::CostPart::Mana(vec![ir::ManaSymbol::Generic(1)])],
    };
    let rule = |payer, action| ir::RuleChange::CombatCost {
        action,
        payer,
        cost: cost.clone(),
    };
    assert_eq!(
        lower(
            &mut Lowering::default(),
            &rule(
                ir::PlayerRef::DeclaringPlayer,
                ir::ObjectAction::Block(filter.clone())
            )
        )
        .unwrap(),
        Rule::CantBlockPowerUnlessPaid(3, 1)
    );
    assert!(
        lower(
            &mut Lowering::default(),
            &rule(
                ir::PlayerRef::AbilityController,
                ir::ObjectAction::Block(filter)
            )
        )
        .is_err()
    );
    assert!(
        lower(
            &mut Lowering::default(),
            &rule(
                ir::PlayerRef::DeclaringPlayer,
                ir::ObjectAction::Block(ir::ObjectFilter::CardType(CardType::Creature))
            )
        )
        .is_err()
    );
}

#[test]
fn combat_group_and_haste_attached_compile_normal() {
    let rules = crate::default_ruleset().unwrap();
    for (text, restriction) in [
        (
            "Enchant creature\nEnchanted creature gets +3/+0 and can only attack alone.",
            RestrictionKind::AttacksAlone,
        ),
        (
            "Enchant creature\nEnchanted creature can attack as though it had haste.",
            RestrictionKind::CanAttackAsThoughHaste,
        ),
    ] {
        let source = crate::oracle_node::tests::probe_source("Enchantment — Aura", text);
        let (path, result) = crate::OracleGrammarCompiler::shared()
            .unwrap()
            .compile_with_path(&source, &rules);
        assert_eq!(path, CompilePath::Node, "{text}: {result:?}");
        let card = result.unwrap();
        let ability = card.abilities.iter().find(|ability| ability.program.operations.iter().any(|op| matches!(op, Operation::EmitRestriction { kind, .. } if *kind == restriction))).unwrap();
        assert!(
            ability
                .static_selector
                .as_ref()
                .is_some_and(crate::StaticPermanentSelector::attached_to_source)
                || !ability.spec.effects.is_empty()
        );
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}

#[test]
fn blocker_union_and_negation_preserve_all_qualifiers() {
    use ir::ObjectFilter as F;
    let creature = F::CardType(CardType::Creature);
    let artifact = F::CardType(CardType::Artifact);
    let white: F =
        serde_json::from_value(serde_json::json!({"kind":"Color","args":"White"})).unwrap();
    let allowed = F::AnyOf(vec![
        F::AllOf(vec![artifact, creature.clone()]),
        F::AllOf(vec![creature.clone(), white]),
    ]);
    let restriction = F::Not(Box::new(allowed.clone()));
    assert_eq!(
        blockers_of(&mut Lowering::default(), &restriction).unwrap(),
        Rule::BlockableOnlyByArtifactOrColor(ManaColor::White)
    );
    let mut emitter = Emitter::default();
    Rule::BlockableOnlyByArtifactOrColor(ManaColor::White).emit(&mut emitter);
    let program = emitter.finish(ProgramKind::ContinuousContribution);
    assert_eq!(
        crate::decode_static_operation(&program),
        Ok(
            crate::StaticOperation::BlockableOnlyByPermanentTypesOrColor {
                permanent_types: vec![PermanentType::Artifact, PermanentType::Creature],
                color: ManaColor::White
            }
        )
    );
    let nonwall = F::AllOf(vec![creature, F::Not(Box::new(F::Subtype(SubType::Wall)))]);
    assert_eq!(
        blockers_of(&mut Lowering::default(), &nonwall).unwrap(),
        Rule::BlockableOnlyByWalls
    );
    for bad in [
        allowed,
        F::Not(Box::new(F::AnyOf(vec![]))),
        F::AllOf(vec![nonwall, F::Tapped]),
    ] {
        assert!(blockers_of(&mut Lowering::default(), &bad).is_err());
    }
}

#[test]
fn attached_blocker_union_compiles_with_selector_and_catalog() {
    let mut source = crate::oracle_node::tests::probe_source(
        "Enchantment — Aura",
        "Enchant creature\nEnchanted creature can't be blocked except by artifact creatures and/or white creatures.",
    );
    source.keywords = vec!["Enchant".into()];
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, card) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{card:?}");
    let card = card.unwrap();
    assert!(card.abilities.iter().any(|ability| {
        ability
            .static_selector
            .as_ref()
            .is_some_and(crate::StaticPermanentSelector::attached_to_source)
            && crate::decode_static_operation(&ability.program)
                == Ok(
                    crate::StaticOperation::BlockableOnlyByPermanentTypesOrColor {
                        permanent_types: vec![PermanentType::Artifact, PermanentType::Creature],
                        color: ManaColor::White,
                    },
                )
    }));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn nonwall_blocker_restriction_selects_the_source() {
    let mut source = crate::oracle_node::tests::probe_source(
        "Creature — Insect",
        "Cumulative upkeep {1}\nThis creature can't be blocked by non-Wall creatures.",
    );
    source.power = Some("2".into());
    source.toughness = Some("2".into());
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, card) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{card:?}");
    let card = card.unwrap();
    assert!(
        card.abilities
            .iter()
            .any(|ability| crate::decode_static_operation(&ability.program)
                == Ok(crate::StaticOperation::BlockableOnlyByWalls)
                && ability
                    .static_selector
                    .as_ref()
                    .is_some_and(
                        |selector| selector.object_relation == crate::StaticObjectRelation::Source
                    ))
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn controller_change_restriction_binds_the_effect_controller() {
    let accepted = ir::RuleChange::CantGainControl(ir::PlayerSet::OthersThan(
        ir::PlayerRef::AbilityController,
    ));
    assert_eq!(
        lower(&mut Lowering::default(), &accepted).unwrap(),
        Rule::CantGainControlByOthers
    );
    let other_player =
        ir::RuleChange::CantGainControl(ir::PlayerSet::OthersThan(ir::PlayerRef::Active));
    assert!(lower(&mut Lowering::default(), &other_player).is_err());
    let everyone = ir::RuleChange::CantGainControl(ir::PlayerSet::All);
    assert!(lower(&mut Lowering::default(), &everyone).is_err());
}

#[test]
fn a_resolved_effect_that_assigns_damage_as_unblocked_compiles() {
    let rules = crate::default_ruleset().unwrap();
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let input = serde_json::from_value(serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000cb92",
        "name": "Damage Witness", "layout": "normal", "mana_cost": "{2}",
        "type_line": "Instant",
        "oracle_text": "You may have creatures you control assign their combat damage this turn \
                        as though they weren't blocked."
    }))
    .unwrap();
    let (_, card) = grammar.compile_with_path(&input, &rules);
    assert!(card.is_ok(), "{card:?}");
}
