use super::{lower_cost, valid_shape};
use crate::oracle_node::{CompilePath, context::Lowering};
use oracle_ir_grammar::model::{ir, mtg_types::CardType};

fn selection() -> ir::ModeSelection {
    serde_json::from_value(serde_json::json!({
        "budget": null,
        "count": {"minimum": {"kind":"Constant", "args":1}, "maximum": {"kind":"Constant", "args":2}},
        "mechanism": {"Announced":{"chooser":"Controller", "method":"PlayerChoice"}},
        "options": [
            {"announcement":{"modes":null,"targets":[]},"body":{"instructions":[]},"requires":null,"weight":1},
            {"announcement":{"modes":null,"targets":[]},"body":{"instructions":[]},"requires":null,"weight":1}
        ],
        "rules":{"acceptance":"Required","availability":"Any","repetition":"OnceEach", "surcharge":{"parts":[{"Mana":[{"Generic":1},{"Color":"White"}]}]},"targets":"MayShare"}
    })).unwrap()
}

#[test]
fn escalate_shape_refuses_bad_bounds_repetition_and_weights() {
    let original = selection();
    assert!(valid_shape(&original));
    let mut changed = original.clone();
    changed.count.minimum = ir::Expr::Constant(0);
    assert!(!valid_shape(&changed));
    changed = original.clone();
    changed.count.maximum = ir::Expr::Constant(1);
    assert!(!valid_shape(&changed));
    changed = original.clone();
    changed.count.maximum = ir::Expr::Constant(3);
    assert!(!valid_shape(&changed));
    changed = original.clone();
    changed.rules.repetition = ir::ModeRepetition::MayRepeat;
    assert!(!valid_shape(&changed));
    changed = original;
    changed.options[0].weight = 2;
    assert!(!valid_shape(&changed));
}

#[test]
fn escalate_cost_preserves_mana_discard_and_controlled_untapped_selection() {
    let mut lowering = Lowering::default();
    let mana = ir::Cost {
        parts: vec![ir::CostPart::Mana(vec![
            ir::ManaSymbol::Generic(1),
            ir::ManaSymbol::Color(ir::ManaColor::White),
        ])],
    };
    let result = lower_cost(&mut lowering, &mana).unwrap();
    assert_eq!(result.mana_cost.symbols.len(), 2);
    assert!(result.additional_costs.is_empty());
    let discard = ir::Cost {
        parts: vec![ir::CostPart::Discard {
            count: ir::Expr::Constant(1),
            filter: ir::ObjectFilter::Any,
            random: false,
        }],
    };
    assert_eq!(
        lower_cost(&mut lowering, &discard)
            .unwrap()
            .additional_costs,
        [crate::AdditionalCostSpec::Extension(
            crate::AdditionalCostExtension::DiscardChosenCard
        )]
    );
    let tapped = |controller: bool, untapped: bool| {
        let mut filters = vec![ir::ObjectFilter::CardType(CardType::Creature)];
        if controller {
            filters.push(ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(
                ir::PlayerRef::AbilityController,
            )));
        }
        if untapped {
            filters.push(ir::ObjectFilter::Not(Box::new(ir::ObjectFilter::Tapped)));
        }
        ir::Cost {
            parts: vec![ir::CostPart::ChangeTapState {
                selections: vec![ir::CostObjectSelection {
                    choose: Some(ir::Count::Exactly(ir::Expr::Constant(1))),
                    objects: ir::ObjectSet::Zone {
                        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                        kind: ir::ObjectKind::Permanent,
                        filter: ir::ObjectFilter::AllOf(filters),
                    },
                }],
                symbol: false,
                tapped: true,
            }],
        }
    };
    assert!(matches!(
        lower_cost(&mut lowering, &tapped(true, true))
            .unwrap()
            .additional_costs
            .as_slice(),
        [crate::AdditionalCostSpec::Exhaust(_)]
    ));
    for bad in [
        tapped(false, true),
        tapped(true, false),
        ir::Cost {
            parts: vec![ir::CostPart::Mana(vec![ir::ManaSymbol::X])],
        },
        ir::Cost { parts: vec![] },
    ] {
        assert!(lower_cost(&mut Lowering::default(), &bad).is_err());
    }
}

#[test]
fn escalate_printed_modes_compile_and_link_through_node_path() {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    for (id, name, card_type, mana, text) in [
        (
            "e858d26f-db45-4c56-b40a-bbaeedbf5549",
            "Borrowed Grace",
            "Instant",
            "{2}{W}",
            "Escalate {1}{W} (Pay this cost for each mode chosen beyond the first.)\nChoose one or both —\n• Creatures you control get +2/+0 until end of turn.\n• Creatures you control get +0/+2 until end of turn.",
        ),
        (
            "b45fc33b-0658-4fe1-89da-54a07a12ebd4",
            "Borrowed Hostility",
            "Instant",
            "{R}",
            "Escalate {3} (Pay this cost for each mode chosen beyond the first.)\nChoose one or both —\n• Target creature gets +3/+0 until end of turn.\n• Target creature gains first strike until end of turn.",
        ),
        (
            "ee6e0279-9606-4877-a3a0-5d9dd557ff15",
            "Borrowed Malevolence",
            "Instant",
            "{B}",
            "Escalate {2} (Pay this cost for each mode chosen beyond the first.)\nChoose one or both —\n• Target creature gets +1/+1 until end of turn.\n• Target creature gets -1/-1 until end of turn.",
        ),
        (
            "bffdfe7b-f17a-41b6-a460-80280fe497d4",
            "Collective Resistance",
            "Instant",
            "{1}{G}",
            "Escalate {G} (Pay this cost for each mode chosen beyond the first.)\nChoose one or more —\n• Destroy target artifact.\n• Destroy target enchantment.\n• Target creature gains hexproof and indestructible until end of turn.",
        ),
        (
            "a97e760a-99c8-47ea-a875-451aca913ee7",
            "Collective Effort",
            "Sorcery",
            "{1}{W}{W}",
            "Escalate—Tap an untapped creature you control. (Pay this cost for each mode chosen beyond the first.)\nChoose one or more —\n• Destroy target creature with power 4 or greater.\n• Destroy target enchantment.\n• Put a +1/+1 counter on each creature target player controls.",
        ),
    ] {
        let source: crate::CardSource = serde_json::from_value(serde_json::json!({"oracle_id":id,"name":name,"layout":"normal","type_line":card_type,"mana_cost":mana,"oracle_text":text,"keywords":["Escalate"]})).unwrap();
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert_eq!(path, CompilePath::Node, "{name}: {result:?}");
        let card = result.unwrap();
        let spell = card
            .abilities
            .iter()
            .find(|ability| ability.spec.mode_choice.is_some())
            .unwrap();
        let choice = spell.spec.mode_choice.as_ref().unwrap();
        assert_eq!(choice.minimum, 1);
        assert_eq!(usize::from(choice.maximum), spell.modes.len());
        assert!(!choice.allow_repetition);
        assert!(choice.extension.escalate.is_some());
        assert!(spell.modes.iter().all(
            |mode| !mode.program.operations.is_empty() || !mode.continuous_programs.is_empty()
        ));
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{name}: {:?}", rendered.errors);
    }
}
