use super::*;

#[test]
fn a_public_trigger_choice_supplies_the_live_attack_defender() {
    use vizier_rules::{DecisionKind, ProposalKind, SelectorKind, ValueType};
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    for (id, name, cost, types, text, power, toughness) in [
        (
            "1b3ae9c3-1940-4fb8-a47c-2d9e1790f4a3",
            "Triarch Stalker",
            "{3}{B}{B}",
            "Artifact Creature — Necron",
            "Targeting Relay — At the beginning of combat on your turn, choose an opponent.\nCreatures attacking the last chosen player have menace.",
            "4",
            "5",
        ),
        (
            "d39df714-bd0b-4de8-b9df-55713bab7f35",
            "Beckoning Will-o'-Wisp",
            "{2}{W}",
            "Creature — Spirit",
            "Flying\nLure the Unwary — At the beginning of combat on your turn, choose an opponent.\nCreatures attacking the last chosen player get +1/+0.",
            "1",
            "3",
        ),
    ] {
        let source: crate::CardSource = serde_json::from_value(serde_json::json!({
            "oracle_id": id, "name": name, "layout": "normal", "mana_cost": cost,
            "type_line": types, "oracle_text": text, "power": power, "toughness": toughness,
            "keywords": []
        }))
        .unwrap();
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert_eq!(path, crate::oracle_node::CompilePath::Node, "{result:?}");
        let card = result.unwrap();
        let program = card
            .abilities
            .iter()
            .map(|a| &a.program)
            .find(|p| p.kind == ProgramKind::TriggerResolution)
            .unwrap();
        assert!(vizier_rules::choice_prefix::staged_sequence(program));
        let [
            Operation::Select {
                out: options,
                selector: SelectorKind::OpponentChoiceOptions,
                ..
            },
            Operation::Choose {
                out,
                kind: DecisionKind::Player,
                options: offered,
                maximum: 1,
                ..
            },
            Operation::ProposeEvent {
                kind: ProposalKind::RecordChosenValue,
                inputs,
            },
            Operation::Return,
        ] = program.operations.as_slice()
        else {
            panic!("expected an opponent choice and its record: {program:?}");
        };
        assert_eq!(options, offered);
        assert_eq!(inputs[0].value_type, ValueType::Object);
        assert!(program.parameters.contains(&inputs[0]));
        assert_eq!(inputs[1], *out);
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
        let grants = catalog
            .abilities
            .iter()
            .flat_map(|a| &a.static_contributions)
            .filter(|c| {
                c.selector.object_filter == Some(StaticObjectFilter::AttackingLastChosenPlayer)
            })
            .collect::<Vec<_>>();
        assert_eq!(grants.len(), 1);
        assert_eq!(grants[0].selector.controller, StaticControllerScope::Any);
        assert_eq!(
            grants[0].selector.permanent_types,
            [catalog.registries.card_types.id_for("Creature").unwrap()]
        );
    }
}

#[test]
fn a_chosen_player_defender_requires_the_correct_binding_and_defender_kind() {
    use super::super::chosen::LastPlayer;
    let player = ir::PlayerSet::One(ir::PlayerRef::Chosen);
    let attack = |defender| ir::ObjectFilter::AttackingDefender(Box::new(defender));
    let direct = attack(ir::AttackDefenders::Players(player.clone()));
    let indirect = attack(ir::AttackDefenders::PlayersAndPlaneswalkers(player));
    let mut lowering = Lowering::default();
    assert!(Atoms::default().add(&mut lowering, &direct, false).is_err());
    lowering.last_player = LastPlayer::Reader;
    assert!(
        Atoms::default()
            .add(&mut lowering, &indirect, false)
            .is_err()
    );
    assert!(Atoms::default().add(&mut lowering, &direct, true).is_err());
    let mut atoms = Atoms::default();
    atoms.add(&mut lowering, &direct, false).unwrap();
    assert!(atoms.add(&mut lowering, &direct, false).is_err());
}

#[test]
fn toxic_family_is_a_deferred_keyword_grant_with_a_separate_guard() {
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"06d219ff-0083-4c2a-b5b3-2b84bb58f57e", "name":"Skrelv's Hive",
        "layout":"normal", "mana_cost":"{1}{W}", "type_line":"Enchantment",
        "colors":["W"], "keywords":["Corrupted"],
        "oracle_text":"At the beginning of your upkeep, you lose 1 life and create a 1/1 colorless Phyrexian Mite artifact creature token with toxic 1 and \"This token can't block.\"\nCorrupted — As long as an opponent has three or more poison counters, creatures you control with toxic have lifelink."
    }))
    .unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, crate::oracle_node::CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    let mut grants = catalog
        .abilities
        .iter()
        .flat_map(|ability| &ability.static_contributions)
        .filter(|entry| entry.selector.object_filter == Some(StaticObjectFilter::HasToxic));
    let grant = grants.next().unwrap();
    assert!(grants.next().is_none());
    assert!(grant.condition.is_some());
    assert!(grant.selector.predicate.is_none());
    assert_eq!(
        grant.selector.controller,
        vizier_content_magic::StaticControllerScope::SourceController
    );
    assert_eq!(
        grant.selector.permanent_types,
        [catalog.registries.card_types.id_for("Creature").unwrap()]
    );
}

#[test]
fn toxic_family_does_not_become_a_negative_or_duplicate_atom() {
    let toxic = ir::ObjectFilter::HasKeywordFamily(ir::KeywordFamily::Toxic);
    let mut atoms = Atoms::default();
    let mut lowering = Lowering::default();
    assert!(atoms.add(&mut lowering, &toxic, true).is_err());
    let mut lowering = Lowering::default();
    atoms.add(&mut lowering, &toxic, false).unwrap();
    assert!(atoms.add(&mut lowering, &toxic, false).is_err());
}

#[test]
fn ghostly_flame_normal_compilation_decodes_damage_override() {
    use crate::oracle_node::CompilePath;
    use vizier_content_magic::{ManaColor, StaticRestriction, decode_static_restriction};
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"6a461ca3-7923-4df4-9f15-4072545da117", "name":"Ghostly Flame",
        "layout":"normal", "mana_cost":"{B}{R}", "type_line":"Enchantment", "colors":["B","R"],
        "oracle_text":"Black and/or red permanents and spells are colorless sources of damage."
    }))
    .unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, card) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{card:?}");
    let card = card.unwrap();
    assert!(card.abilities.iter().any(|ability| matches!(
        decode_static_restriction(&ability.program),
        Ok(StaticRestriction::DamageSourceColorOverride { colors })
            if colors.contains(&ManaColor::Black) && colors.contains(&ManaColor::Red) && colors.len() == 2
    )));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn attached_two_quoted_abilities_bind_distinct_companions() {
    use crate::oracle_node::CompilePath;
    use vizier_content_magic::{StaticOperation, decode_static_operation};
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let mut source = super::super::tests::probe_source(
        "Enchantment — Aura",
        "Enchant creature\nWhen this Aura enters, draw two cards.\nEnchanted creature has \"You have no maximum hand size\" and \"Whenever this creature attacks, if you have ten or more cards in hand, it gets +10/+10 until end of turn.\"",
    );
    source.keywords = vec!["Enchant".into()];
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let ordinals: Vec<_> = card
        .abilities
        .iter()
        .filter_map(|ability| {
            if let Ok(StaticOperation::GrantAbility { ordinal, .. }) =
                decode_static_operation(&ability.program)
            {
                Some(ordinal)
            } else {
                None
            }
        })
        .collect();
    assert_eq!(ordinals.len(), 2);
    assert_ne!(ordinals[0], ordinals[1]);
    let first = card
        .abilities
        .iter()
        .find(|ability| !ability.intrinsic && ability.ordinal == ordinals[0])
        .unwrap();
    assert_eq!(
        crate::decode_static_restriction(&first.program),
        Ok(crate::StaticRestriction::MaximumHandSize {
            player: crate::StaticPlayerReference::SourceController,
            maximum: crate::MaximumHandSize::Unlimited,
        })
    );
    let second = card
        .abilities
        .iter()
        .find(|ability| !ability.intrinsic && ability.ordinal == ordinals[1])
        .unwrap();
    assert!(
        second
            .condition_program
            .as_ref()
            .unwrap()
            .operations
            .iter()
            .any(|operation| matches!(
                operation,
                Operation::Query {
                    kind: vizier_rules::QueryKind::PlayerHandSize,
                    ..
                }
            ))
    );
    assert!(
        second
            .condition_program
            .as_ref()
            .unwrap()
            .operations
            .iter()
            .any(|operation| matches!(operation, Operation::ConstInt { value: 10, .. }))
    );
    assert!(second.continuous_programs.iter().any(|program| matches!(
        decode_static_operation(program),
        Ok(StaticOperation::ModifyCapturedPowerToughness { .. }
            | StaticOperation::ModifyConstantPowerToughness {
                power: 10,
                toughness: 10,
                ..
            })
    )));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(rendered.is_complete(), "{:?}", rendered.errors);
    assert_eq!(
        rendered.plain_text(&catalog).unwrap(),
        "Enchant creature\nWhen this Aura enters, draw two cards.\nEnchanted creature has \"You have no maximum hand size\" and \"Whenever this creature attacks, if you have ten or more cards in hand, it gets +10/+10 until end of turn.\""
    );
}

#[test]
fn attached_grant_refuses_a_hand_adjustment() {
    let ability: ir::Ability = serde_json::from_value(serde_json::json!({
        "kind":"Static", "args": {"kind":"Ordinary",
            "affected":{"Players":{"kind":"One","args":{"kind":"AbilityController"}}},
            "changes":[{"kind":"PlayerRule","args":{"HandSize":{"Adjust":{"kind":"Constant","args":1}}}}]}
    })).unwrap();
    // Two grants of one adjustment count twice, but the hand size reads each
    // rule of a permanent once.
    assert!(super::super::attachment::lower_granted(&mut Lowering::default(), &ability).is_err());
    let mut dynamic = ability;
    let ir::Ability::Static { changes, .. } = &mut dynamic else {
        unreachable!()
    };
    changes[0] = ir::Change::PlayerRule(ir::PlayerRule::HandSize(ir::HandSizeRule::Adjust(
        ir::Expr::AnnouncedX,
    )));
    assert!(super::super::attachment::lower_granted(&mut Lowering::default(), &dynamic).is_err());
}

#[test]
fn mechanic_grant_phasing_preserves_attached_subject() {
    use crate::oracle_node::CompilePath;
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let mut source = super::super::tests::probe_source(
        "Enchantment — Aura",
        "Enchant artifact or creature\nEnchanted permanent has phasing.",
    );
    source.keywords = vec!["Enchant".into()];
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let ability = card
        .abilities
        .iter()
        .find(|ability| {
            ability
                .referenced_keywords()
                .any(|keyword| keyword == GrantedKeyword::Phasing)
        })
        .unwrap();
    assert!(
        ability
            .static_selector
            .as_ref()
            .unwrap()
            .attached_to_source()
    );
    assert!(
        !vizier_content_magic::decode_static_operations(&ability.program)
            .unwrap()
            .is_empty()
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn mechanic_grant_riot_preserves_nontoken_selector_and_companion() {
    use crate::oracle_node::CompilePath;
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let source = super::super::tests::probe_source(
        "Enchantment",
        "Nontoken creatures you control have riot.",
    );
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let grant = card
        .abilities
        .iter()
        .find(|ability| {
            matches!(
                vizier_content_magic::decode_static_operation(&ability.program),
                Ok(vizier_content_magic::StaticOperation::GrantAbility { .. })
            )
        })
        .unwrap();
    assert!(grant.intrinsic);
    assert!(card.abilities.iter().any(|ability| !ability.intrinsic
        && vizier_content_magic::riot::decode(&ability.program)
            == Some(vizier_content_magic::StaticOperation::Riot)));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    assert!(catalog.registries.keywords.id_for("Haste").is_some());
    let grant = catalog.ability(catalog.faces[0].abilities[0]).unwrap();
    let selector = &grant.static_contributions[0].selector;
    assert_eq!(selector.object_relation, StaticObjectRelation::Nontoken);
    assert_eq!(selector.controller, StaticControllerScope::SourceController);
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn mechanic_grant_outlast_binds_the_affected_creature() {
    use crate::oracle_node::CompilePath;
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let source = super::super::tests::probe_source(
        "Enchantment",
        "Other Sliver creatures you control have outlast {2}.",
    );
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let grant = card
        .abilities
        .iter()
        .find(|ability| {
            matches!(
                vizier_content_magic::decode_static_operation(&ability.program),
                Ok(vizier_content_magic::StaticOperation::GrantAbility { .. })
            )
        })
        .unwrap();
    assert!(grant.intrinsic);
    let companion = card
        .abilities
        .iter()
        .find(|ability| !ability.intrinsic)
        .unwrap();
    assert!(
        companion
            .program
            .operations
            .iter()
            .any(|operation| matches!(
                operation,
                Operation::ProposeEvent {
                    kind: vizier_rules::ProposalKind::CounterChange,
                    ..
                }
            ))
    );
    assert_eq!(companion.mechanic_id, "keyword.outlast");
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    let grant = catalog.ability(catalog.faces[0].abilities[0]).unwrap();
    let selector = &grant.static_contributions[0].selector;
    assert_eq!(
        selector.object_relation,
        StaticObjectRelation::OtherThanSource
    );
    assert_eq!(selector.controller, StaticControllerScope::SourceController);
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn mechanic_grant_phasing_and_riot_refuse_parameters() {
    for mechanic in [ir::Mechanic::Phasing, ir::Mechanic::Riot] {
        for (amount, cost, filter) in [
            (Some(ir::Expr::Constant(1)), None, None),
            (None, Some(ir::Cost { parts: vec![] }), None),
            (None, None, Some(ir::ObjectFilter::Any)),
        ] {
            let ability = ir::Ability::Mechanic {
                mechanic,
                amount,
                cost,
                filter,
            };
            assert!(
                lower_change(
                    &mut Lowering::default(),
                    &ir::Change::GrantAbility(Box::new(ability))
                )
                .is_err()
            );
        }
    }
}

#[test]
fn static_banding_grant_emits_a_keyword_contribution() {
    use crate::oracle_node::CompilePath;
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let mut card = super::super::tests::probe_source(
        "Enchantment — Aura",
        "Enchant creature\nEnchanted creature has banding.",
    );
    card.keywords = vec!["Enchant".into()];
    let (path, result) = compiler.compile_with_path(&card, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let ability = card
        .abilities
        .iter()
        .find(|ability| {
            ability.program.operations.iter().any(|op| {
                matches!(
                    op,
                    Operation::EmitContribution {
                        kind: ContributionKind::GrantKeyword,
                        ..
                    }
                )
            })
        })
        .unwrap();
    assert!(
        ability
            .static_selector
            .as_ref()
            .unwrap()
            .attached_to_source()
    );
    assert!(
        ability
            .referenced_keywords()
            .any(|keyword| keyword == GrantedKeyword::Banding)
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn static_banding_refuses_mechanic_operands() {
    for ability in [
        ir::Ability::Mechanic {
            mechanic: ir::Mechanic::Banding,
            amount: Some(ir::Expr::Constant(1)),
            cost: None,
            filter: None,
        },
        ir::Ability::Mechanic {
            mechanic: ir::Mechanic::Banding,
            amount: None,
            cost: None,
            filter: Some(ir::ObjectFilter::Any),
        },
    ] {
        assert!(
            lower_change(
                &mut Lowering::default(),
                &ir::Change::GrantAbility(Box::new(ability))
            )
            .is_err()
        );
    }
}

#[test]
fn same_name_bands_requires_self_and_all_typed_operands() {
    use oracle_ir_grammar::model::mtg_types::CardType;
    let filter = ir::ObjectFilter::AllOf(vec![
        ir::ObjectFilter::CardType(CardType::Creature),
        ir::ObjectFilter::SharesNameWith(ir::ObjectRef::Source),
    ]);
    let mechanic = |filter, cost, amount| ir::Ability::Mechanic {
        mechanic: ir::Mechanic::BandsWithOthers,
        cost,
        amount,
        filter: Some(filter),
    };
    let ability = |subject, granted| ir::Ability::Static {
        kind: ir::StaticKind::Ordinary,
        affected: ir::EffectSubjects::Objects(ir::ObjectSet::One(subject)),
        changes: vec![ir::Change::GrantAbility(Box::new(granted))],
    };
    let self_grant = ability(ir::ObjectRef::Source, mechanic(filter.clone(), None, None));
    let mut lowering = Lowering::default();
    lowering.source_creature = true;
    let super::super::NodeAbility::Static(node) =
        lower_static(&mut lowering, &self_grant, None).unwrap()
    else {
        panic!("expected static contribution");
    };
    let contribution = node.contribution.unwrap();
    assert_eq!(
        contribution.selector.object_relation,
        StaticObjectRelation::Source
    );
    assert_eq!(contribution.keywords, [GrantedKeyword::BandsWithOther]);
    assert!(node.program.operations.iter().any(|op| matches!(
        op,
        Operation::EmitContribution {
            kind: ContributionKind::GrantKeyword,
            ..
        }
    )));

    let reversed = ir::ObjectFilter::AllOf(vec![
        ir::ObjectFilter::SharesNameWith(ir::ObjectRef::Source),
        ir::ObjectFilter::CardType(CardType::Creature),
    ]);
    assert!(
        lower_static(
            &mut lowering,
            &ability(ir::ObjectRef::Source, mechanic(reversed, None, None)),
            None,
        )
        .is_ok()
    );

    let wrong_filter = ir::ObjectFilter::AllOf(vec![
        ir::ObjectFilter::CardType(CardType::Creature),
        ir::ObjectFilter::SharesNameWith(ir::ObjectRef::EventSubject),
    ]);
    let extra_filter = ir::ObjectFilter::AllOf(vec![
        ir::ObjectFilter::CardType(CardType::Creature),
        ir::ObjectFilter::SharesNameWith(ir::ObjectRef::Source),
        ir::ObjectFilter::Token,
    ]);
    let literal = ir::ObjectFilter::AllOf(vec![
        ir::ObjectFilter::CardType(CardType::Creature),
        ir::ObjectFilter::Name("Different name".into()),
    ]);
    for granted in [
        mechanic(wrong_filter, None, None),
        mechanic(extra_filter, None, None),
        mechanic(literal, None, None),
        mechanic(filter.clone(), Some(ir::Cost { parts: vec![] }), None),
        mechanic(filter.clone(), None, Some(ir::Expr::Constant(1))),
    ] {
        assert!(
            lower_static(
                &mut lowering,
                &ability(ir::ObjectRef::Source, granted),
                None,
            )
            .is_err()
        );
    }
    assert!(
        lower_static(
            &mut Lowering::default(),
            &ability(ir::ObjectRef::EventSubject, mechanic(filter, None, None)),
            None,
        )
        .is_err()
    );
}

#[test]
fn attached_multicolored_protection_has_a_contribution() {
    use crate::oracle_node::CompilePath;
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let mut card = super::super::tests::probe_source(
        "Enchantment — Aura",
        "Enchant creature\nEnchanted creature has protection from multicolored.",
    );
    // The granted keyword belongs to the enchanted creature.
    card.keywords = vec!["Enchant".into()];
    let (path, result) = compiler.compile_with_path(&card, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let ability = card
        .abilities
        .iter()
        .find(|ability| {
            ability.program.operations.iter().any(|op| {
                matches!(
                    op,
                    Operation::EmitContribution {
                        kind: ContributionKind::ProtectionFromMulticolored,
                        ..
                    }
                )
            })
        })
        .unwrap();
    assert!(
        ability
            .static_selector
            .as_ref()
            .unwrap()
            .attached_to_source()
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn multicolored_protection_checks_quality_operands() {
    let quality = |comparison, value| ir::Protection::Objects {
        kind: ir::ObjectKind::Any,
        filter: ir::ObjectFilter::Property {
            property: ir::Property::ColorCount,
            test: ir::NumberTest::Compare {
                comparison,
                value: ir::Expr::Constant(value),
            },
        },
    };
    assert!(keyword::multicolored_protection(&quality(
        ir::Comparison::Greater,
        1
    )));
    assert!(!keyword::multicolored_protection(&quality(
        ir::Comparison::GreaterOrEqual,
        1
    )));
    assert!(!keyword::multicolored_protection(&quality(
        ir::Comparison::Greater,
        2
    )));
}

#[test]
fn attached_flying_rule_companion_preserves_host_and_keyword() {
    let ability = ir::Ability::Static {
        kind: ir::StaticKind::Ordinary,
        affected: ir::EffectSubjects::Objects(ir::ObjectSet::One(ir::ObjectRef::AttachedTo(
            Box::new(ir::ObjectRef::Source),
        ))),
        changes: vec![
            ir::Change::GrantKeyword(ir::Keyword::Flying),
            ir::Change::Rule(ir::RuleChange::Prohibit(ir::ObjectAction::Block(
                ir::ObjectFilter::Not(Box::new(ir::ObjectFilter::AllOf(vec![
                    ir::ObjectFilter::CardType(
                        oracle_ir_grammar::model::mtg_types::CardType::Creature,
                    ),
                    ir::ObjectFilter::HasKeyword(ir::Keyword::Flying),
                ]))),
            ))),
        ],
    };
    let mut lowering = Lowering::default();
    let result = lower_static(&mut lowering, &ability, Some(PermanentType::Creature)).unwrap();
    let super::super::NodeAbility::Group(group) = result else {
        panic!("group");
    };
    let [flying, block] = group.parts.as_slice() else {
        panic!("one part for each change");
    };
    let super::super::NodeAbility::Static(flying) = &flying.ability else {
        panic!("static");
    };
    let selected = flying.contribution.as_ref().unwrap();
    assert!(selected.selector.attached_to_source());
    assert_eq!(selected.selector.permanent_types, [PermanentType::Creature]);
    assert_eq!(selected.keywords, [GrantedKeyword::Flying]);
    let super::super::NodeAbility::Static(block) = &block.ability else {
        panic!("static");
    };
    let grant = block.grant.as_ref().unwrap();
    assert_eq!(grant.selector, selected.selector);
    let super::super::NodeAbility::Static(companion) = &grant.granted.ability else {
        panic!("static companion");
    };
    assert!(
        companion
            .program
            .operations
            .iter()
            .any(|operation| matches!(
                operation,
                Operation::EmitRestriction {
                    kind: RestrictionKind::CanBlockOnlyFlying,
                    ..
                }
            ))
    );
    assert!(companion.effects.is_empty());
}

fn attached(changes: Vec<ir::Change>) -> ir::Ability {
    ir::Ability::Static {
        kind: ir::StaticKind::Ordinary,
        affected: ir::EffectSubjects::Objects(ir::ObjectSet::One(ir::ObjectRef::AttachedTo(
            Box::new(ir::ObjectRef::Source),
        ))),
        changes,
    }
}

#[test]
fn attached_ward_grants_recipient_trigger_with_exact_cost() {
    for amount in [1, 2] {
        let keyword: ir::Keyword = serde_json::from_value(serde_json::json!({
            "kind": "Ward", "args": {"parts": [{"Mana": [{"Generic": amount}]}]}
        }))
        .unwrap();
        let ability = attached(vec![ir::Change::GrantKeyword(keyword.clone())]);
        let node = lower_static(
            &mut Lowering::default(),
            &ability,
            Some(PermanentType::Artifact),
        )
        .unwrap();
        let super::super::NodeAbility::Static(node) = node else {
            panic!("static")
        };
        let grant = node.grant.unwrap();
        assert!(grant.selector.attached_to_source());
        assert_eq!(grant.selector.permanent_types, [PermanentType::Artifact]);
        let super::super::NodeAbility::Triggered(trigger) = grant.granted.ability else {
            panic!("trigger")
        };
        assert_eq!(trigger.trigger.spec.subject, crate::TriggerSubject::Source);
        assert_eq!(
            trigger.trigger.spec.controller_scope,
            crate::TriggerControllerScope::OpponentOfSourceController
        );
        let payment = trigger.trigger.spec.resolution_payment.as_ref().unwrap();
        assert_eq!(payment.payer, crate::TriggerPlayer::SubjectController);
        assert_eq!(payment.effect_on, crate::ResolutionPaymentOutcome::Declined);
        assert_eq!(
            payment.cost,
            crate::ResolutionPaymentCostSpec::Fixed(crate::ManaCostExpr {
                symbols: vec![crate::ManaSymbol::Generic(amount)],
            })
        );
        let declared = keyword::declared(&mut Lowering::default(), &keyword).unwrap();
        let super::super::NodeAbility::Group(group) = declared else {
            panic!("keyword")
        };
        let super::super::NodeAbility::Triggered(printed) = &group.parts[0].ability else {
            panic!("trigger")
        };
        assert_eq!(
            trigger.trigger.spec.resolution_payment,
            printed.trigger.spec.resolution_payment
        );
        assert_eq!(trigger.body.program, printed.body.program);
    }
}

#[test]
fn attached_ward_rejects_unsupported_cost_and_host() {
    let keyword: ir::Keyword = serde_json::from_value(serde_json::json!({
        "kind": "Ward", "args": {"parts": []}
    }))
    .unwrap();
    let ability = attached(vec![ir::Change::GrantKeyword(keyword)]);
    assert!(
        lower_static(
            &mut Lowering::default(),
            &ability,
            Some(PermanentType::Creature)
        )
        .is_err()
    );
    let valid: ir::Keyword = serde_json::from_value(serde_json::json!({
        "kind": "Ward", "args": {"parts": [{"Mana": [{"Generic": 1}]}]}
    }))
    .unwrap();
    assert!(
        lower_static(
            &mut Lowering::default(),
            &attached(vec![ir::Change::GrantKeyword(valid)]),
            None
        )
        .is_err()
    );
}

#[test]
fn battlefield_ward_binds_one_companion_to_each_recipient() {
    let source = super::super::tests::probe_source(
        "Creature",
        "Each legendary permanent you control has ward {2}.",
    );
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    let card = result.unwrap_or_else(|error| panic!("{path:?}: {error:?}"));
    let companion = card
        .abilities
        .iter()
        .find(|ability| !ability.intrinsic)
        .expect("companion trigger");
    let trigger = companion.spec.trigger.as_ref().expect("ward trigger");
    assert_eq!(trigger.event, crate::TriggerEventKind::BecomesTarget);
    assert_eq!(trigger.subject, crate::TriggerSubject::Source);
}

#[test]
fn attached_ward_compiles_in_normal_mode() {
    use crate::oracle_node::CompilePath;
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    for (host, cost) in [("creature", 2), ("artifact you control", 1)] {
        let text = format!(
            "Enchant {host}\nEnchanted {} has ward {{{cost}}}.",
            if cost == 1 { "permanent" } else { "creature" }
        );
        let mut card = super::super::tests::probe_source("Enchantment — Aura", &text);
        card.keywords = vec!["Enchant".into()];
        let (path, result) = compiler.compile_with_path(&card, &rules);
        assert_eq!(path, CompilePath::Node, "{text}: {result:?}");
        let card = result.unwrap();
        assert!(card.abilities.iter().any(
            |ability| !ability.intrinsic && ability.spec.kind == crate::AbilityKind::Triggered
        ));
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}

#[test]
fn static_control_companions_keep_recipient_and_layers() {
    let ability = attached(vec![
        ir::Change::SetController(ir::PlayerRef::AbilityController),
        ir::Change::Pump {
            power: ir::Expr::Constant(2),
            toughness: ir::Expr::Constant(2),
        },
        ir::Change::GrantKeyword(ir::Keyword::Flying),
    ]);
    let node = lower_static(
        &mut Lowering::default(),
        &ability,
        Some(PermanentType::Creature),
    )
    .unwrap();
    let super::super::NodeAbility::Group(group) = node else {
        panic!("group")
    };
    assert_eq!(group.parts.len(), 2);
    let mut kinds = Vec::new();
    for part in &group.parts {
        let super::super::NodeAbility::Static(node) = &part.ability else {
            panic!("static")
        };
        let selector = &node.contribution.as_ref().unwrap().selector;
        assert!(selector.attached_to_source());
        assert_eq!(selector.permanent_types, [PermanentType::Creature]);
        assert_eq!(selector.controller, StaticControllerScope::Any);
        kinds.extend(node.program.operations.iter().filter_map(|op| {
            if let Operation::EmitContribution { kind, .. } = op {
                Some(*kind)
            } else {
                None
            }
        }));
    }
    assert_eq!(
        kinds,
        [
            ContributionKind::SetController,
            ContributionKind::ModifyPowerToughness,
            ContributionKind::GrantKeyword
        ]
    );
}

#[test]
fn static_control_companions_refuse_an_unsupported_controller() {
    let pump = ir::Change::Pump {
        power: ir::Expr::Constant(1),
        toughness: ir::Expr::Constant(1),
    };
    let wrong = attached(vec![ir::Change::SetController(ir::PlayerRef::Active), pump]);
    assert!(
        lower_static(
            &mut Lowering::default(),
            &wrong,
            Some(PermanentType::Creature)
        )
        .is_err()
    );
}

#[test]
fn static_control_normal_compiles_and_links() {
    use super::super::{CompilePath, tests::probe_source};
    let mut source = probe_source(
        "Enchantment — Aura",
        "Enchant creature\nYou control enchanted creature.\nEnchanted creature gets +2/+2 and has flying.",
    );
    source.keywords = vec!["Enchant".into()];
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let selected: Vec<_> = card
        .abilities
        .iter()
        .filter(|a| a.static_selector.is_some())
        .collect();
    assert_eq!(selected.len(), 2);
    assert_eq!(selected[0].static_selector, selected[1].static_selector);
    assert!(selected[1].keywords.contains(&GrantedKeyword::Flying));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn static_control_base_keyword_and_added_subtype() {
    let ability: ir::Ability = serde_json::from_value(serde_json::json!({
        "kind": "Static", "args": {
            "kind": "Ordinary",
            "affected": {"Objects":{"kind":"One", "args":{"kind":"AttachedTo", "args":{"kind":"Source"}}}},
            "changes": [
                {"kind":"SetController", "args":{"kind":"AbilityController"}},
                {"kind":"SetBasePowerToughness", "args":{"power":{"kind":"Constant", "args":1}, "toughness":{"kind":"Constant", "args":1}}},
                {"kind":"GrantKeyword", "args":{"kind":"Deathtouch"}},
                {"kind":"Subtypes", "args":{"Add":["Assassin"]}}
            ]
        }
    })).unwrap();
    let node = lower_static(
        &mut Lowering::default(),
        &ability,
        Some(PermanentType::Creature),
    )
    .unwrap();
    let super::super::NodeAbility::Group(group) = node else {
        panic!("group")
    };
    assert_eq!(group.parts.len(), 2);
    let super::super::NodeAbility::Static(node) = &group.parts[1].ability else {
        panic!("static")
    };
    let kinds: Vec<_> = node
        .program
        .operations
        .iter()
        .filter_map(|op| {
            if let Operation::EmitContribution { kind, .. } = op {
                Some(*kind)
            } else {
                None
            }
        })
        .collect();
    assert_eq!(
        kinds,
        [
            ContributionKind::ChangeCardTypes,
            ContributionKind::SetBasePowerToughness,
            ContributionKind::GrantKeyword
        ]
    );
    assert!(
        node.contribution
            .as_ref()
            .unwrap()
            .selector
            .attached_to_source()
    );
}

#[test]
fn static_nonbasic_normal_compiles_and_links() {
    use super::super::{CompilePath, tests::probe_source};
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    for text in [
        "Nonbasic lands are Mountains.",
        "Nonbasic lands are Islands.",
    ] {
        let source = probe_source("Enchantment", text);
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert_eq!(path, CompilePath::Node, "{text}: {result:?}");
        let card = result.unwrap();
        assert!(
            card.abilities
                .iter()
                .any(
                    |ability| ability.program.operations.iter().any(|op| matches!(
                        op,
                        Operation::EmitContribution {
                            kind: ContributionKind::SetNonbasicLandType,
                            ..
                        }
                    ))
                )
        );
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}

#[test]
fn static_source_rules_are_separate_and_ordered() {
    let ability = ir::Ability::Static {
        kind: ir::StaticKind::Ordinary,
        affected: ir::EffectSubjects::Objects(ir::ObjectSet::One(ir::ObjectRef::Source)),
        changes: vec![
            ir::Change::Rule(ir::RuleChange::Prohibit(ir::ObjectAction::Block(
                ir::ObjectFilter::Any,
            ))),
            ir::Change::Rule(ir::RuleChange::Prohibit(ir::ObjectAction::BeBlocked(
                ir::ObjectFilter::Any,
            ))),
        ],
    };
    let node = lower_static(&mut Lowering::default(), &ability, None).unwrap();
    let super::super::NodeAbility::Group(group) = node else {
        panic!("group")
    };
    let kinds: Vec<_> = group
        .parts
        .iter()
        .flat_map(|part| {
            let super::super::NodeAbility::Static(node) = &part.ability else {
                panic!("static")
            };
            node.program.operations.iter().filter_map(|op| {
                if let Operation::EmitRestriction { kind, .. } = op {
                    Some(*kind)
                } else {
                    None
                }
            })
        })
        .collect();
    assert_eq!(kinds.len(), 2);
    assert_ne!(kinds[0], kinds[1]);
}

#[test]
fn static_nonbasic_land_type_refuses_extra_filter() {
    use oracle_ir_grammar::model::mtg_types::{CardType, SuperType};
    let filter = ir::ObjectFilter::AllOf(vec![
        ir::ObjectFilter::CardType(CardType::Land),
        ir::ObjectFilter::Not(Box::new(ir::ObjectFilter::Supertype(SuperType::Basic))),
    ]);
    let affected = |filter| {
        ir::EffectSubjects::Objects(ir::ObjectSet::Zone {
            scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
            kind: ir::ObjectKind::Permanent,
            filter,
        })
    };
    assert!(nonbasic_lands(&affected(filter.clone())));
    let qualified = affected(ir::ObjectFilter::AllOf(vec![
        filter,
        ir::ObjectFilter::Tapped,
    ]));
    assert!(!nonbasic_lands(&qualified));
    let ability = ir::Ability::Static {
        kind: ir::StaticKind::Ordinary,
        affected: qualified,
        changes: vec![ir::Change::Pump {
            power: ir::Expr::Constant(1),
            toughness: ir::Expr::Constant(1),
        }],
    };
    // The general selector keeps the type line and the extra filter.
    let super::super::NodeAbility::Static(node) =
        lower_static(&mut Lowering::default(), &ability, None).unwrap()
    else {
        panic!("static ability")
    };
    let selector = node.contribution.expect("contribution").selector;
    let mut tapped = selector.tapped == Some(true);
    let mut nonbasic = false;
    let predicate = selector.predicate.expect("predicate").predicate;
    predicate.visit(&mut |part| {
        tapped |= *part == vizier_rules::ObjectPredicate::Tapped;
        nonbasic |= matches!(
            part,
            vizier_rules::ObjectPredicate::Not(member)
                if matches!(**member, vizier_rules::ObjectPredicate::Supertype(_))
        );
    });
    assert!(tapped && nonbasic, "{predicate:?}");
}

#[test]
fn battlefield_grant_compiles_to_recipient_selector_and_companion() {
    use super::super::{CompilePath, tests::probe_source};
    let source = probe_source(
        "Enchantment",
        "All artifacts have \"At the beginning of your upkeep, sacrifice this artifact unless you pay {2}.\"",
    );
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let (selector, ordinal) = card
        .abilities
        .iter()
        .flat_map(|a| &a.spec.effects)
        .find_map(|effect| {
            if let EffectSpec::StaticGrantAbility {
                selector,
                granted_ability_ordinal,
            } = effect
            {
                Some((selector, *granted_ability_ordinal))
            } else {
                None
            }
        })
        .expect("artifact grant");
    assert_eq!(selector.permanent_types, [PermanentType::Artifact]);
    assert_eq!(selector.object_relation, StaticObjectRelation::Any);
    assert!(
        card.abilities
            .iter()
            .any(|ability| ability.ordinal == ordinal
                && !ability.intrinsic
                && ability.spec.trigger.is_some())
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn battlefield_grant_keeps_other_permanents_and_controller() {
    use super::super::{CompilePath, tests::probe_source};
    let source = probe_source(
        "Enchantment",
        "Other permanents you control have \"{T}: Add one mana of any color.\"",
    );
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let selector = card
        .abilities
        .iter()
        .flat_map(|ability| &ability.spec.effects)
        .find_map(|effect| {
            if let EffectSpec::StaticGrantAbility { selector, .. } = effect {
                Some(selector)
            } else {
                None
            }
        })
        .unwrap();
    assert_eq!(selector.permanent_types, PermanentType::ALL);
    assert_eq!(
        selector.object_relation,
        StaticObjectRelation::OtherThanSource
    );
    assert_eq!(
        selector.controller,
        crate::StaticControllerScope::SourceController
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn battlefield_grants_of_one_line_each_bind_a_companion() {
    let ability: ir::Ability = serde_json::from_value(serde_json::json!({
        "kind":"Static", "args":{
            "kind":"Ordinary",
            "affected":{"Objects":{"kind":"Zone","args":{
                "filter":{"kind":"CardType","args":"Artifact"},
                "kind":"Permanent","scope":{"Shared":"Battlefield"}
            }}},
            "changes":[
                {"kind":"GrantAbility","args":{"kind":"Activated","args":{
                    "announcement":{"modes":null,"targets":[]},
                    "body":{"instructions":[{"kind":"Effect","args":{
                        "operation":{"kind":"AddMana","args":{
                            "mana":{"Amount":{"amount":{"kind":"Constant","args":1},"color":"Green"}},
                            "players":{"kind":"One","args":{"kind":"AbilityController"}},"restriction":null
                        }},"result":u32::MAX
                    }}]},
                    "cost":{"parts":["TapSymbol"]},
                    "limits":{"activators":null,"condition":null,"keyword":null,"modifiers":[],"once":false,"once_each_turn":false,"sorcery":false},
                    "origin":"Ordinary"
                }}}
            ]
        }
    })).unwrap();
    let ir::Ability::Static {
        kind,
        affected,
        changes,
    } = ability
    else {
        panic!("static");
    };
    let repeated = |count| ir::Ability::Static {
        kind: kind.clone(),
        affected: affected.clone(),
        changes: std::iter::repeat_n(changes[0].clone(), count).gather(),
    };
    // Rules 113.2c and 613.1f: each grant is a separate instance.
    let super::super::NodeAbility::Static(node) =
        lower_static(&mut Lowering::default(), &repeated(2), None).unwrap()
    else {
        panic!("one static ability");
    };
    let grant = node.grant.expect("granted ability");
    assert_eq!(grant.preceding.len(), 1);
    assert_eq!(grant.preceding[0], grant.granted);
    assert_eq!(
        grant.selector.permanent_types,
        vec![crate::PermanentType::Artifact]
    );
    assert!(node.contribution.is_none());
    assert!(node.effects.is_empty());
    // One ability holds a fixed number of granted abilities.
    let mut lowering = Lowering::default();
    let over = crate::compiler_ability_grant::MAXIMUM_GRANTS + 1;
    assert!(lower_static(&mut lowering, &repeated(over), None).is_err());
    let gap = NodeCapability::Engine("more granted abilities than one ability holds");
    assert!(
        lowering
            .into_refusals()
            .iter()
            .any(|refusal| refusal.capability == gap)
    );
}

#[test]
fn shared_static_rules_compile_with_live_source_metadata() {
    use crate::oracle_node::CompilePath;
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    for (text, restriction, contribution) in [
        (
            "Players play with their hands revealed.",
            Some(RestrictionKind::PlayersPlayWithHandsRevealed),
            None,
        ),
        (
            "Creature spells you control can't be countered.",
            Some(RestrictionKind::ControllerCreatureSpellsCantBeCountered),
            None,
        ),
        (
            "All Mountains are Plains.",
            None,
            Some(ContributionKind::SetBasicLandType),
        ),
    ] {
        let source = super::super::tests::probe_source("Enchantment", text);
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert_eq!(path, CompilePath::Node, "{text}: {result:?}");
        let card = result.unwrap();
        let ability = card
            .abilities
            .iter()
            .find(|ability| {
                ability.program.operations.iter().any(|operation| {
                    if let Operation::EmitRestriction { kind, .. } = operation {
                        Some(*kind) == restriction
                    } else if let Operation::EmitContribution { kind, .. } = operation {
                        Some(*kind) == contribution
                    } else {
                        false
                    }
                })
            })
            .expect("static rule program");
        assert_eq!(ability.spec.active_zones, [crate::AbilityZone::Battlefield]);
        if contribution.is_some() {
            let selector = ability.static_selector.as_ref().expect("land selector");
            assert_eq!(selector.permanent_types, [PermanentType::Land]);
            assert_eq!(selector.subtypes, ["Mountain"]);
            assert_eq!(selector.controller, StaticControllerScope::Any);
        }
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}

#[test]
fn shared_static_rules_refuse_wrong_operands() {
    let hand = |zone, audience| {
        ir::Change::PlayerRule(ir::PlayerRule::Visibility {
            audience,
            objects: ir::ObjectSet::Zone {
                scope: ir::ZoneScope::Players {
                    players: ir::PlayerSet::One(ir::PlayerRef::Affected),
                    zone,
                },
                kind: ir::ObjectKind::Card,
                filter: ir::ObjectFilter::Any,
            },
        })
    };
    for change in [
        hand(ir::EventZone::Graveyard, ir::VisibilityAudience::Everyone),
        hand(ir::EventZone::Hand, ir::VisibilityAudience::AffectedPlayer),
    ] {
        assert!(
            super::super::library_access::player_rules(
                &mut Lowering::default(),
                &ir::PlayerSet::All,
                &[change]
            )
            .is_err()
        );
    }
    let stack = |controller| ir::Ability::Static {
        kind: ir::StaticKind::Ordinary,
        affected: ir::EffectSubjects::Objects(ir::ObjectSet::Zone {
            scope: ir::ZoneScope::Shared(ir::EventZone::Stack),
            kind: ir::ObjectKind::Spell,
            filter: ir::ObjectFilter::AllOf(vec![
                ir::ObjectFilter::CardType(oracle_ir_grammar::model::mtg_types::CardType::Creature),
                ir::ObjectFilter::ControlledBy(controller),
            ]),
        }),
        changes: vec![ir::Change::Rule(ir::RuleChange::Prohibit(
            ir::ObjectAction::Counter,
        ))],
    };
    // Without "you control" the rule covers the spells of each player.
    let super::super::NodeAbility::Static(node) =
        lower_static(&mut Lowering::default(), &stack(ir::PlayerSet::All), None).unwrap()
    else {
        panic!("static ability")
    };
    assert!(node.program.operations.iter().any(|operation| matches!(
        operation,
        Operation::EmitProhibition {
            act: vizier_rules::ProhibitedAct::CounterSpell(
                vizier_rules::ProhibitedPlayers::EachPlayer
            ),
            ..
        }
    )));
    let bad_land = ir::Ability::Static {
        kind: ir::StaticKind::Ordinary,
        affected: ir::EffectSubjects::Objects(ir::ObjectSet::Zone {
            scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
            kind: ir::ObjectKind::Permanent,
            filter: ir::ObjectFilter::CardType(
                oracle_ir_grammar::model::mtg_types::CardType::Creature,
            ),
        }),
        changes: vec![ir::Change::Subtypes(ir::SubtypeEdit::Replace(
            ir::SubtypeReplacement::Land(vec![
                oracle_ir_grammar::model::mtg_types::LandType::Plains,
            ]),
        ))],
    };
    assert!(lower_static(&mut Lowering::default(), &bad_land, None).is_err());
}

#[test]
fn shared_static_rules_cover_typed_operands() {
    use oracle_ir_grammar::model::mtg_types::{CardType, LandType, SubType};
    for (subtype, land) in [
        (SubType::Plains, LandType::Plains),
        (SubType::Island, LandType::Island),
        (SubType::Swamp, LandType::Swamp),
        (SubType::Mountain, LandType::Mountain),
        (SubType::Forest, LandType::Forest),
    ] {
        let ability = ir::Ability::Static {
            kind: ir::StaticKind::Ordinary,
            affected: ir::EffectSubjects::Objects(ir::ObjectSet::Zone {
                scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                kind: ir::ObjectKind::Permanent,
                filter: ir::ObjectFilter::Subtype(subtype),
            }),
            changes: vec![ir::Change::Subtypes(ir::SubtypeEdit::Replace(
                ir::SubtypeReplacement::Land(vec![land]),
            ))],
        };
        let node = lower_static(&mut Lowering::default(), &ability, None).unwrap();
        if let super::super::NodeAbility::Static(node) = node {
            assert!(node.contribution.is_some());
            assert!(node.program.operations.iter().any(|op| matches!(
                op,
                Operation::EmitContribution {
                    kind: ContributionKind::SetBasicLandType,
                    ..
                }
            )));
        } else {
            panic!("expected land contribution");
        }
    }
    for filter in [
        vec![
            ir::ObjectFilter::CardType(CardType::Creature),
            ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(ir::PlayerRef::AbilityController)),
        ],
        vec![
            ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(ir::PlayerRef::AbilityController)),
            ir::ObjectFilter::CardType(CardType::Creature),
        ],
    ] {
        let ability = ir::Ability::Static {
            kind: ir::StaticKind::Ordinary,
            affected: ir::EffectSubjects::Objects(ir::ObjectSet::Zone {
                scope: ir::ZoneScope::Shared(ir::EventZone::Stack),
                kind: ir::ObjectKind::Spell,
                filter: ir::ObjectFilter::AllOf(filter),
            }),
            changes: vec![ir::Change::Rule(ir::RuleChange::Prohibit(
                ir::ObjectAction::Counter,
            ))],
        };
        let node = lower_static(&mut Lowering::default(), &ability, None).unwrap();
        if let super::super::NodeAbility::Static(node) = node {
            assert!(node.zones.is_none());
            assert!(node.program.operations.iter().any(|op| matches!(
                op,
                Operation::EmitRestriction {
                    kind: RestrictionKind::ControllerCreatureSpellsCantBeCountered,
                    ..
                }
            )));
        } else {
            panic!("expected stack rule");
        }
    }
    for (players, expected) in [
        (
            ir::PlayerSet::All,
            RestrictionKind::PlayersPlayWithHandsRevealed,
        ),
        (
            ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            RestrictionKind::PlayWithHandRevealed,
        ),
    ] {
        let change = ir::Change::PlayerRule(ir::PlayerRule::Visibility {
            audience: ir::VisibilityAudience::Everyone,
            objects: ir::ObjectSet::Zone {
                scope: ir::ZoneScope::Players {
                    players: ir::PlayerSet::One(ir::PlayerRef::Affected),
                    zone: ir::EventZone::Hand,
                },
                kind: ir::ObjectKind::Card,
                filter: ir::ObjectFilter::Any,
            },
        });
        let node = super::super::library_access::player_rules(
            &mut Lowering::default(),
            &players,
            &[change],
        )
        .unwrap();
        if let super::super::NodeAbility::Static(node) = node {
            assert!(node.program.operations.iter().any(|op| matches!(op,
                Operation::EmitRestriction { kind, .. } if *kind == expected)));
        } else {
            panic!("expected player rule");
        }
    }
}

#[test]
fn attached_color_changes_normal_program_and_metadata() {
    use crate::oracle_node::CompilePath;
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    for (text, color, expected) in [
        (
            "Enchant creature\nEnchanted creature gets +3/+1 and is black.",
            crate::ManaColor::Black,
            vec![
                ContributionKind::ModifyPowerToughness,
                ContributionKind::SetColorSet,
            ],
        ),
        (
            "Enchant creature\nEnchanted creature gets -1/-1 and is a black Zombie in addition to its other colors and types.",
            crate::ManaColor::Black,
            vec![
                ContributionKind::ModifyPowerToughness,
                ContributionKind::AddColorSet,
                ContributionKind::ChangeCardTypes,
            ],
        ),
        (
            "Enchant creature\nEnchanted creature has base power and toughness 0/4, has defender, loses all other abilities, and is a blue Wall in addition to its other colors and types.",
            crate::ManaColor::Blue,
            vec![
                ContributionKind::RemoveAllAbilities,
                ContributionKind::ChangeCardTypes,
                ContributionKind::AddColorSet,
                ContributionKind::SetBasePowerToughness,
                ContributionKind::GrantKeyword,
            ],
        ),
    ] {
        let mut source = super::super::tests::probe_source("Enchantment — Aura", text);
        source.keywords = vec!["Enchant".into()];
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert_eq!(path, CompilePath::Node, "{text}: {result:?}");
        let card = result.unwrap();
        let ability = card
            .abilities
            .iter()
            .find(|ability| ability.static_selector.is_some())
            .unwrap();
        assert!(
            ability
                .static_selector
                .as_ref()
                .unwrap()
                .attached_to_source()
        );
        let kinds: Vec<_> = ability
            .program
            .operations
            .iter()
            .filter_map(|op| {
                if let Operation::EmitContribution { kind, .. } = op {
                    Some(*kind)
                } else {
                    None
                }
            })
            .collect();
        assert_eq!(kinds, expected);
        let decoded = vizier_content_magic::decode_static_operations(&ability.program).unwrap();
        let colors = if expected.contains(&ContributionKind::SetColorSet) {
            vizier_content_magic::StaticOperation::SetColorSet(color.runtime_bit())
        } else {
            vizier_content_magic::StaticOperation::AddColorSet(color.runtime_bit())
        };
        assert!(decoded.contains(&colors));
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{text}: {:?}", rendered.errors);
        assert_eq!(rendered.plain_text(&catalog).unwrap(), text);
    }
}

#[test]
fn attached_color_modes_and_refusals() {
    use ir::{ChangeMode, ManaColor};
    for (mode, expected) in [
        (ChangeMode::Set, ContributionKind::SetColorSet),
        (ChangeMode::Add, ContributionKind::AddColorSet),
    ] {
        let change = ir::Change::Colors {
            mode,
            colors: vec![ManaColor::Blue, ManaColor::Red],
        };
        let change = lower_change(&mut Lowering::default(), &change).unwrap();
        let Change::Colors(color) = change else {
            panic!("color change")
        };
        let (kind, mask) = color.contribution();
        assert_eq!(kind, expected);
        assert_eq!(
            mask,
            crate::ManaColor::Blue.runtime_bit() | crate::ManaColor::Red.runtime_bit()
        );
    }
    for colors in [
        vec![],
        vec![ManaColor::Blue, ManaColor::Blue],
        vec![ManaColor::Chosen],
        vec![ManaColor::Colorless],
    ] {
        assert!(
            lower_change(
                &mut Lowering::default(),
                &ir::Change::Colors {
                    mode: ChangeMode::Add,
                    colors
                }
            )
            .is_err()
        );
    }
    let selector = selector(
        vec![PermanentType::Creature],
        Atoms {
            relation: Some(StaticObjectRelation::AttachedToSource),
            ..Atoms::default()
        },
    );
    assert!(
        attached_color_changes(
            selector,
            &[
                Change::Colors(ColorChange::Add(1)),
                Change::Colors(ColorChange::Set(2))
            ]
        )
        .is_none()
    );
}

#[test]
fn relative_blocker_power_normal_path_and_catalog() {
    use super::super::CompilePath;
    fn prohibits<Q>(program: &vizier_rules::ProgramIr<Q>) -> bool {
        program.operations.iter().any(|operation| {
            matches!(
                operation,
                vizier_rules::OperationIr::EmitProhibition {
                    act: vizier_rules::ProhibitedAct::BlockAffected,
                    ..
                }
            )
        })
    }
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000f721",
        "name": "Generic Relative Power Attacker", "layout": "normal",
        "mana_cost": "{2}", "type_line": "Creature",
        "oracle_text": "Creatures with power less than this creature's power can't block it.",
        "power": "3", "toughness": "4", "keywords": []
    }))
    .unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    assert_eq!(card.abilities.len(), 1);
    assert!(prohibits(&card.abilities[0].program));
    assert!(card.abilities[0].spec.effects.is_empty());
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    let ability = &catalog.abilities[0];
    assert_eq!(ability.programs.continuous.len(), 1);
    let program = catalog.program(ability.programs.continuous[0]).unwrap();
    assert!(prohibits(program));
}

#[test]
fn blockers_described_by_the_source_power_are_banned_from_the_attacker() {
    use oracle_ir_grammar::model::mtg_types::CardType;
    let property = |comparison, object, property| ir::ObjectFilter::Property {
        property: ir::Property::Power,
        test: ir::NumberTest::Compare {
            comparison,
            value: ir::Expr::ObjectProperty {
                object,
                property,
                information: ir::Information::CurrentOrLastKnown,
            },
        },
    };
    let creature = ir::ObjectFilter::CardType(CardType::Creature);
    let valid = property(
        ir::Comparison::Less,
        ir::ObjectRef::Source,
        ir::Property::Power,
    );
    let ability = |filter, attackers, scope, kind| ir::Ability::Static {
        kind: ir::StaticKind::Ordinary,
        affected: ir::EffectSubjects::Objects(ir::ObjectSet::Zone {
            scope,
            kind,
            filter,
        }),
        changes: vec![ir::Change::Rule(ir::RuleChange::Prohibit(
            ir::ObjectAction::Block(attackers),
        ))],
    };
    let battlefield = || ir::ZoneScope::Shared(ir::EventZone::Battlefield);
    let attacker = || ir::ObjectFilter::SameObject(ir::ObjectRef::Source);
    // Rule 509.1b. A ban that no selector describes is stated from the side
    // of the attacker, over a predicate of the blockers.
    let banned = |filter| {
        let lowered = lower_static(
            &mut Lowering::default(),
            &ability(filter, attacker(), battlefield(), ir::ObjectKind::Permanent),
            None,
        )
        .unwrap();
        let super::super::NodeAbility::Static(node) = lowered else {
            panic!("one static ability");
        };
        let contribution = node.contribution.expect("rule of the attacker");
        // The affected set is the source alone, stated by a predicate.
        assert_eq!(
            contribution.selector.object_relation,
            crate::StaticObjectRelation::Any
        );
        assert_eq!(
            contribution.selector.predicate,
            Some(Box::new(crate::ability_spec::SelectionPredicateSpec {
                predicate: vizier_rules::ObjectPredicate::SameObject(0),
                inputs: vec![crate::TargetSpecPredicateInput::Source],
            }))
        );
        node.program
            .operations
            .iter()
            .find_map(|operation| {
                if let vizier_rules::Operation::EmitProhibition {
                    act: vizier_rules::ProhibitedAct::BlockAffected,
                    predicate: Some(predicate),
                    ..
                } = operation
                {
                    Some(predicate.clone())
                } else {
                    None
                }
            })
            .expect("predicate of the blockers")
    };
    let with_creature = |part| ir::ObjectFilter::AllOf(vec![creature.clone(), part]);
    let power = |comparison| {
        with_creature(property(
            comparison,
            ir::ObjectRef::Source,
            ir::Property::Power,
        ))
    };
    let greater = banned(power(ir::Comparison::Greater));
    let at_most = banned(power(ir::Comparison::LessOrEqual));
    let toughness = banned(with_creature(property(
        ir::Comparison::Less,
        ir::ObjectRef::Source,
        ir::Property::Toughness,
    )));
    assert_ne!(greater, at_most);
    assert_ne!(toughness, at_most);
    assert_ne!(toughness, greater);
    // "Permanents" and "tapped creatures" name the same sides.
    banned(valid.clone());
    banned(ir::ObjectFilter::AllOf(vec![
        creature.clone(),
        valid.clone(),
        ir::ObjectFilter::Tapped,
    ]));
    // No predicate reads the blocker that it tests as an operand.
    let own_power = with_creature(property(
        ir::Comparison::Less,
        ir::ObjectRef::Affected,
        ir::Property::Power,
    ));
    assert!(
        lower_static(
            &mut Lowering::default(),
            &ability(
                own_power,
                attacker(),
                battlefield(),
                ir::ObjectKind::Permanent
            ),
            None
        )
        .is_err()
    );
    let filter = || ir::ObjectFilter::AllOf(vec![creature.clone(), valid.clone()]);
    // "Can't block" without an attacker is the plain rule.
    let plain = ability(
        filter(),
        ir::ObjectFilter::Any,
        battlefield(),
        ir::ObjectKind::Permanent,
    );
    assert!(lower_static(&mut Lowering::default(), &plain, None).is_ok());
    for bad in [
        ability(
            filter(),
            ir::ObjectFilter::SameObject(ir::ObjectRef::Affected),
            battlefield(),
            ir::ObjectKind::Permanent,
        ),
        ability(
            filter(),
            attacker(),
            ir::ZoneScope::Shared(ir::EventZone::Graveyard),
            ir::ObjectKind::Permanent,
        ),
        ability(filter(), attacker(), battlefield(), ir::ObjectKind::Card),
    ] {
        assert!(lower_static(&mut Lowering::default(), &bad, None).is_err());
    }
    let reordered = ability(
        ir::ObjectFilter::AllOf(vec![valid, creature]),
        attacker(),
        battlefield(),
        ir::ObjectKind::Permanent,
    );
    assert!(lower_static(&mut Lowering::default(), &reordered, None).is_ok());
}

#[test]
fn unrestricted_attached_host_accepts_a_grant_alongside_untap_restriction() {
    use crate::oracle_node::CompilePath;
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let mut source = super::super::tests::probe_source(
        "Enchantment — Aura",
        "Enchant permanent\nWhen this Aura enters, tap enchanted permanent.\nEnchanted permanent doesn't untap during its controller's untap step.\nEnchanted permanent has \"Discard two artifact cards: Untap this permanent.\"",
    );
    source.keywords = vec!["Enchant".into()];
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    assert!(
        card.abilities.iter().any(
            |ability| ability.program.operations.iter().any(|op| matches!(
                op,
                Operation::EmitRestriction {
                    kind: RestrictionKind::DoesNotUntapAttachedObject,
                    ..
                }
            ))
        )
    );
    assert!(
        card.abilities.iter().any(
            |ability| ability.program.operations.iter().any(|op| matches!(
                op,
                Operation::EmitContribution {
                    kind: ContributionKind::GrantAbility,
                    ..
                }
            ))
        )
    );
    let (selector, ordinal) = card
        .abilities
        .iter()
        .flat_map(|ability| &ability.spec.effects)
        .find_map(|effect| {
            if let crate::EffectSpec::StaticGrantAbility {
                selector,
                granted_ability_ordinal,
            } = effect
            {
                Some((selector, *granted_ability_ordinal))
            } else {
                None
            }
        })
        .expect("attached grant metadata");
    assert_eq!(
        selector.object_relation,
        crate::StaticObjectRelation::AttachedToSource
    );
    assert!(
        card.abilities
            .iter()
            .any(|ability| ability.ordinal == ordinal && !ability.intrinsic)
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn unrestricted_attached_host_still_refuses_unrepresented_changes() {
    let mut lowering = Lowering::default();
    lowering.host = Some(Host::AnyPermanent);
    let affected = ir::EffectSubjects::Objects(ir::ObjectSet::One(ir::ObjectRef::AttachedTo(
        Box::new(ir::ObjectRef::Source),
    )));
    let changes = [ir::Change::AllCreatureTypes];
    assert!(affected_with_host(&mut lowering, &affected, &changes, None).is_err());
}

#[test]
fn enchanted_player_controller_selector_requires_attachment_binding() {
    let filter = ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(ir::PlayerRef::EnchantedBy(
        Box::new(ir::ObjectRef::Source),
    )));
    let mut lowering = Lowering::default();
    assert!(Atoms::default().add(&mut lowering, &filter, false).is_err());
    lowering.enchanted_controller = Some(StaticControllerScope::EnchantedPlayer);
    let mut atoms = Atoms::default();
    atoms.add(&mut lowering, &filter, false).unwrap();
    assert_eq!(
        atoms.controller,
        Some(StaticControllerScope::EnchantedPlayer)
    );
    let wrong = ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(ir::PlayerRef::EnchantedBy(
        Box::new(ir::ObjectRef::EventSubject),
    )));
    assert!(Atoms::default().add(&mut lowering, &wrong, false).is_err());
}

#[test]
fn enchanted_player_selector_normal_path_and_catalog() {
    use crate::oracle_node::CompilePath;
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let mut source = super::super::tests::probe_source(
        "Enchantment — Aura",
        "Enchant player\nCreatures enchanted player controls get -1/-1.",
    );
    source.keywords = vec!["Enchant".into()];
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let selected = card
        .abilities
        .iter()
        .find_map(|ability| ability.static_selector.as_ref())
        .unwrap();
    assert_eq!(selected.controller, StaticControllerScope::EnchantedPlayer);
    assert_eq!(selected.permanent_types, vec![PermanentType::Creature]);
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn selected_land_snow_removal_emits_decoded_contribution() {
    use crate::oracle_node::CompilePath;
    let source =
        crate::oracle_node::tests::probe_source("Enchantment", "All lands are no longer snow.");
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, card) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{card:?}");
    let card = card.unwrap();
    assert_eq!(
        crate::decode_static_operation(&card.abilities[0].program),
        Ok(crate::StaticOperation::RemoveSelectedSupertype(
            crate::Supertype::Snow
        ))
    );
    assert_eq!(
        card.abilities[0]
            .static_selector
            .as_ref()
            .unwrap()
            .permanent_types,
        vec![crate::PermanentType::Land]
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn descend_thresholds_keep_distinct_guarded_contributions() {
    use crate::oracle_node::CompilePath;
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"0679dcef-e1c3-4739-a769-18a4ffdcfde7",
        "name":"Akawalli, the Seething Tower", "layout":"normal", "mana_cost":"{1}{B}{G}",
        "type_line":"Legendary Creature — Fungus", "power":"3", "toughness":"3",
        "oracle_text":"Descend 4 — As long as there are four or more permanent cards in your graveyard, Akawalli gets +2/+2 and has trample.\nDescend 8 — As long as there are eight or more permanent cards in your graveyard, Akawalli gets an additional +2/+2 and can't be blocked by more than one creature.",
        "keywords":["Descend"]
    })).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let guarded =
        |threshold| {
            card.abilities
                .iter()
                .find(|ability| {
                    ability.static_condition == Some(
        crate::EffectCondition::SourceControllerGraveyardPermanentCardCountAtLeast(threshold)
    )
                })
                .unwrap()
        };
    let first = vizier_content_magic::decode_static_operations(&guarded(4).program).unwrap();
    assert!(first.iter().any(|op| matches!(
        op,
        vizier_content_magic::StaticOperation::ModifyPowerToughness {
            power: 2,
            toughness: 2,
            ..
        }
    )));
    let second = vizier_content_magic::decode_static_operations(&guarded(8).program).unwrap();
    assert!(matches!(
        second.as_slice(),
        [
            vizier_content_magic::StaticOperation::ModifyPowerToughness {
                power: 2,
                toughness: 2,
                keyword: None
            },
            vizier_content_magic::StaticOperation::CantBeBlockedByMoreThanOne,
        ]
    ));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    let thresholds: Vec<_> = catalog
        .abilities
        .iter()
        .flat_map(|ability| &ability.static_contributions)
        .filter_map(|contribution| contribution.condition.as_ref())
        .map(|condition| condition.quantifier)
        .collect();
    assert!(thresholds.contains(&vizier_content_magic::PermanentSetQuantifier::SourceControllerGraveyardPermanentCardCountAtLeast(4)));
    assert!(thresholds.contains(&vizier_content_magic::PermanentSetQuantifier::SourceControllerGraveyardPermanentCardCountAtLeast(8)));
}

#[test]
fn pump_and_block_limit_require_the_source_selector() {
    let ability: ir::Ability = serde_json::from_value(serde_json::json!({
        "kind":"Static", "args":{"kind":"Ordinary",
            "affected":{"Objects":{"kind":"One","args":{"kind":"Source"}}},
            "changes":[]}
    }))
    .unwrap();
    let changes = [
        Change::Pump(2, 2),
        Change::Rule(Rule::CantBeBlockedByMoreThanOne),
    ];
    let mut lowering = Lowering::default();
    let node = combine(&mut lowering, &ability, Affected::Source, &changes).unwrap();
    assert_eq!(
        node.contribution.unwrap().selector.object_relation,
        StaticObjectRelation::Source
    );
    let selected = Affected::Selector(Box::new(bare_creatures(StaticControllerScope::Any)));
    assert!(combine(&mut lowering, &ability, selected, &changes).is_err());
}

#[test]
fn landwalk_family_restriction_compiles_and_registers() {
    use crate::oracle_node::CompilePath;
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let source = super::super::tests::probe_source(
        "Artifact",
        "Creatures with landwalk abilities can be blocked as though they didn't have those abilities.",
    );
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    assert_eq!(card.abilities.len(), 1);
    assert_eq!(
        crate::decode_static_restriction(&card.abilities[0].program),
        Ok(crate::StaticRestriction::LandwalkDoesNotApply)
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    let ability = &catalog.abilities[0];
    assert!(ability.static_contributions.is_empty());
    let program = catalog.program(ability.programs.continuous[0]).unwrap();
    assert_eq!(
        crate::decode_static_restriction(program),
        Ok(crate::StaticRestriction::LandwalkDoesNotApply)
    );
}

#[test]
fn landwalk_family_restriction_refuses_narrowed_subject_and_unknown_operand() {
    let ability: ir::Ability = serde_json::from_value(serde_json::json!({
        "kind":"Static", "args": {
            "kind":"Ordinary",
            "affected":{"Objects":{"kind":"Zone", "args":{
                "scope":{"Shared":"Battlefield"}, "kind":"Permanent", "filter":{
                    "kind":"AllOf", "args":[
                        {"kind":"CardType", "args":"Creature"},
                        {"kind":"HasKeywordFamily", "args":"Landwalk"},
                        {"kind":"Tapped"}
                    ]
                }
            }}},
            "changes":[{"kind":"Rule", "args":{"BlockedAsThoughLacking":{
                "kind":"Term", "args":{"family":"CheckHasable", "form":"AnyLandwalk", "operands":[]}
            }}}]
        }
    }))
    .unwrap();
    assert!(lower_static(&mut Lowering::default(), &ability, None).is_err());
    let unknown: ir::RuleChange = serde_json::from_value(serde_json::json!({
        "BlockedAsThoughLacking": {"kind":"Term", "args":{
            "family":"CheckHasable", "form":"Other", "operands":[]
        }}
    }))
    .unwrap();
    assert!(rule_change::lower(&mut Lowering::default(), &unknown).is_err());
}

#[test]
fn controlled_spell_rebound_grant_has_typed_companion() {
    use crate::oracle_node::CompilePath;
    use vizier_content_magic::{SpellGrantFilter, StaticOperation};
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"0a911cb2-caae-4378-bf09-1c5b0751dd35",
        "name":"Cast Through Time", "layout":"normal", "type_line":"Enchantment",
        "mana_cost":"{4}{U}{U}{U}",
        "oracle_text":"Instant and sorcery spells you control have rebound. (Exile the spell as it resolves if you cast it from your hand. At the beginning of your next upkeep, you may cast that card from exile without paying its mana cost.)"
    })).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let grant = card
        .abilities
        .iter()
        .find(|ability| {
            matches!(
                vizier_content_magic::decode_static_operation(&ability.program),
                Ok(StaticOperation::GrantAbility { .. })
            )
        })
        .unwrap();
    assert!(grant.intrinsic);
    let companion = card
        .abilities
        .iter()
        .find(|ability| !ability.intrinsic)
        .unwrap();
    assert!(
        companion
            .program
            .operations
            .iter()
            .any(|operation| matches!(
                operation,
                vizier_rules::Operation::ApplyAction {
                    kind: vizier_rules::ActionKind::ReboundChoice,
                    ..
                }
            ))
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    let grant = catalog
        .abilities
        .iter()
        .find(|ability| !ability.static_contributions.is_empty())
        .unwrap();
    assert_eq!(
        grant.static_contributions[0].selector.object_relation,
        StaticObjectRelation::SpellsCastBySourceController(SpellGrantFilter::InstantOrSorcery)
    );
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn spell_grant_recipient_refuses_cast_history_and_extra_filter() {
    use oracle_ir_grammar::model::ir;
    let filter = |value| serde_json::from_value::<ir::ObjectFilter>(value).unwrap();
    let cast = filter(serde_json::json!({"kind":"Cast", "args":{
        "by":{"kind":"One", "args":{"kind":"AbilityController"}}, "from":null
    }}));
    assert!(!controlled_instant_or_sorcery(&cast));
    let controlled = serde_json::json!({"kind":"ControlledBy", "args":{
        "kind":"One", "args":{"kind":"AbilityController"}
    }});
    let types = serde_json::json!({"kind":"AnyOf", "args":[
        {"kind":"CardType", "args":"Instant"}, {"kind":"CardType", "args":"Sorcery"}
    ]});
    let extra =
        filter(serde_json::json!({"kind":"AllOf", "args":[controlled, types, {"kind":"Any"}]}));
    assert!(!controlled_instant_or_sorcery(&extra));
}

#[test]
fn drought_repeated_sacrifice_costs_compile_and_refuse_mismatched_operands() {
    use crate::oracle_node::CompilePath;
    use crate::{StaticCostModifier, decode_static_cost_modifier};

    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id": "ecba74bd-850e-4cbe-9b1c-b0d4d6f27d1c",
        "name": "Drought", "layout": "normal", "mana_cost": "{2}{W}{W}",
        "type_line": "Enchantment", "colors": ["W"],
        "oracle_text": "At the beginning of your upkeep, sacrifice this enchantment unless you pay {W}{W}.\nSpells cost an additional \"Sacrifice a Swamp\" to cast for each black mana symbol in their mana costs.\nActivated abilities cost an additional \"Sacrifice a Swamp\" to activate for each black mana symbol in their activation costs."
    })).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    assert_eq!(
        decode_static_cost_modifier(&card.abilities[1].program),
        Ok(StaticCostModifier::SpellSacrificeSwampPerBlackManaSymbol)
    );
    assert_eq!(
        decode_static_cost_modifier(&card.abilities[2].program),
        Ok(StaticCostModifier::ActivatedAbilitySacrificeSwampPerBlackManaSymbol)
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();

    let cost = |times: serde_json::Value| -> ir::Cost {
        serde_json::from_value(serde_json::json!({"parts":[{"Repeated":{
            "part":{"Sacrifice":{"choose":{"Exactly":{"kind":"Constant","args":1}},
                "objects":{"kind":"Zone","args":{"kind":"Permanent","scope":{"Shared":"Battlefield"},"filter":{"kind":"Subtype","args":"Swamp"}}}}},
            "times":times
        }}]})).unwrap()
    };
    let activation = cost(serde_json::json!({"kind":"ActivationCostSymbols","args":["Black"]}));
    let spell = cost(serde_json::json!({"kind":"CountManaSymbols","args":{
        "objects":{"kind":"One","args":{"kind":"Affected"}},"colors":["Black"]}}));
    let wrong_color = cost(serde_json::json!({"kind":"ActivationCostSymbols","args":["Red"]}));
    assert_eq!(
        super::super::cost::repeated_swamp_sacrifice(&wrong_color),
        None
    );
    let ability = |cost| ir::Ability::Static {
        kind: ir::StaticKind::Ordinary,
        affected: ir::EffectSubjects::Objects(ir::ObjectSet::Zone {
            kind: ir::ObjectKind::Spell,
            scope: ir::ZoneScope::Shared(ir::EventZone::Stack),
            filter: ir::ObjectFilter::Any,
        }),
        changes: vec![ir::Change::SpellCost(ir::SpellCostModifier::Increase(cost))],
    };
    assert!(lower_static(&mut Lowering::default(), &ability(spell.clone()), None).is_ok());
    assert!(lower_static(&mut Lowering::default(), &ability(activation.clone()), None).is_err());
    assert!(
        super::super::player_rule::activation_cost(
            &mut Lowering::default(),
            &ir::PlayerSet::All,
            &ir::ObjectFilter::Any,
            &ir::ActivationCostChange::Additional(spell),
            None
        )
        .is_err()
    );
    assert!(
        super::super::player_rule::activation_cost(
            &mut Lowering::default(),
            &ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            &ir::ObjectFilter::Any,
            &ir::ActivationCostChange::Additional(activation),
            None
        )
        .is_err()
    );
}

#[test]
fn cast_noncreature_spell_conspire_grant_compiles() {
    use crate::oracle_node::CompilePath;
    use vizier_content_magic::{SpellGrantFilter, StaticOperation};
    use vizier_rules::{ActionKind, Operation};
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"854cac11-9a22-4dea-8c1b-c49a4858a754",
        "name":"Raiding Schemes", "layout":"normal", "type_line":"Enchantment",
        "mana_cost":"{3}{R}{G}",
        "oracle_text":"Each noncreature spell you cast has conspire. (As you cast a noncreature spell, you may tap two untapped creatures you control that share a color with it. When you do, copy it and you may choose new targets for the copy. A copy of a permanent spell becomes a token.)"
    })).unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(
        path,
        CompilePath::Node,
        "{:?}",
        compiler.audit_nodes(&source)
    );
    let card = result.unwrap();
    let grant = card
        .abilities
        .iter()
        .find(|ability| {
            matches!(
                vizier_content_magic::decode_static_operation(&ability.program),
                Ok(StaticOperation::GrantAbility { .. })
            )
        })
        .unwrap();
    assert!(grant.intrinsic);
    let companion = card
        .abilities
        .iter()
        .find(|ability| !ability.intrinsic)
        .unwrap();
    assert!(
        companion
            .program
            .operations
            .iter()
            .any(|operation| matches!(
                operation,
                Operation::ApplyAction {
                    kind: ActionKind::CopyStackObject,
                    ..
                }
            ))
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    let grant = catalog
        .abilities
        .iter()
        .find(|ability| !ability.static_contributions.is_empty())
        .unwrap();
    assert_eq!(
        grant.static_contributions[0].selector.object_relation,
        StaticObjectRelation::SpellsCastBySourceController(SpellGrantFilter::Noncreature)
    );
    assert!(catalog.abilities.iter().any(|ability| {
        ability
            .trigger
            .as_ref()
            .is_some_and(|trigger| trigger.captures == [crate::TriggerCapture::ConspirePaid])
    }));
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn cast_spell_grant_rejects_changed_cast_operands() {
    use vizier_content_magic::SpellGrantFilter;
    let filter = |value| serde_json::from_value::<ir::ObjectFilter>(value).unwrap();
    let cast = serde_json::json!({"kind":"Cast", "args":{
        "by":{"kind":"One", "args":{"kind":"AbilityController"}}, "from":null
    }});
    let noncreature =
        serde_json::json!({"kind":"Not", "args":{"kind":"CardType", "args":"Creature"}});
    assert_eq!(
        cast_spell_filter(&filter(
            serde_json::json!({"kind":"AllOf", "args":[noncreature, cast]})
        )),
        Some(SpellGrantFilter::Noncreature)
    );
    for wrong in [
        serde_json::json!({"kind":"Cast", "args":{"by":null,"from":null}}),
        serde_json::json!({"kind":"Cast", "args":{"by":{"kind":"One","args":{"kind":"AbilityController"}},"from":{"Players":{"zone":"Hand","players":{"kind":"One","args":{"kind":"AbilityController"}}}}}}),
        serde_json::json!({"kind":"ControlledBy","args":{"kind":"One","args":{"kind":"AbilityController"}}}),
    ] {
        assert_eq!(cast_spell_filter(&filter(wrong)), None);
    }
}

#[test]
fn cast_spell_grant_rejects_unrelated_mechanic() {
    let grant = |mechanic: &str| -> ir::Ability {
        serde_json::from_value(serde_json::json!({
            "kind":"Static", "args":{
                "kind":"Ordinary",
                "affected":{"Objects":{"kind":"Zone", "args":{
                    "scope":{"Shared":"Stack"}, "kind":"Spell",
                    "filter":{"kind":"Cast", "args":{
                        "by":{"kind":"One", "args":{"kind":"AbilityController"}}, "from":null
                    }}
                }}},
                "changes":[{"kind":"GrantAbility", "args":{"kind":"Mechanic", "args":{
                    "mechanic":mechanic, "cost":null, "amount":null, "filter":null
                }}}]
            }
        }))
        .unwrap()
    };
    // Cascade is a trigger that the engine reads for each such spell (rule
    // 702.85a). No payment of a granted replicate is read.
    lower_static(&mut Lowering::default(), &grant("Cascade"), None).unwrap();
    assert!(lower_static(&mut Lowering::default(), &grant("Replicate"), None).is_err());
}

#[test]
fn painters_servant_normal_compilation_binds_entry_color_and_global_contribution() {
    use crate::oracle_node::CompilePath;
    use vizier_content_magic::{EntryValueKind, StaticOperation, decode_static_operation};
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"baf93873-35e6-4bf2-bdcc-78a5206422fb", "name":"Painter's Servant",
        "layout":"normal", "mana_cost":"{2}", "type_line":"Artifact Creature — Scarecrow",
        "power":"1", "toughness":"3",
        "oracle_text":"As this creature enters, choose a color.\nAll cards that aren't on the battlefield, spells, and permanents are the chosen color in addition to their other colors."
    })).unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, card) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{card:?}");
    let card = card.unwrap();
    assert!(card.abilities.iter().any(|ability| matches!(decode_static_operation(&ability.program),
        Ok(StaticOperation::EntersChooseValues { choices }) if choices == vec![EntryValueKind::Color])));
    assert_eq!(
        card.abilities
            .iter()
            .filter(|ability| matches!(
                decode_static_operation(&ability.program),
                Ok(StaticOperation::AddSourceChosenColor)
            ))
            .count(),
        1
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

fn graveyard_name_cost_ast() -> serde_json::Value {
    serde_json::json!({
        "kind": "Static",
        "args": {
            "kind": "Ordinary",
            "affected": {"Objects": {"kind": "Zone", "args": {
                "scope": {"Shared": "Stack"},
                "kind": "Spell",
                "filter": {"kind": "Cast", "args": {
                    "by": {"kind": "One", "args": {"kind": "AbilityController"}},
                    "from": null
                }}
            }}},
            "changes": [{"kind": "SpellCost", "args": {"Reduce": {
                "reductions": [{
                    "color": null,
                    "amount": {"kind": "CountObjects", "args": {"kind": "Zone", "args": {
                        "scope": {"Players": {
                            "players": {"kind": "One", "args": {"kind": "AbilityController"}},
                            "zone": "Graveyard"
                        }},
                        "kind": "Card",
                        "filter": {"kind": "SharesNameWith", "args": {"kind": "Affected"}}
                    }}}
                }],
                "spill_into_generic": true
            }}}]
        }
    })
}

#[test]
fn graveyard_name_reduction_lowers_the_authoritative_ast() {
    use vizier_content_magic::{StaticCostModifier, decode_static_cost_modifier};
    let ability: ir::Ability = serde_json::from_value(graveyard_name_cost_ast()).unwrap();
    let super::super::NodeAbility::Static(node) =
        lower_static(&mut Lowering::default(), &ability, None).unwrap()
    else {
        panic!("static ability")
    };
    assert_eq!(
        node.program,
        vizier_content_magic::spell_graveyard_name_reduction_program(1)
    );
    assert_eq!(
        decode_static_cost_modifier(&node.program),
        Ok(StaticCostModifier::SpellGraveyardNameReduction { generic: 1 })
    );
    assert!(matches!(
        node.program.operations.as_slice(),
        [
            Operation::ConstInt { out, value: 1 },
            Operation::EmitRestriction {
                kind: vizier_rules::RestrictionKind::SpellCostReductionPerGraveyardName,
                inputs,
            },
            Operation::Return,
        ] if inputs.as_slice() == [*out]
    ));
    assert!(node.contribution.is_none());
    assert!(node.effects.is_empty());
}

#[test]
fn graveyard_name_reduction_refuses_other_counted_scopes() {
    use serde_json::json;
    let changes = "/args/changes/0/args/Reduce";
    let affected = "/args/affected/Objects/args/filter";
    let count = "/args/changes/0/args/Reduce/reductions/0/amount/args/args";
    for (path, value) in [
        (format!("{affected}/args/by"), json!({"kind": "All"})),
        (
            format!("{affected}/args/from"),
            json!({"Shared": "Graveyard"}),
        ),
        (format!("{changes}/spill_into_generic"), json!(false)),
        (format!("{changes}/reductions/0/color"), json!("Red")),
        (
            format!("{count}/scope/Players/players"),
            json!({"kind": "All"}),
        ),
        (format!("{count}/scope/Players/zone"), json!("Hand")),
        (format!("{count}/kind"), json!("Permanent")),
        (format!("{count}/filter/args/kind"), json!("Source")),
    ] {
        let mut json = graveyard_name_cost_ast();
        *json.pointer_mut(&path).unwrap() = value;
        let ability: ir::Ability = serde_json::from_value(json).unwrap();
        assert!(
            lower_static(&mut Lowering::default(), &ability, None).is_err(),
            "accepted {path}"
        );
    }
    let mut multiple = graveyard_name_cost_ast();
    let reductions = multiple
        .pointer_mut(&format!("{changes}/reductions"))
        .unwrap()
        .as_array_mut()
        .unwrap();
    reductions.push(reductions[0].clone());
    let ability: ir::Ability = serde_json::from_value(multiple).unwrap();
    assert!(lower_static(&mut Lowering::default(), &ability, None).is_err());
    let ability: ir::Ability = serde_json::from_value(graveyard_name_cost_ast()).unwrap();
    let mut lowering = Lowering::default();
    lowering.zones = Some(vec![crate::AbilityZone::Graveyard]);
    assert!(lower_static(&mut lowering, &ability, None).is_err());
}

#[test]
fn locket_of_yesterdays_compiles_through_the_node_owner() {
    use crate::oracle_node::CompilePath;
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id": "bfbfa8c1-5b03-40bb-8a4c-aedb768cb023",
        "name": "Locket of Yesterdays", "layout": "normal", "mana_cost": "{1}",
        "type_line": "Artifact",
        "oracle_text": "Spells you cast cost {1} less to cast for each card with the same name as that spell in your graveyard."
    })).unwrap();
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, card) = grammar.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{card:?}");
    let card = card.unwrap();
    assert_eq!(
        card.abilities[0].program,
        vizier_content_magic::spell_graveyard_name_reduction_program(1)
    );
}

#[test]
fn graveyard_name_reduction_refuses_missing_or_extra_operands() {
    use serde_json::json;
    let root = "/args/changes/0/args/Reduce/reductions";
    for (path, value) in [
        (root.to_owned(), json!([])),
        (
            "/args/affected/Objects/args/scope/Shared".to_owned(),
            json!("Battlefield"),
        ),
        ("/args/affected/Objects/args/kind".to_owned(), json!("Card")),
        (
            format!("{root}/0/amount/args/args/filter"),
            json!({"kind": "Any"}),
        ),
    ] {
        let mut json = graveyard_name_cost_ast();
        *json.pointer_mut(&path).unwrap() = value;
        let ability: ir::Ability = serde_json::from_value(json).unwrap();
        assert!(
            lower_static(&mut Lowering::default(), &ability, None).is_err(),
            "accepted {path}"
        );
    }
}

#[test]
fn zilortha_printed_lethal_damage_rule_compiles_as_selected_restriction() {
    use crate::oracle_node::CompilePath;
    use vizier_content_magic::{StaticRestriction, decode_static_restriction};
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"2dba8d8d-891e-482e-8014-879f701d0619",
        "name":"Zilortha, Strength Incarnate", "layout":"normal",
        "mana_cost":"{3}{R}{G}", "type_line":"Legendary Creature — Dinosaur",
        "colors":["R","G"], "power":"7", "toughness":"3",
        "keywords":["Trample"],
        "oracle_text":"Trample\nLethal damage dealt to creatures you control is determined by their power rather than their toughness."
    })).unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    assert!(card.abilities.iter().any(|ability| matches!(
        decode_static_restriction(&ability.program),
        Ok(StaticRestriction::LethalDamageUsesPower)
    )));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}
