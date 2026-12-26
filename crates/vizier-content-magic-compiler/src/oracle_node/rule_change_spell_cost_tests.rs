//! Shared player spell-cost adjustments and their fixed engine scopes.
use super::{Lowering, ManaColor, ir, player_static, spell_cost};
use crate::oracle_node::CompilePath;
use vizier_content_magic::{StaticCostModifier, decode_static_cost_modifier};

fn source(text: &str) -> crate::CardSource {
    serde_json::from_value(serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000cb91",
        "name": "Spell Cost Witness", "layout": "normal", "mana_cost": "{2}",
        "type_line": "Creature — Bear", "power": "1", "toughness": "1", "oracle_text": text
    }))
    .unwrap()
}

#[test]
fn spell_cost_programs_and_catalog_metadata() {
    use vizier_content_magic::SpellCostPayer;
    use vizier_content_magic::{ColorSet, PermanentType, RegionCardType};
    let cases = [
        (
            "Spells cost {1} more to cast.",
            StaticCostModifier::FilteredSpellIncrease {
                payer: SpellCostPayer::Any,
                card_types: 0,
                exclude: false,
                generic: 1,
            },
        ),
        (
            "Noncreature spells cost {1} more to cast.",
            StaticCostModifier::FilteredSpellIncrease {
                payer: SpellCostPayer::Any,
                card_types: PermanentType::Creature.runtime_bit(),
                exclude: true,
                generic: 1,
            },
        ),
        (
            "Creature spells you cast cost {1} more to cast.",
            StaticCostModifier::FilteredSpellIncrease {
                payer: SpellCostPayer::SourceController,
                card_types: PermanentType::Creature.runtime_bit(),
                exclude: false,
                generic: 1,
            },
        ),
        (
            "Artifact and enchantment spells your opponents cast cost {2} more to cast.",
            StaticCostModifier::FilteredSpellIncrease {
                payer: SpellCostPayer::Opponent,
                card_types: PermanentType::Artifact.runtime_bit()
                    | PermanentType::Enchantment.runtime_bit(),
                exclude: false,
                generic: 2,
            },
        ),
        (
            "Dragon spells you cast cost {2} less to cast.",
            StaticCostModifier::SpellSubtypeReduction {
                first: "Dragon",
                second: None,
                generic: 2,
            },
        ),
        (
            "Elemental spells and Warrior spells you cast cost {1} less to cast.",
            StaticCostModifier::SpellSubtypeReduction {
                first: "Elemental",
                second: Some("Warrior"),
                generic: 1,
            },
        ),
        (
            "White creature spells you cast cost {1} less to cast.",
            StaticCostModifier::FilteredSpellReduction {
                card_types: PermanentType::Creature.runtime_bit(),
                colors: Some(ColorSet::from_bits(ManaColor::White.runtime_bit()).unwrap()),
                generic: 1,
            },
        ),
        (
            "Artifact and enchantment spells you cast cost {1} less to cast.",
            StaticCostModifier::FilteredSpellReduction {
                card_types: PermanentType::Artifact.runtime_bit()
                    | PermanentType::Enchantment.runtime_bit(),
                colors: None,
                generic: 1,
            },
        ),
        (
            "Blue spells and red spells you cast cost {1} less to cast.",
            StaticCostModifier::FilteredSpellReduction {
                card_types: 0,
                colors: Some(
                    ColorSet::from_bits(
                        ManaColor::Blue.runtime_bit() | ManaColor::Red.runtime_bit(),
                    )
                    .unwrap(),
                ),
                generic: 1,
            },
        ),
        (
            "Colorless spells you cast cost {1} less to cast.",
            StaticCostModifier::FilteredSpellReduction {
                card_types: 0,
                colors: Some(ColorSet::default()),
                generic: 1,
            },
        ),
        (
            "Instant spells you cast cost {1} less to cast.",
            StaticCostModifier::FilteredSpellReduction {
                card_types: RegionCardType::Instant.runtime_bit(),
                colors: None,
                generic: 1,
            },
        ),
        (
            "Spells you cast cost {1} less to cast.",
            StaticCostModifier::SpellReduction { generic: 1 },
        ),
        (
            "Instant and sorcery spells you cast cost {1} less to cast.",
            StaticCostModifier::InstantSorcerySpellReduction { generic: 1 },
        ),
        (
            "Spells that target this creature cost {2} less to cast.",
            StaticCostModifier::SpellTargetReduction { generic: 2 },
        ),
        (
            "Red spells cost {2} more to cast.",
            StaticCostModifier::Spell {
                color: ManaColor::Red,
                generic: 2,
            },
        ),
        (
            "Black spells you cast cost {B} more to cast.",
            StaticCostModifier::SpellColored {
                spell_color: ManaColor::Black,
                color: ManaColor::Black,
                amount: 1,
            },
        ),
        (
            "Green spells you cast cost {G} more to cast.",
            StaticCostModifier::SpellColored {
                spell_color: ManaColor::Green,
                color: ManaColor::Green,
                amount: 1,
            },
        ),
        (
            "Blue spells you cast cost {U} more to cast.",
            StaticCostModifier::SpellColored {
                spell_color: ManaColor::Blue,
                color: ManaColor::Blue,
                amount: 1,
            },
        ),
        (
            "White spells you cast cost {W} more to cast.",
            StaticCostModifier::SpellColored {
                spell_color: ManaColor::White,
                color: ManaColor::White,
                amount: 1,
            },
        ),
        (
            "Red spells you cast cost {R} more to cast.",
            StaticCostModifier::SpellColored {
                spell_color: ManaColor::Red,
                color: ManaColor::Red,
                amount: 1,
            },
        ),
    ];
    let rules = crate::default_ruleset().unwrap();
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    for (text, expected) in cases {
        let input = source(text);
        let (path, card) = grammar.compile_with_path(&input, &rules);
        assert_eq!(path, CompilePath::Node, "{text}: {card:?}");
        let card = card.unwrap();
        let ability = &card.abilities[0];
        assert!(ability.spec.effects.is_empty(), "{text}");
        assert_eq!(
            decode_static_cost_modifier(&ability.program),
            Ok(expected),
            "{text}"
        );
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
        if let StaticCostModifier::SpellSubtypeReduction { first, second, .. } = expected {
            // The only printed creature in this catalog is a Bear.
            for name in std::iter::once(first).chain(second) {
                assert!(catalog.registries.subtypes.id_for(name).is_some(), "{name}");
            }
        }
    }
}

fn reduction(amount: i64) -> ir::SpellCostModifier {
    ir::SpellCostModifier::Reduce {
        reductions: vec![ir::ManaReduction {
            color: None,
            amount: ir::Expr::Constant(amount),
        }],
        spill_into_generic: true,
    }
}

#[test]
fn spell_cost_refuses_wrong_scopes_filters_and_amounts() {
    let controller = ir::PlayerSet::One(ir::PlayerRef::AbilityController);
    let all = ir::PlayerSet::All;
    for (players, filter, modifier) in [
        (&controller, ir::ObjectFilter::Any, reduction(0)),
        (
            &controller,
            ir::ObjectFilter::Any,
            reduction(i64::from(u32::MAX) + 1),
        ),
        (
            &controller,
            ir::ObjectFilter::Chosen(ir::ValueKind::CardType),
            reduction(1),
        ),
        (
            &controller,
            ir::ObjectFilter::Any,
            ir::SpellCostModifier::Minimum(ir::Expr::Constant(1)),
        ),
    ] {
        assert!(spell_cost(&mut Lowering::default(), players, &filter, &modifier).is_err());
    }
    let modifier = reduction(2);
    let target = ir::ObjectFilter::TargetsAny(Box::new(ir::Recipients::Objects(
        ir::ObjectSet::One(ir::ObjectRef::Source),
    )));
    let program = spell_cost(&mut Lowering::default(), &controller, &target, &modifier).unwrap();
    assert!(
        format!("{:?}", program.operations).contains("TargetsPermanent(SameObject("),
        "{program:?}"
    );
    // A cost reader has no input for a player that the filter names.
    let player = ir::ObjectFilter::TargetsAny(Box::new(ir::Recipients::Players(
        ir::PlayerSet::One(ir::PlayerRef::AbilityController),
    )));
    assert!(spell_cost(&mut Lowering::default(), &controller, &player, &modifier).is_err());
    // Rule 118.7c: a unit of colored mana is kept beside the generic amount.
    // No cost reduction of colorless mana exists.
    let mut colored = reduction(1);
    if let ir::SpellCostModifier::Reduce { reductions, .. } = &mut colored {
        reductions[0].color = Some(ir::ManaColor::Red);
    }
    let program = spell_cost(
        &mut Lowering::default(),
        &controller,
        &ir::ObjectFilter::Any,
        &colored,
    )
    .unwrap();
    assert!(
        matches!(
                    program.operations.as_slice(),
                    [
                        vizier_rules::Operation::EmitSpellCostAdjustment {
                            payer: vizier_content_magic::SpellCostPayer::SourceController,
                            predicate: None,
                            amount: 1,
                            increase: false,
                            ..
                        },
                        constants @ ..,
                        vizier_rules::Operation::EmitRestriction {
                            kind: vizier_rules::RestrictionKind::SpellCostAdjustmentColored,
                            ..
                        },
                        vizier_rules::Operation::Return,
                    ] if constants
                        .iter()
                        .map(|operation| if let vizier_rules::Operation::ConstInt { value, .. } = operation {
        Some(*value)
        } else {
        None
        })
                        .eq([0, 0, 0, 1, 0, 1].map(Some))
                ),
        "{program:?}"
    );
    if let ir::SpellCostModifier::Reduce { reductions, .. } = &mut colored {
        reductions[0].color = Some(ir::ManaColor::Colorless);
    }
    assert!(
        spell_cost(
            &mut Lowering::default(),
            &controller,
            &ir::ObjectFilter::Any,
            &colored
        )
        .is_err()
    );

    let red = ir::ObjectFilter::Color(ir::ManaColor::Red);
    for (players, symbols) in [
        (&all, vec![ir::ManaSymbol::Color(ir::ManaColor::Red)]),
        (&all, vec![ir::ManaSymbol::Generic(0)]),
        (
            &controller,
            vec![
                ir::ManaSymbol::Color(ir::ManaColor::Red),
                ir::ManaSymbol::Color(ir::ManaColor::Red),
            ],
        ),
        (
            &controller,
            vec![ir::ManaSymbol::Hybrid(
                ir::ManaColor::Red,
                ir::ManaColor::Blue,
            )],
        ),
    ] {
        let modifier = ir::SpellCostModifier::Increase(ir::Cost {
            parts: vec![ir::CostPart::Mana(symbols)],
        });
        assert!(spell_cost(&mut Lowering::default(), players, &red, &modifier).is_err());
    }
}

#[test]
fn permanent_player_rules_decode_and_refuse_wrong_operands() {
    use crate::{
        MaximumHandSize, StaticPlayerReference, StaticRestriction, decode_static_restriction,
    };
    let cases = [
        (
            serde_json::json!({"Skip":"Untap"}),
            ir::PlayerSet::All,
            StaticRestriction::PlayersSkipUntapSteps,
        ),
        (
            serde_json::json!({"HandSize":{"Adjust":{"kind":"Constant","args":-1}}}),
            ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController),
            StaticRestriction::MaximumHandSize {
                player: StaticPlayerReference::Opponents,
                maximum: MaximumHandSize::Adjust(-1),
            },
        ),
        (
            serde_json::json!({"HandSize":{"Adjust":{"kind":"Constant","args":2}}}),
            ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            StaticRestriction::MaximumHandSize {
                player: StaticPlayerReference::SourceController,
                maximum: MaximumHandSize::Adjust(2),
            },
        ),
        (
            serde_json::json!({"HandSize":"Unlimited"}),
            ir::PlayerSet::All,
            StaticRestriction::MaximumHandSize {
                player: StaticPlayerReference::EachPlayer,
                maximum: MaximumHandSize::Unlimited,
            },
        ),
        (
            serde_json::json!({"HandSize":{"Set":{"kind":"Constant","args":4}}}),
            ir::PlayerSet::One(ir::PlayerRef::Chosen),
            StaticRestriction::MaximumHandSize {
                player: StaticPlayerReference::ChosenPlayer,
                maximum: MaximumHandSize::Fixed(4),
            },
        ),
        (
            serde_json::json!({"Prohibit":{"CastSpell":{"filter":{"kind":"Property","args":{"property":"ManaValue","test":{"kind":"Compare","args":{"comparison":"LessOrEqual","value":{"kind":"Constant","args":3}}}}},"from":null}}}),
            ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController),
            StaticRestriction::OpponentsCantCastSpellsWithManaValueAtMost { maximum: 3 },
        ),
    ];
    for (json, players, expected) in cases {
        let rule: ir::PlayerRule = serde_json::from_value(json).unwrap();
        let mut lowering = Lowering::default();
        lowering.entry_value = Some(crate::oracle_node::replacement::EntryChoice::Single(
            crate::EntryValueKind::Opponent,
        ));
        let program = player_static(&mut lowering, &players, &rule).unwrap();
        assert_eq!(decode_static_restriction(&program), Ok(expected));
        assert!(
            player_static(
                &mut Lowering::default(),
                &ir::PlayerSet::One(ir::PlayerRef::Active),
                &rule
            )
            .is_err()
        );
    }
    let rule: ir::PlayerRule = serde_json::from_value(
        serde_json::json!({"HandSize":{"Set":{"kind":"Constant","args":4}}}),
    )
    .unwrap();
    assert!(
        player_static(
            &mut Lowering::default(),
            &ir::PlayerSet::One(ir::PlayerRef::Chosen),
            &rule
        )
        .is_err()
    );
    let rule: ir::PlayerRule = serde_json::from_value(serde_json::json!({"KeywordCost":{"cards":{"kind":"Any"},"change":{"Increase":{"kind":"Term","args":{"family":"ManaSymbol","form":"ManaCostGeneric","operands":[{"kind":"Integer","args":2}]}}},"first_each_turn":false,"keyword":"Morph","per":null}})).unwrap();
    let program = player_static(&mut Lowering::default(), &ir::PlayerSet::All, &rule).unwrap();
    assert_eq!(
        decode_static_cost_modifier(&program),
        Ok(StaticCostModifier::MorphCostIncrease { generic: 2 })
    );
    assert!(
        player_static(
            &mut Lowering::default(),
            &ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            &rule
        )
        .is_err()
    );
}

#[test]
fn player_rule_normal_path_and_catalog() {
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let input = source("Players skip their untap steps.");
    let (path, result) = compiler.compile_with_path(&input, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    assert_eq!(
        crate::decode_static_restriction(&card.abilities[0].program),
        Ok(crate::StaticRestriction::PlayersSkipUntapSteps)
    );
    assert!(card.abilities[0].spec.effects.is_empty());
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn chosen_opponent_hand_size_normal_path_and_catalog() {
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let input = super::super::tests::probe_source(
        "Artifact",
        "As this artifact enters, choose an opponent.\nThe chosen player's maximum hand size is four.",
    );
    let (path, result) = compiler.compile_with_path(&input, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    assert_eq!(
        crate::decode_static_restriction(&card.abilities.last().unwrap().program),
        Ok(crate::StaticRestriction::MaximumHandSize {
            player: crate::StaticPlayerReference::ChosenPlayer,
            maximum: crate::MaximumHandSize::Fixed(4)
        })
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn permanent_player_rules_refuse_the_wrong_zone_and_state_the_cast_origin() {
    let mut lowering = Lowering::default();
    lowering.zones = Some(vec![crate::AbilityZone::Graveyard]);
    let untap = ir::PlayerRule::Skip(ir::TurnSection::Untap);
    assert!(player_static(&mut lowering, &ir::PlayerSet::All, &untap).is_err());
    let hand = ir::PlayerRule::HandSize(ir::HandSizeRule::Set(ir::Expr::Constant(4)));
    assert!(
        player_static(
            &mut lowering,
            &ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            &hand
        )
        .is_err()
    );
    let action = ir::PlayerAction::CastSpell {
        filter: ir::ObjectFilter::Property {
            property: ir::Property::ManaValue,
            test: ir::NumberTest::Compare {
                comparison: ir::Comparison::LessOrEqual,
                value: ir::Expr::Constant(3),
            },
        },
        from: Some(ir::ZoneScope::Shared(ir::EventZone::Graveyard)),
    };
    // The zone a spell is cast from is an operand of the prohibition.
    assert!(
        player_static(
            &mut Lowering::default(),
            &ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController),
            &ir::PlayerRule::Prohibit(action)
        )
        .is_ok()
    );
}

#[test]
fn mana_spending_and_collect_evidence_normal_programs() {
    use vizier_content_magic::{
        StaticManaPermission, decode_collect_evidence_alternative_cost,
        decode_static_mana_permission,
    };
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    for (text, evidence) in [
        (
            "You may spend white mana as though it were red mana.",
            false,
        ),
        (
            "You may collect evidence 10 rather than pay the mana cost for spells you cast.",
            true,
        ),
    ] {
        let input = source(text);
        let (path, card) = compiler.compile_with_path(&input, &rules);
        assert_eq!(path, CompilePath::Node, "{card:?}");
        let card = card.unwrap();
        if evidence {
            assert_eq!(
                decode_collect_evidence_alternative_cost(&card.abilities[0].program),
                Some(10)
            );
        } else {
            assert_eq!(
                decode_static_mana_permission(&card.abilities[0].program),
                Ok(StaticManaPermission::SpendAs {
                    actual: crate::ManaKind::White,
                    allowed_as: crate::ManaKind::Red
                })
            );
        }
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}

#[test]
fn mana_spending_rejects_wrong_subject_and_payment_scope() {
    let mut lowering = Lowering::default();
    let mut rule: ir::PlayerRule = serde_json::from_value(serde_json::json!({"SpendColorAs":{"color":"White","as_color":"Red","on":"Anything","others_colorless":false}})).unwrap();
    assert!(player_static(&mut lowering, &ir::PlayerSet::All, &rule).is_err());
    if let ir::PlayerRule::SpendColorAs {
        others_colorless, ..
    } = &mut rule
    {
        *others_colorless = true;
    }
    assert!(
        player_static(
            &mut lowering,
            &ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            &rule
        )
        .is_err()
    );
}

#[test]
fn chosen_card_type_entry_and_cost_reduction_compile_normally() {
    let source: crate::CardSource =
        serde_json::from_str(include_str!("../testdata/umori-s240.jsonl")).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, card) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{card:?}");
    let card = card.unwrap();
    assert!(
        card.abilities
            .iter()
            .any(|ability| decode_static_cost_modifier(&ability.program)
                == Ok(StaticCostModifier::SpellChosenCardTypeReduction { generic: 1 }))
    );
    assert!(
        card.abilities
            .iter()
            .any(
                |ability| ability.program.operations.iter().any(|operation| matches!(
                    operation,
                    vizier_rules::Operation::ApplyAction {
                        kind: vizier_rules::ActionKind::ChooseEntryValue,
                        ..
                    }
                ))
            )
    );
    let rules = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &rules).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &rules).unwrap();
}

#[test]
fn chosen_card_type_cost_requires_bound_choice_and_controller() {
    let players = ir::PlayerSet::One(ir::PlayerRef::AbilityController);
    let filter = ir::ObjectFilter::Chosen(ir::ValueKind::CardType);
    let mut lowering = Lowering::default();
    assert!(spell_cost(&mut lowering, &players, &filter, &reduction(1)).is_err());
    lowering.entry_value = Some(super::super::replacement::EntryChoice::Single(
        crate::EntryValueKind::CardType,
    ));
    let program = spell_cost(&mut lowering, &players, &filter, &reduction(1)).unwrap();
    assert_eq!(
        decode_static_cost_modifier(&program),
        Ok(StaticCostModifier::SpellChosenCardTypeReduction { generic: 1 })
    );
    // For every player, the choice is an ordinary part of the predicate.
    let shared = spell_cost(&mut lowering, &ir::PlayerSet::All, &filter, &reduction(1)).unwrap();
    assert_ne!(shared, program);
    assert_ne!(
        decode_static_cost_modifier(&shared),
        Ok(StaticCostModifier::SpellChosenCardTypeReduction { generic: 1 })
    );
    let mut no_spill = reduction(1);
    if let ir::SpellCostModifier::Reduce {
        spill_into_generic, ..
    } = &mut no_spill
    {
        *spill_into_generic = false;
    }
    // A generic reduction has no colored part that could spill.
    let general = spell_cost(&mut lowering, &players, &filter, &no_spill).unwrap();
    assert_ne!(general, program);
    assert_ne!(general, shared);
}

#[test]
fn filtered_discount_rejects_reserved_bits_and_unconditional_or_empty_amounts() {
    use vizier_rules::RestrictionKind::SpellCostReductionForCharacteristics;
    // -1 skips the color comparison. Zero selects a colorless spell.
    for operands in [
        [0, -1, 1],
        [0, -2, 1],
        [0, 32, 1],
        [256, -1, 1],
        [1, -1, 0],
        [0, 0, -1],
    ] {
        let program = crate::compiler_effects::constant_restriction_program(
            operands.to_vec(),
            SpellCostReductionForCharacteristics,
        );
        assert!(
            decode_static_cost_modifier(&program).is_err(),
            "{operands:?}"
        );
    }
}

#[test]
fn spell_increases_bind_the_payer_mask_and_amount_once() {
    use vizier_rules::{Operation, RestrictionKind};
    let program = |operands| {
        crate::compiler_effects::constant_restriction_program(
            operands,
            RestrictionKind::SpellCostIncreaseForTypes,
        )
    };
    let mut valid = program(vec![2, -1, 3]);
    assert!(decode_static_cost_modifier(&valid).is_ok());
    let Operation::EmitRestriction { inputs, .. } = &mut valid.operations[3] else {
        panic!("restriction")
    };
    inputs.swap(0, 1);
    assert!(decode_static_cost_modifier(&valid).is_err());
    for operands in [
        vec![-1, 1, 1],
        vec![5, 1, 1],
        vec![0, -256, 1],
        vec![0, 256, 1],
        vec![0, i64::MIN, 1],
        vec![1, 0, 0],
        vec![1, 0, -1],
        vec![1, 0, i64::from(u32::MAX) + 1],
    ] {
        assert!(decode_static_cost_modifier(&program(operands)).is_err());
    }
}

/// Rules 113.6b, 118.8 and 303.4: a cost rule of a spell on the stack, a cost
/// of life and the casts of an enchanted player.
#[test]
fn cost_rules_from_the_stack_with_life_and_for_an_enchanted_player() {
    use vizier_content_magic::SpellCostPayer;
    let rules = crate::default_ruleset().unwrap();
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    for (kind, text, payer, generic, life) in [
        (
            "Sorcery",
            "As long as Spell Cost Witness is on the stack, spells that target it cost {2} \
             more to cast.\nSpell Cost Witness deals 3 damage to any target.",
            SpellCostPayer::Any,
            2,
            None,
        ),
        (
            "Creature — Dragon",
            "Flying\nSpells your opponents cast that target this creature cost an \
             additional 3 life to cast.",
            SpellCostPayer::Opponent,
            0,
            Some(3),
        ),
        (
            "Enchantment — Aura Curse",
            "Enchant player\nAs this Aura enters, choose a card name.\nSpells with the \
             chosen name enchanted player casts cost {2} more to cast.",
            SpellCostPayer::SourceAttachedPlayer,
            2,
            None,
        ),
    ] {
        let mut input = source(text);
        input.type_line = Some(kind.to_owned());
        let (path, card) = grammar.compile_with_path(&input, &rules);
        assert_eq!(path, CompilePath::Node, "{text}: {card:?}");
        let card = card.unwrap();
        let found = card.abilities.iter().find_map(|ability| {
            let Ok(StaticCostModifier::FilteredSpellAdjustment {
                payer,
                generic,
                increase: true,
                life,
                ..
            }) = decode_static_cost_modifier(&ability.program)
            else {
                return None;
            };
            Some((payer, generic, life))
        });
        assert_eq!(found, Some((payer, generic, life)), "{text}");
    }
}

#[test]
fn a_count_of_the_draws_of_opponents_beside_another_rule() {
    let rules = crate::default_ruleset().unwrap();
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let mut input = source(
        "You may cast spells as though they had flash.\nSpells you cast cost {1} less to \
         cast for each card your opponents have drawn this turn.",
    );
    input.type_line = Some("Enchantment".to_owned());
    let (_, card) = grammar.compile_with_path(&input, &rules);
    assert!(card.is_ok(), "{card:?}");
}
