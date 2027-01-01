//! Mandatory additional costs are attached to the spell that pays them.
use super::CompilePath;
use crate::gather::Gather as _;
use crate::{AdditionalCostExtension, AdditionalCostSpec, CardSource};

fn source(text: &str) -> CardSource {
    serde_json::from_value(serde_json::json!({
        "oracle_id":"00000000-0000-4000-8000-00000000ac01", "name":"Cost Probe",
        "layout":"normal", "mana_cost":"{1}{R}", "type_line":"Sorcery", "oracle_text":text,
        "keywords":[]
    }))
    .unwrap()
}

#[test]
fn mandatory_discard_and_sacrifice_belong_to_the_spell() {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    for (cost, amount, draw, name) in [
        ("discard a card", 1, "two", "Tormenting Voice"),
        ("discard two cards", 2, "three", "Cathartic Reunion"),
        ("sacrifice a creature", 1, "two", "Village Rites"),
    ] {
        let text = format!("As an additional cost to cast this spell, {cost}.\nDraw {draw} cards.");
        let mut card = source(&text);
        card.name = name.to_owned();
        let (path, result) = compiler.compile_with_path(&card, &rules);
        assert_eq!(path, CompilePath::Node, "{text}: {result:?}");
        let node_card = result.unwrap();
        assert_eq!(node_card.abilities.len(), 1);
        let ability = &node_card.abilities[0];
        assert_eq!(ability.source, text);
        assert!(ability.display.is_some());
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&node_card)).unwrap();
        let catalog = crate::build_catalog(vec![node_card.clone()], &linked).unwrap();
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(rendered.plain_text(&catalog).unwrap(), text);
        assert_eq!(ability.spec.additional_costs.len(), amount);
        if cost.starts_with("discard") {
            assert!(ability.spec.additional_costs.iter().all(|item| matches!(
                item,
                AdditionalCostSpec::Extension(AdditionalCostExtension::DiscardChosenCard)
            )));
        } else {
            assert!(
                matches!(&ability.spec.additional_costs[..], [AdditionalCostSpec::Sacrifice(crate::TargetSpecPredicate::PermanentTypes(types))] if types == &[crate::PermanentType::Creature])
            );
        }
    }
}

#[test]
fn costs_and_spell_shapes_without_a_proved_binding_are_refused() {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let text = "As an additional cost to cast this spell, discard three cards.\nDraw two cards.";
    let (path, result) = compiler.compile_with_path(&source(text), &rules);
    assert!(result.is_err(), "{text}: {path:?}");
    // A mandatory cost of a modal spell is paid as its modes are announced
    // (rule 601.2b).
    let modal = "As an additional cost to cast this spell, discard a card.\nChoose one —\n• Draw a card.\n• You gain 2 life.";
    let (path, result) = compiler.compile_with_path(&source(modal), &rules);
    assert!(result.is_ok(), "{modal}: {path:?}");
}

/// Rule 701.9b: the game chooses a card that is discarded at random, so the
/// cost holds the number of cards alone.
#[test]
fn a_random_discard_is_a_cost_of_the_spell() {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let text =
        "As an additional cost to cast this spell, discard a card at random.\nDraw two cards.";
    let (path, result) =
        compiler.compile_with_path(&source(text), &crate::default_ruleset().unwrap());
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    assert!(
        matches!(
            &card.abilities[0].spec.additional_costs[..],
            [AdditionalCostSpec::Extension(
                AdditionalCostExtension::DiscardRandomCards(1)
            )]
        ),
        "{:?}",
        card.abilities[0].spec.additional_costs
    );
}

#[test]
fn typed_single_sacrifice_matches_the_existing_spell_cost_contract() {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    for (cost, predicate) in [
        (
            "sacrifice a land",
            crate::TargetSpecPredicate::PermanentTypes(vec![crate::PermanentType::Land]),
        ),
        (
            "sacrifice an artifact",
            crate::TargetSpecPredicate::PermanentTypes(vec![crate::PermanentType::Artifact]),
        ),
        (
            "sacrifice an artifact or creature",
            crate::TargetSpecPredicate::PermanentTypes(vec![
                crate::PermanentType::Artifact,
                crate::PermanentType::Creature,
            ]),
        ),
        (
            "sacrifice a Goblin",
            crate::TargetSpecPredicate::PermanentSubtypes(vec!["Goblin".into()]),
        ),
    ] {
        let text = format!("As an additional cost to cast this spell, {cost}.\nDraw two cards.");
        let card = source(&text);
        let (path, result) = compiler.compile_with_path(&card, &rules);
        assert_eq!(path, CompilePath::Node, "{text}: {result:?}");
        let node = result.unwrap();
        assert_eq!(
            node.abilities[0].spec.additional_costs,
            [AdditionalCostSpec::Sacrifice(predicate)]
        );
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&node)).unwrap();
        let catalog = crate::build_catalog(vec![node], &linked).unwrap();
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(rendered.plain_text(&catalog).unwrap(), text);
    }
}

#[test]
fn printed_land_and_goblin_cost_spells_take_the_node_route() {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    for (name, text) in [
        (
            "Raze",
            "As an additional cost to cast this spell, sacrifice a land.\nDestroy target land.",
        ),
        (
            "Goblin Grenade",
            "As an additional cost to cast this spell, sacrifice a Goblin.\nGoblin Grenade deals 5 damage to any target.",
        ),
    ] {
        let mut card = source(text);
        card.name = name.into();
        let (path, result) = compiler.compile_with_path(&card, &rules);
        assert_eq!(path, CompilePath::Node, "{name}: {result:?}");
        let node = result.unwrap();
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&node)).unwrap();
        let catalog = crate::build_catalog(vec![node], &linked).unwrap();
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(rendered.plain_text(&catalog).unwrap(), text);
    }
}

#[test]
fn any_controlled_permanent_cost_has_a_typed_predicate() {
    let text = "As an additional cost to cast this spell, sacrifice a permanent.\nExile target artifact, creature, or enchantment.";
    let mut card = source(text);
    card.name = "Angelic Purge".into();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = compiler.compile_with_path(&card, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let node = result.unwrap();
    assert_eq!(
        node.abilities[0].spec.additional_costs,
        [AdditionalCostSpec::Sacrifice(
            super::cost::controlled_permanent()
        )]
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&node)).unwrap();
    let catalog = crate::build_catalog(vec![node], &linked).unwrap();
    let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(rendered.is_complete(), "{:?}", rendered.errors);
    assert_eq!(rendered.plain_text(&catalog).unwrap(), text);
}

#[test]
fn discard_hand_is_a_battlefield_activated_cost() {
    use super::CompilePath;
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let text = "{2}, {T}, Discard your hand: Draw a card.";
    let source = |type_line, oracle_text| {
        serde_json::from_value(serde_json::json!({
            "oracle_id":"00000000-0000-4000-8000-00000000d701", "name":"Discard Hand Probe",
            "layout":"normal", "mana_cost":"{0}", "type_line":type_line,
            "oracle_text":oracle_text, "keywords":[],
        }))
        .unwrap()
    };
    let card = source("Artifact", text);
    let (path, result) = compiler.compile_with_path(&card, &rules);
    assert_eq!(path, CompilePath::Node);
    let node = result.unwrap();
    assert_eq!(
        node.abilities[0].spec.additional_costs,
        [crate::AdditionalCostSpec::Extension(
            crate::AdditionalCostExtension::DiscardHand
        ),]
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&node)).unwrap();
    let catalog = crate::build_catalog(vec![node], &linked).unwrap();
    let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(rendered.is_complete(), "{:?}", rendered.errors);
    assert_eq!(rendered.plain_text(&catalog).unwrap(), text);
    for (type_line, text) in [
        ("Artifact", "{T}, Discard your hand: Add {C}."),
        (
            "Sorcery",
            "As an additional cost to cast this spell, discard your hand.\nDraw a card.",
        ),
    ] {
        let (path, result) = compiler.compile_with_path(&source(type_line, text), &rules);
        assert!(result.is_err(), "{text}: {path:?}");
    }
}

#[test]
fn a_single_announced_x_flows_from_payment_to_resolution() {
    use super::tests::probe_source;
    use crate::{NumberExpr, NumberVariable};
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let mut refused = Vec::new();
    for (kind, text) in [
        (
            "Instant",
            "As an additional cost to cast this spell, pay X life.\nNode Probe deals X damage divided as you choose among any number of target creatures.",
        ),
        (
            "Instant",
            "As an additional cost to cast this spell, pay X life.\nTarget creature gets +X/+0 until end of turn.",
        ),
        (
            "Instant",
            "As an additional cost to cast this spell, return X Swamps you control to their owner's hand.\nNode Probe deals X damage divided as you choose among any number of target creatures.",
        ),
        (
            "Sorcery",
            "As an additional cost to cast this spell, sacrifice an artifact or creature with mana value X.\nNode Probe deals X damage divided as you choose among any number of target creatures.",
        ),
        ("Creature", "{X}, {T}: You gain X life."),
        (
            "Creature",
            "{X}{G}{G}: This creature deals X damage to each creature with flying.",
        ),
        (
            "Creature",
            "{X}, {T}: This creature deals half X damage, rounded down, to any target, and half X damage, rounded up, to you.",
        ),
    ] {
        let mut source = probe_source(kind, text);
        if kind == "Creature" {
            source.power = Some("1".into());
            source.toughness = Some("1".into());
        }
        let (path, result) = compiler.compile_with_path(&source, &rules);
        if path != CompilePath::Node {
            refused.push((
                text,
                compiler
                    .audit_nodes(&source)
                    .unwrap()
                    .into_iter()
                    .flat_map(|a| a.refusals)
                    .gather::<Vec<_>>(),
            ));
            continue;
        }
        let card = result.unwrap();
        let [ability] = card.abilities.as_slice() else {
            panic!("{text}");
        };
        assert!(ability.spec.effects.is_empty());
        assert_eq!(
            ability
                .program
                .parameters
                .iter()
                .filter(|p| p.value_type == vizier_rules::ValueType::Int)
                .count(),
            1,
            "{text}"
        );
        if text.contains("divided") {
            assert_eq!(
                vizier_content_magic::chosen_damage_division(&ability.program),
                Some((1, NumberExpr::Variable(NumberVariable::ChosenX)))
            );
        }
    }
    assert!(refused.is_empty(), "{refused:?}");
}

#[test]
fn activation_x_cannot_be_inherited_or_left_unbound() {
    use super::tests::audit;
    let readings = audit(
        "Artifact",
        "{X}, {T}: You gain X life.\n{1}, {T}: You gain X life.",
    );
    assert_eq!(readings.len(), 2);
    assert!(readings[0].refusals.is_empty());
    assert!(
        readings[1]
            .refusals
            .iter()
            .any(|r| r.form == "Expr::AnnouncedX")
    );
    // The activator announces the X of a cost also when the effect reads
    // nothing of it (rules 601.2b and 602.2b), so the effect is unchanged.
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let program = |cost: &str| {
        let mut card = source(&format!("{cost}: You gain 1 life."));
        card.type_line = Some("Artifact".into());
        let (path, result) = compiler.compile_with_path(&card, &rules);
        assert_eq!(path, CompilePath::Node, "{cost}: {result:?}");
        let result = result.unwrap();
        assert_eq!(result.abilities.len(), 1, "{cost}");
        result.abilities[0].program.clone()
    };
    assert_eq!(program("{X}, {T}"), program("{1}, {T}"));
    let unbound = audit("Artifact", "{1}, {T}: Draw X cards.");
    assert!(
        unbound[0]
            .refusals
            .iter()
            .any(|r| r.form == "Expr::AnnouncedX")
    );
}

#[test]
fn target_count_and_evidence_costs_bind_to_spell_metadata() {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let mut strive = source(
        "Strive — This spell costs {R} more to cast for each target beyond the first.\nAny number of target creatures can't block this turn.",
    );
    strive.name = "Blinding Flare".to_owned();
    strive.oracle_id = "3c8b0a8a-8f80-4c3e-8f27-fb1df94aa0d4".to_owned();
    strive.mana_cost = Some("{R}".to_owned());
    strive.keywords = vec!["Strive".to_owned()];
    let (path, result) = compiler.compile_with_path(&strive, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let increase = card.abilities[0]
        .spec
        .target_count_cost_increase
        .as_ref()
        .unwrap();
    assert_eq!(increase.free_targets, 1);
    assert_eq!(
        increase.cost.symbols,
        vec![crate::ManaSymbol::Kind(crate::ManaKind::Red)]
    );
    assert!(!card.abilities[0].program.operations.is_empty());
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    crate::build_catalog(vec![card], &linked).unwrap();

    let text = "As an additional cost to cast this spell, collect evidence X, where X is the total mana value of the permanents this spell targets.\nDestroy up to one target artifact, up to one target creature, up to one target enchantment, and up to one target planeswalker.";
    let mut evidence = source(text);
    evidence.name = "Evidence Probe".to_owned();
    let (path, result) = compiler.compile_with_path(&evidence, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    assert!(matches!(
        card.abilities[0].spec.additional_costs.as_slice(),
        [AdditionalCostSpec::Extension(
            AdditionalCostExtension::CollectEvidence(
                vizier_content_magic::EvidenceRequirement::TargetManaValue
            )
        )]
    ));
    assert_eq!(card.abilities[0].spec.targets.len(), 4);
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    crate::build_catalog(vec![card], &linked).unwrap();
}

#[test]
fn repeated_mana_and_evidence_reject_unrepresented_operands() {
    use oracle_ir_grammar::model::ir;
    let accepts = |rule| {
        let ability = ir::Ability::Casting(rule);
        super::lower(0, &ability, std::slice::from_ref(&ability)).is_ok()
    };
    let repeated = |free, part| ir::CastingRule::AdditionalCost {
        cost: ir::Cost { parts: vec![part] },
        optional: false,
        repetition: ir::CostRepetition::TargetsBeyond(free),
    };
    assert!(!accepts(repeated(
        0,
        ir::CostPart::Mana(vec![ir::ManaSymbol::Generic(1)])
    )));
    assert!(!accepts(repeated(
        1,
        ir::CostPart::Mana(vec![ir::ManaSymbol::X])
    )));
    assert!(!accepts(ir::CastingRule::AdditionalCost {
        cost: ir::Cost {
            parts: vec![ir::CostPart::Keyword {
                action: ir::CostKeyword::CollectEvidence,
                amount: Some(ir::Expr::AnnouncedX)
            }]
        },
        optional: false,
        repetition: ir::CostRepetition::Once,
    }));
}

#[test]
fn collecting_evidence_reduces_a_spell_once_for_the_entire_payment() {
    use vizier_content_magic::{CostAmount, EvidenceRequirement};

    let mut probe = source(
        "As an additional cost to cast this spell, you may collect evidence 6. This spell costs {2} less to cast if evidence was collected. (To collect evidence 6, exile cards with total mana value 6 or greater from your graveyard.)\nTarget creature you control gets +2/+0 until end of turn. It deals damage equal to its power to target creature you don't control.",
    );
    probe.mana_cost = Some("{3}{G}".to_owned());
    probe.keywords = vec!["Collect evidence".to_owned()];
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = compiler.compile_with_path(&probe, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let [spell] = card.abilities.as_slice() else {
        panic!("the payment belongs to the spell");
    };
    assert_eq!(spell.spec.targets.len(), 2);
    assert_eq!(
        spell.spec.additional_costs,
        [AdditionalCostSpec::Extension(
            AdditionalCostExtension::Counted {
                each: Box::new(AdditionalCostSpec::Extension(
                    AdditionalCostExtension::CollectEvidence(EvidenceRequirement::Fixed(6))
                )),
                amount: CostAmount::Optional,
                reduces: 2,
            }
        )]
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(rendered.is_complete(), "{:?}", rendered.errors);
    let text = rendered.plain_text(&catalog).unwrap();
    assert!(text.contains("you may collect evidence 6."));
    assert!(text.contains("costs {2} less to cast if evidence was collected."));
}

#[test]
fn an_evidence_reduction_requires_a_fixed_threshold_and_generic_discount() {
    use oracle_ir_grammar::model::ir;
    let accepts = |amount, reduction| {
        let ability = ir::Ability::Casting(ir::CastingRule::ReduceForEachPaid {
            cost: ir::Cost {
                parts: vec![ir::CostPart::Keyword {
                    action: ir::CostKeyword::CollectEvidence,
                    amount,
                }],
            },
            reductions: vec![ir::ManaReduction {
                color: None,
                amount: reduction,
            }],
        });
        super::lower(0, &ability, std::slice::from_ref(&ability)).is_ok()
    };
    assert!(accepts(Some(ir::Expr::Constant(4)), ir::Expr::Constant(1)));
    assert!(!accepts(None, ir::Expr::Constant(1)));
    assert!(!accepts(Some(ir::Expr::AnnouncedX), ir::Expr::Constant(1)));
    assert!(!accepts(Some(ir::Expr::Constant(4)), ir::Expr::AnnouncedX));
    assert!(!accepts(Some(ir::Expr::Constant(4)), ir::Expr::Constant(0)));
}
