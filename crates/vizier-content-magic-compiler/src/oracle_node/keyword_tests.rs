//! Tests of keyword and keyword action lowering.

use crate::OracleGrammarCompiler;

#[test]
fn ward_discard_one_uses_existing_resolution_payment() {
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let source = creature("Ward—Discard a card.", &["Ward"]);
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, super::CompilePath::Node);
    let node = result.unwrap();
    let payment = node.abilities[0]
        .spec
        .trigger
        .as_ref()
        .unwrap()
        .resolution_payment
        .as_ref()
        .unwrap();
    assert_eq!(
        payment.cost,
        crate::ResolutionPaymentCostSpec::DiscardCards { count: 1 }
    );
    assert_eq!(payment.payer, crate::TriggerPlayer::SubjectController);
    assert_eq!(payment.effect_on, crate::ResolutionPaymentOutcome::Declined);
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&node)).unwrap();
    let catalog = crate::build_catalog(vec![node], &linked).unwrap();
    let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(rendered.is_complete(), "{:?}", rendered.errors);
    assert_eq!(
        rendered.plain_text(&catalog).unwrap(),
        source.oracle_text.unwrap()
    );
}

#[test]
fn standalone_blight_trigger_keeps_the_canonical_continuation() {
    let rules = crate::default_ruleset().unwrap();
    let compiler = OracleGrammarCompiler::shared().unwrap();
    let source = creature("At the beginning of your upkeep, blight 2.", &["Blight"]);
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, super::CompilePath::Node);
    let node = result.unwrap();
    assert_eq!(
        node.abilities[0].program,
        vizier_content_magic::blight_program(2, vizier_rules::ProgramKind::TriggerResolution, None)
            .unwrap()
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&node)).unwrap();
    let catalog = crate::build_catalog(vec![node], &linked).unwrap();
    let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(rendered.is_complete(), "{:?}", rendered.errors);
    assert_eq!(
        rendered.plain_text(&catalog).unwrap(),
        source.oracle_text.unwrap()
    );
}

#[test]
fn standalone_blight_spell_keeps_the_canonical_continuation() {
    let rules = crate::default_ruleset().unwrap();
    let compiler = OracleGrammarCompiler::shared().unwrap();
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000f003",
        "name": "Blight Probe",
        "layout": "normal",
        "type_line": "Instant",
        "oracle_text": "Blight 3.",
        "keywords": ["Blight"],
    }))
    .unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, super::CompilePath::Node);
    let node = result.unwrap();
    assert_eq!(
        node.abilities[0].program,
        vizier_content_magic::blight_program(3, vizier_rules::ProgramKind::Resolution, None)
            .unwrap()
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&node)).unwrap();
    crate::build_catalog(vec![node], &linked).unwrap();
}

#[test]
fn blight_after_draw_and_declined_payment_use_reconstructible_programs() {
    use vizier_rules::ProgramKind;
    let rules = crate::default_ruleset().unwrap();
    let compiler = OracleGrammarCompiler::shared().unwrap();
    for (text, amount, draw, payment) in [
        (
            "At the beginning of your end step, draw a card and blight 1.",
            1,
            Some(1),
            false,
        ),
        (
            "When this creature enters, you may pay {2}. If you don't, blight 2.",
            2,
            None,
            true,
        ),
    ] {
        let source = creature(text, &["Blight"]);
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert_eq!(
            path,
            super::CompilePath::Node,
            "{text}: {:?}",
            compiler.audit_nodes(&source)
        );
        let node = result.unwrap();
        let ability = &node.abilities[0];
        assert_eq!(
            ability.program,
            vizier_content_magic::blight_program(amount, ProgramKind::TriggerResolution, draw)
                .unwrap()
        );
        if payment {
            let spec = ability
                .spec
                .trigger
                .as_ref()
                .unwrap()
                .resolution_payment
                .as_ref()
                .unwrap();
            assert_eq!(spec.payer, crate::TriggerPlayer::AbilityController);
            assert_eq!(spec.effect_on, crate::ResolutionPaymentOutcome::Declined);
            assert!(matches!(
                spec.cost,
                crate::ResolutionPaymentCostSpec::Fixed(_)
            ));
        }
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&node)).unwrap();
        let catalog = crate::build_catalog(vec![node], &linked).unwrap();
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(rendered.plain_text(&catalog).unwrap(), text);
    }
}

#[test]
fn blight_refuses_amounts_and_several_players() {
    use super::bindings::{Extent, Resolution, Scope};
    use oracle_ir_grammar::model::ir;
    let actor = ir::PlayerSet::One(ir::PlayerRef::AbilityController);
    for amount in [
        ir::Expr::Constant(0),
        ir::Expr::Constant(-1),
        ir::Expr::AnnouncedX,
    ] {
        let action = ir::KeywordAction::Blight { amount };
        let operation = ir::Operation::Keyword {
            actor: actor.clone(),
            action: action.clone(),
        };
        let mut scope = Scope {
            resolution: Resolution::Triggered,
            ..Scope::default()
        };
        assert!(
            super::keyword_action::lower_keyword(
                &mut super::context::Lowering::default(),
                &mut scope,
                &operation,
                &actor,
                &action
            )
            .is_err()
        );
    }
    let action = ir::KeywordAction::Blight {
        amount: ir::Expr::Constant(1),
    };
    let operation = ir::Operation::Keyword {
        actor: actor.clone(),
        action: action.clone(),
    };
    // Where the one-instruction continuation cannot stand, the general
    // choice of a creature holds the wait (rule 701.68a).
    for (resolution, extent) in [
        (Resolution::Spell, Extent::Step),
        (Resolution::Activated, Extent::Whole),
        (Resolution::Triggered, Extent::Step),
    ] {
        let mut scope = Scope {
            resolution,
            extent,
            ..Scope::default()
        };
        super::keyword_action::lower_keyword(
            &mut super::context::Lowering::default(),
            &mut scope,
            &operation,
            &actor,
            &action,
        )
        .expect("lowers");
    }
    let mut scope = Scope {
        resolution: Resolution::Triggered,
        ..Scope::default()
    };
    assert!(
        super::keyword_action::lower_keyword(
            &mut super::context::Lowering::default(),
            &mut scope,
            &operation,
            &ir::PlayerSet::All,
            &action
        )
        .is_err()
    );
}

/// A creature card with the printed text and the keyword list a printing
/// gives it.
fn creature(oracle_text: &str, keywords: &[&str]) -> crate::CardSource {
    serde_json::from_value(serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000f002",
        "name": "Keyword Probe",
        "layout": "normal",
        "mana_cost": "{2}",
        "type_line": "Creature — Human",
        "oracle_text": oracle_text,
        "power": "2",
        "toughness": "2",
        "keywords": keywords,
    }))
    .expect("card source")
}

#[test]
fn grouped_landwalks_compile_with_node_path_and_printed_metadata() {
    let text = "Swampwalk, forestwalk (This creature can't be blocked as long as defending player controls a Swamp or a Forest.)";
    let source = creature(text, &["Landwalk", "Swampwalk", "Forestwalk"]);
    let rules = crate::default_ruleset().unwrap();
    let compiler = OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, super::CompilePath::Node, "{result:?}");
    let node = result.unwrap();
    assert!(node.card.keywords.iter().any(|k| k == "Swampwalk"));
    assert!(node.card.keywords.iter().any(|k| k == "Forestwalk"));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&node)).unwrap();
    let catalog = crate::build_catalog(vec![node], &linked).unwrap();
    let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    // The intrinsic-keyword renderer uses canonical term case.
    assert_eq!(
        report.plain_text(&catalog).unwrap(),
        "Swampwalk, Forestwalk"
    );
}

/// Each keyword retains its typed static or trigger contract.
#[test]
fn keyword_abilities_emit_typed_programs() {
    use vizier_rules::{Operation, RestrictionKind};
    let rules = crate::default_ruleset().unwrap();
    let compiler = OracleGrammarCompiler::shared().unwrap();
    for (text, keywords, colors, restriction, event) in [
        (
            "Protection from red\nFlying",
            &["Protection", "Flying"][..],
            vec![crate::ManaColor::Red],
            None,
            None,
        ),
        (
            "Protection from green\nFlying",
            &["Protection", "Flying"],
            vec![crate::ManaColor::Green],
            None,
            None,
        ),
        (
            "Protection from white\nFlying",
            &["Protection", "Flying"],
            vec![crate::ManaColor::White],
            None,
            None,
        ),
        (
            "Protection from artifacts\nFlying",
            &["Protection", "Flying"],
            vec![],
            Some(RestrictionKind::ProtectionFromArtifacts),
            None,
        ),
        (
            "Protection from instants\nFlying",
            &["Protection", "Flying"],
            vec![],
            Some(RestrictionKind::ProtectionFromInstants),
            None,
        ),
        (
            "Protection from red and from green\nFlying",
            &["Protection", "Flying"],
            vec![crate::ManaColor::Red, crate::ManaColor::Green],
            None,
            None,
        ),
        (
            "Ward {2}\nFlying",
            &["Ward", "Flying"],
            vec![],
            None,
            Some(crate::TriggerEventKind::BecomesTarget),
        ),
        (
            "Ward {1}{U}\nFlying",
            &["Ward", "Flying"],
            vec![],
            None,
            Some(crate::TriggerEventKind::BecomesTarget),
        ),
        (
            "Ward—Pay 3 life.\nFlying",
            &["Ward", "Flying"],
            vec![],
            None,
            Some(crate::TriggerEventKind::BecomesTarget),
        ),
        (
            "Prowess\nFlying",
            &["Prowess", "Flying"],
            vec![],
            None,
            Some(crate::TriggerEventKind::SpellCast),
        ),
        (
            "Flying, prowess",
            &["Flying", "Prowess"],
            vec![],
            None,
            Some(crate::TriggerEventKind::SpellCast),
        ),
        (
            "Flanking\nFlying",
            &["Flanking", "Flying"],
            vec![],
            None,
            Some(crate::TriggerEventKind::CreatureBlocks),
        ),
    ] {
        let node = compiler.compile(&creature(text, keywords), &rules).unwrap();
        for color in colors {
            assert!(
                node.abilities
                    .iter()
                    .any(|a| crate::decode_static_operation(&a.program)
                        == Ok(crate::StaticOperation::ProtectionFromColor {
                            color,
                            source_attachment_exempt: false
                        })),
                "{text}"
            );
        }
        if let Some(expected) = restriction {
            assert!(
                node.abilities.iter().any(|a| {
                    a.program.operations.iter().any(|op|
                matches!(op, Operation::EmitRestriction { kind, .. } if *kind == expected))
                }),
                "{text}"
            );
        }
        if let Some(expected) = event {
            assert!(
                node.abilities.iter().any(|a| a
                    .spec
                    .trigger
                    .as_ref()
                    .is_some_and(|t| t.event == expected)),
                "{text}"
            );
        }
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&node)).unwrap();
        let catalog = crate::build_catalog(vec![node], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}

#[test]
fn protection_each_lowers_every_quality_and_refuses_empty_or_unknown() {
    use oracle_ir_grammar::model::ir;
    let quality = |color| ir::Protection::Objects {
        kind: ir::ObjectKind::Any,
        filter: ir::ObjectFilter::Color(color),
    };
    let keyword = ir::Keyword::Protection(Box::new(ir::Protection::Each(vec![
        quality(ir::ManaColor::Blue),
        quality(ir::ManaColor::Black),
        quality(ir::ManaColor::Red),
    ])));
    let lowered =
        super::keyword::declared(&mut super::context::Lowering::default(), &keyword).unwrap();
    if let super::NodeAbility::Group(group) = lowered {
        assert_eq!(group.parts.len(), 3);
        assert_ne!(group.parts[0].ability, group.parts[1].ability);
        assert_ne!(group.parts[1].ability, group.parts[2].ability);
    } else {
        panic!("protection must emit a group")
    }

    let empty = ir::Keyword::Protection(Box::new(ir::Protection::Each(vec![])));
    assert!(super::keyword::declared(&mut super::context::Lowering::default(), &empty).is_err());
    let unknown = ir::Keyword::Protection(Box::new(ir::Protection::Each(vec![
        ir::Protection::EachWinningColor,
    ])));
    assert!(super::keyword::declared(&mut super::context::Lowering::default(), &unknown).is_err());
}

#[test]
fn compound_protection_with_reminder_uses_node_path() {
    let text = "First strike, protection from black and from red (This creature deals combat damage before creatures without first strike. It can't be blocked, targeted, dealt damage, or enchanted by anything black or red.)";
    let source = creature(text, &["First strike", "Protection"]);
    let rules = crate::default_ruleset().unwrap();
    let compiler = OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, super::CompilePath::Node, "{result:?}");
    let node = result.unwrap();
    assert_eq!(node.abilities.len(), 2);
    for color in [crate::ManaColor::Black, crate::ManaColor::Red] {
        assert!(
            node.abilities
                .iter()
                .any(|a| crate::decode_static_operation(&a.program)
                    == Ok(crate::StaticOperation::ProtectionFromColor {
                        color,
                        source_attachment_exempt: false
                    }))
        );
    }
    assert!(node.abilities.iter().all(|ability| ability.ordinal == 0));
}

/// A keyword's abilities render as the keyword as it is printed, from the
/// card and from the object that currently has them.
#[test]
fn keyword_abilities_render_their_printed_text() {
    use crate::{CoverageStatus, ReminderPolicy, RulesTextRenderer};
    let base = crate::default_ruleset().expect("ruleset");
    let compiler = OracleGrammarCompiler::shared().expect("grammar");
    for (text, keywords) in [
        ("Protection from red\nFlying", &["Protection", "Flying"][..]),
        (
            "Protection from red and from green\nFlying",
            &["Protection", "Flying"],
        ),
        ("Protection from artifacts", &["Protection"]),
        ("Ward {2}\nFlying", &["Ward", "Flying"]),
        ("Ward—Pay 3 life.", &["Ward"]),
        ("Flying, prowess", &["Flying", "Prowess"]),
        ("Prowess\nFlying", &["Prowess", "Flying"]),
        ("Flanking\nFlying", &["Flanking", "Flying"]),
        ("Flying, flanking", &["Flying", "Flanking"]),
        ("Flying, ward {2}", &["Flying", "Ward"]),
        ("Flying, protection from red", &["Flying", "Protection"]),
        (
            "Flying, first strike, protection from red",
            &["Flying", "First strike", "Protection"],
        ),
        (
            "Flying, protection from red and from green",
            &["Flying", "Protection"],
        ),
        (
            "Flying, first strike, vigilance, lifelink, protection from red and from green",
            &[
                "Flying",
                "Lifelink",
                "Vigilance",
                "First strike",
                "Protection",
            ],
        ),
    ] {
        let built = compiler
            .compile(&creature(text, keywords), &base)
            .expect("compiles");
        assert_eq!(built.coverage.status, CoverageStatus::Parsed, "{text}");
        assert!(
            built.abilities.iter().any(|a| a.display.is_some()),
            "{text}"
        );
        let evidence = crate::draft_evidence(std::slice::from_ref(&built)).expect("evidence");
        let source = serde_json::to_string(&creature(text, keywords)).expect("source");
        let bytes = crate::compile_oracle_fixture_artifact(&source, &evidence).expect("artifact");
        let catalog = crate::load_cardpack(&bytes).expect("loaded").catalog;
        let card = &catalog.cards[0];
        let face = catalog.face(card.default_face).expect("face");
        for policy in [ReminderPolicy::None, ReminderPolicy::Standard] {
            let renderer = RulesTextRenderer::new(&catalog, policy);
            let report = renderer.render_card(card.id);
            assert!(report.is_complete(), "{text}: {:?}", report.errors);
            let printed = report.plain_text(&catalog).expect("text");
            // The renderer capitalizes a keyword where the line leaves it
            // lowercase.
            if policy == ReminderPolicy::None {
                assert!(printed.eq_ignore_ascii_case(text), "{text}: {printed}");
            }
            let current = renderer.render_current(face.name, &face.abilities, &face.keywords, &[]);
            assert!(current.is_complete(), "{text}: {:?}", current.errors);
            assert_eq!(
                current.plain_text(&catalog).expect("text"),
                printed,
                "{text}"
            );
        }
    }
}

/// Keyword actions preserve their activation or trigger and executable operation.
#[test]
fn keyword_actions_emit_typed_programs() {
    use vizier_rules::{ActionKind, Operation, ProgramKind};
    let rules = crate::default_ruleset().unwrap();
    let compiler = OracleGrammarCompiler::shared().unwrap();
    for (text, expected, triggered, condition) in [
        (
            "{5}{G}{G}: Transform this creature.\nFlying",
            ActionKind::TransformObject,
            false,
            None,
        ),
        (
            "At the beginning of each upkeep, if no spells were cast last turn, transform this creature.\nFlying",
            ActionKind::TransformObject,
            true,
            Some(crate::TriggerConditionSpec::NoSpellsCastLastTurn),
        ),
        (
            "At the beginning of each upkeep, if a player cast two or more spells last turn, transform this creature.\nFlying",
            ActionKind::TransformObject,
            true,
            Some(crate::TriggerConditionSpec::PlayerCastTwoOrMoreSpellsLastTurn),
        ),
        (
            "When this creature enters, amass Orcs 2.\nFlying",
            ActionKind::Amass,
            true,
            None,
        ),
    ] {
        let node = compiler
            .compile(&creature(text, &["Flying"]), &rules)
            .unwrap();
        let ability = node
            .abilities
            .iter()
            .find(|a| {
                a.program.operations.iter().any(
                    |op| matches!(op, Operation::ApplyAction { kind, .. } if *kind == expected),
                )
            })
            .expect(text);
        if triggered {
            assert_eq!(ability.program.kind, ProgramKind::TriggerResolution);
            let trigger = ability.spec.trigger.as_ref().expect(text);
            assert_eq!(trigger.intervening_condition, condition, "{text}");
        } else {
            assert_eq!(ability.spec.kind, crate::AbilityKind::Activated);
            let activation = ability.spec.activation.as_ref().unwrap();
            assert_eq!(
                activation.mana_cost.as_ref().unwrap().symbols,
                [
                    crate::ManaSymbol::Generic(5),
                    crate::ManaSymbol::Kind(crate::ManaKind::Green),
                    crate::ManaSymbol::Kind(crate::ManaKind::Green),
                ]
            );
        }
        if expected == ActionKind::Amass {
            let inputs = ability
                .program
                .operations
                .iter()
                .find_map(|op| {
                    if let Operation::ApplyAction {
                        kind: ActionKind::Amass,
                        inputs,
                        ..
                    } = op
                    {
                        Some(inputs)
                    } else {
                        None
                    }
                })
                .unwrap();
            assert!(ability.program.operations.iter().any(|op| matches!(op,
                Operation::ConstInt { out, value: 2 } if *out == inputs[1])));
            assert!(ability.program.operations.iter().any(|op| matches!(op,
                Operation::ConstSubtype { out, value } if *out == inputs[2] && value == "Orc")));
        }
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&node)).unwrap();
        let catalog = crate::build_catalog(vec![node], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}

#[test]
fn landwalk_qualities_lower_to_existing_typed_restrictions() {
    use vizier_rules::{Operation, RestrictionKind};
    let compiler = OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    for (text, listed, kind) in [
        (
            "Legendary landwalk",
            "Legendary landwalk",
            RestrictionKind::LegendaryLandwalk,
        ),
        (
            "Snow landwalk",
            "Snow landwalk",
            RestrictionKind::SnowLandwalk,
        ),
        (
            "Snow forestwalk",
            "Snow forestwalk",
            RestrictionKind::SnowLandwalkSubtype,
        ),
        (
            "Snow swampwalk",
            "Snow swampwalk",
            RestrictionKind::SnowLandwalkSubtype,
        ),
    ] {
        // Grouped landwalk metadata is optional. Snow subtype walks
        // in the corpus have no standalone mechanic registration.
        let keywords = if kind == RestrictionKind::SnowLandwalkSubtype {
            Vec::new()
        } else {
            vec!["Landwalk", listed]
        };
        let source = creature(text, &keywords);
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert_eq!(path, super::CompilePath::Node, "{text}: {result:?}");
        let node = result.unwrap();
        assert!(node.abilities[0].program.operations.iter().any(
            |op| matches!(op, Operation::EmitRestriction { kind: actual, .. } if *actual == kind)
        ));
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&node)).unwrap();
        let catalog = crate::build_catalog(vec![node], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}

#[test]
fn landwalk_refuses_extra_or_disjunctive_qualities() {
    use oracle_ir_grammar::model::{
        ir::ObjectFilter as F,
        mtg_types::{SubType, SuperType},
    };
    for filter in [
        F::AnyOf(vec![
            F::Subtype(SubType::Forest),
            F::Supertype(SuperType::Snow),
        ]),
        F::AllOf(vec![
            F::Subtype(SubType::Forest),
            F::Supertype(SuperType::Snow),
            F::Subtype(SubType::Swamp),
        ]),
        F::Supertype(SuperType::Basic),
    ] {
        assert!(super::filter::landwalk_restriction(&filter).is_none());
    }
}

#[test]
fn grouped_typecycling_keeps_each_search_and_complete_display() {
    let rules = crate::default_ruleset().unwrap();
    let compiler = OracleGrammarCompiler::shared().unwrap();
    let text = "Mountaincycling {2}, forestcycling {2} ({2}, Discard this card: Search your library for a Mountain or Forest card, reveal it, put it into your hand, then shuffle.)";
    let source = creature(
        text,
        &["Cycling", "Typecycling", "Mountaincycling", "Forestcycling"],
    );
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, super::CompilePath::Node, "{result:?}");
    let node = result.unwrap();
    assert_eq!(node.abilities.len(), 2);
    assert_eq!(node.abilities[0].ordinal, node.abilities[1].ordinal);
    assert_eq!(node.abilities[0].display, node.abilities[1].display);
    for (ability, label) in node.abilities.iter().zip(["Mountain", "Forest"]) {
        assert_typecycling(ability, label);
    }
    assert_ne!(
        node.abilities[0].spec.resolution_object_choice,
        node.abilities[1].spec.resolution_object_choice
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&node)).unwrap();
    let catalog = crate::build_catalog(vec![node], &linked).unwrap();
    let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    assert!(
        report
            .plain_text(&catalog)
            .unwrap()
            .eq_ignore_ascii_case("Mountaincycling {2}, forestcycling {2}")
    );
}

fn assert_typecycling(ability: &crate::CompiledAbility, land: &str) {
    use vizier_rules::{ActionKind, Operation};
    let choice = ability.spec.resolution_object_choice.as_ref().unwrap();
    assert_eq!(
        choice.predicate,
        crate::TargetSpecPredicate::ZoneCards {
            zone: crate::AbilityZone::Library,
            card_types: vec![],
            required_supertypes: vec![],
            required_subtypes: vec![land.to_owned()],
        }
    );
    assert_eq!(
        (choice.minimum, choice.maximum, choice.reveal),
        (0, 1, true)
    );
    assert_eq!(choice.chooser, crate::TriggerPlayer::AbilityController);
    assert_eq!(
        choice.source_player,
        crate::TriggerPlayer::AbilityController
    );
    let activation = ability.spec.activation.as_ref().unwrap();
    assert_eq!(
        activation.mana_cost.as_ref().unwrap().symbols,
        [crate::ManaSymbol::Generic(2)]
    );
    assert_eq!(
        activation.active_zones.as_deref(),
        Some([crate::AbilityZone::Hand].as_slice())
    );
    for expected in [ActionKind::SearchRegion, ActionKind::ShuffleLibrary] {
        assert!(ability.program.operations.iter().any(|op| matches!(op,
            Operation::ApplyAction { kind, .. } if *kind == expected)));
    }
}

#[test]
fn basic_land_typecycling_operands_keep_their_search() {
    let rules = crate::default_ruleset().unwrap();
    let compiler = OracleGrammarCompiler::shared().unwrap();
    for land in ["Plains", "Island", "Swamp", "Mountain", "Forest"] {
        let keyword = format!("{land}cycling");
        let text = format!("{keyword} {{2}}");
        let source = creature(&text, &["Cycling", "Typecycling", &keyword]);
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert_eq!(path, super::CompilePath::Node, "{land}: {result:?}");
        let node = result.unwrap();
        assert_typecycling(&node.abilities[0], land);
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&node)).unwrap();
        let catalog = crate::build_catalog(vec![node], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}

#[test]
fn subtype_landwalk_and_subtype_damage_interception_bind_the_same_name() {
    let source = creature(
        "Desertwalk\nPrevent all damage that would be dealt to this creature by Deserts.",
        &["Landwalk", "Desertwalk"],
    );
    let rules = crate::default_ruleset().unwrap();
    let compiler = OracleGrammarCompiler::shared().unwrap();
    let (path, card) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, super::CompilePath::Node, "{card:?}");
    let card = card.unwrap();
    assert!(
        card.abilities
            .iter()
            .any(|ability| crate::decode_static_restriction(&ability.program)
                == Ok(crate::StaticRestriction::LandwalkSubtype {
                    subtype: "Desert".into()
                }))
    );
    assert!(
        card.abilities
            .iter()
            .any(|ability| crate::decode_static_restriction(&ability.program)
                == Ok(crate::StaticRestriction::DamageInterception {
                    source: crate::StaticDamageSource::Subtype("Desert".into()),
                    recipient: crate::StaticDamageRecipient::Source,
                    condition: crate::StaticDamageCondition::Always,
                    outcome: crate::StaticDamageOutcome::Prevent,
                }))
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    assert!(catalog.registries.subtypes.id_for("Desert").is_some());
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}
