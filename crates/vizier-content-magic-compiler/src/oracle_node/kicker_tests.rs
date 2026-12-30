use super::CompilePath;

#[test]
fn kicker_binds_cost_and_independent_spell_bodies() {
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    for (id, name, mana, text) in [
        (
            "6798163a-864f-4844-96b1-77585a7e7ab4",
            "Roil Eruption",
            "{1}{R}",
            "Kicker {5}\nRoil Eruption deals 3 damage to any target. If this spell was kicked, it deals 5 damage instead.",
        ),
        (
            "bb377cf8-29ee-489e-86a9-93f4dc2ae02e",
            "Field Research",
            "{2}{U}",
            "Kicker {2}{U} (You may pay an additional {2}{U} as you cast this spell.)\nDraw two cards. If this spell was kicked, draw three cards instead.",
        ),
    ] {
        let card: crate::CardSource = serde_json::from_value(serde_json::json!({
            "oracle_id":id,"name":name,"layout":"normal","mana_cost":mana,"type_line":"Sorcery",
            "oracle_text":text,"keywords":["Kicker"]
        }))
        .unwrap();
        let (path, result) = grammar.compile_with_path(&card, &rules);
        assert_eq!(path, CompilePath::Node, "{name}: {result:?}");
        let compiled = result.unwrap();
        assert!(compiled.kicker_costs[0].is_some(), "{name}");
        assert!(matches!(
            compiled.abilities[0].program.operations.first(),
            Some(vizier_rules::Operation::Query {
                kind: vizier_rules::QueryKind::SpellWasKicked,
                ..
            })
        ));
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&compiled)).unwrap();
        let catalog = crate::build_catalog(vec![compiled], &linked).unwrap();
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{name}: {:?}", rendered.errors);
        let expected = if name == "Field Research" {
            "Kicker {2}{U}\nDraw two cards. If this spell was kicked, draw three cards instead."
        } else {
            text
        };
        assert_eq!(rendered.plain_text(&catalog).unwrap(), expected, "{name}");
        if name == "Field Research" {
            let standard = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::Standard)
                .render_card(catalog.cards[0].id);
            assert!(standard.is_complete(), "{:?}", standard.errors);
            assert_eq!(standard.plain_text(&catalog).unwrap(), text);
        }
    }
}

/// Rules 601.2b and 601.2c: the kicker choice comes before the targets, so a
/// kicked spell that takes another number of targets has its own form.
#[test]
fn a_kicked_target_count_is_a_form_of_its_own() {
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let card: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"00000000-0000-4000-8000-00000000be20", "name":"Blood Beckoning",
        "layout":"normal", "mana_cost":"{B}", "type_line":"Sorcery",
        "oracle_text":"Kicker {3}\nReturn target creature card from your graveyard to your hand. If this spell was kicked, instead return two target creature cards from your graveyard to your hand.",
        "keywords":["Kicker"]
    }))
    .unwrap();
    let card = grammar.compile(&card, &rules).unwrap();
    let choice = card
        .abilities
        .iter()
        .find_map(|ability| ability.spec.mode_choice.as_ref())
        .expect("two forms");
    assert_eq!(
        choice.extension.branch,
        Some(crate::CastingBranchSpec::Kicker)
    );
    let counts = choice
        .modes
        .iter()
        .map(|mode| {
            mode.targets
                .iter()
                .map(|target| (target.minimum, target.maximum))
                .collect::<Vec<_>>()
        })
        .collect::<Vec<_>>();
    assert_eq!(counts, [vec![(1, 1)], vec![(2, 2)]]);
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn kicker_reads_computed_target_counts_and_adds_a_continuous_effect() {
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let compile = |name: &str, text: &str| {
        let card: crate::CardSource = serde_json::from_value(serde_json::json!({
            "oracle_id":"00000000-0000-4000-8000-00000000be20", "name":name,
            "layout":"normal", "mana_cost":"{1}{R}", "type_line":"Sorcery",
            "oracle_text":text, "keywords":["Kicker"]
        }))
        .unwrap();
        grammar.compile_with_path(&card, &rules).1
    };
    // The kicked spell takes exactly X targets, and X is counted as they are
    // chosen (rule 601.2c).
    let card = compile(
        "Blood Beckoning",
        "Kicker {3}\nReturn target creature card from your graveyard to your hand. If this spell was kicked, instead return X target creature cards from your graveyard to your hand, where X is the number of creatures you control.",
    )
    .unwrap();
    let kicked = card
        .abilities
        .iter()
        .find_map(|ability| ability.spec.mode_choice.as_ref())
        .and_then(|choice| choice.modes.get(1))
        .expect("the kicked body");
    assert!(
        matches!(
            kicked.targets.as_slice(),
            [crate::TargetSpec {
                minimum: 0,
                predicate: crate::TargetSpecPredicate::Related {
                    relation: vizier_content_magic::TargetRelation::ExactCount(
                        crate::TargetSpecPredicateInput::Counted(_)
                    ),
                    ..
                },
                ..
            }]
        ),
        "{:?}",
        kicked.targets
    );
    assert!(
        compile(
            "Colossal Growth",
            "Kicker {1}{R}\nTarget creature gets +4/+2 until end of turn. If this spell was kicked, it also gains trample and haste until end of turn.",
        )
        .is_ok()
    );
}

#[test]
fn multikicker_count_is_captured_at_source_entry() {
    use vizier_rules::{Operation, ValueType};
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let mut source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"7f31aa43-cf75-4488-b47f-e16e923a2d01","name":"Lightkeeper of Emeria",
        "layout":"normal", "type_line":"Creature — Angel", "mana_cost":"{3}{W}",
        "power":"2","toughness":"4","keywords":["Multikicker","Flying"],
        "oracle_text":"Multikicker {W} (You may pay an additional {W} any number of times as you cast this spell.)\nFlying\nWhen this creature enters, you gain 2 life for each time it was kicked."
    })).unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(
        path,
        CompilePath::Node,
        "{:?}",
        compiler.audit_nodes(&source)
    );
    let card = result.unwrap();
    let payment = card.kicker_costs[0].as_ref().unwrap();
    assert!(payment.repeatable);
    assert_eq!(payment.mana_cost.symbols.len(), 1);
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    let ability = catalog
        .abilities
        .iter()
        .find(|a| {
            a.trigger
                .as_ref()
                .is_some_and(|t| t.captures == [crate::TriggerCapture::TimesKicked])
        })
        .unwrap();
    let program = catalog
        .program(ability.programs.resolution.unwrap())
        .unwrap();
    let [player, times] = program.parameters.as_slice() else {
        panic!("{program:?}")
    };
    assert_eq!(player.value_type, ValueType::Player);
    assert_eq!(times.value_type, ValueType::Int);
    assert!(
        matches!(program.operations.as_slice(),
        [Operation::ConstInt {out:factor,value:2},Operation::CheckedMultiply{out:amount,left,right},Operation::ProposeEvent {kind: vizier_rules::ProposalKind::LifeChange,inputs},Operation::Return]
            if ((left==factor && right==times)||(right==factor && left==times)) && inputs.as_slice()==[*player,*amount]),
        "{program:?}"
    );
    let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    source.oracle_text = Some(
        "Flying\nWhen this creature enters, you gain 2 life for each time it was kicked."
            .to_owned(),
    );
    source.keywords = vec!["Flying".into()];
    let no_cost = compiler
        .compile(&source, &rules)
        .expect("zero payments without kicker");
    assert!(no_cost.kicker_costs.iter().all(Option::is_none));
}

fn counted_discard_program() -> (vizier_rules::Program, vizier_rules::Register) {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let input = serde_json::from_value(serde_json::json!({
        "oracle_id":"93e1d3a6-e12f-4a0a-be0f-fbf568d89f1a","name":"Bloodhusk Ritualist",
        "layout":"normal", "type_line":"Creature — Vampire Shaman", "mana_cost":"{2}{B}",
        "power":"2","toughness":"2","keywords":["Multikicker"],
        "oracle_text":"Multikicker {B} (You may pay an additional {B} any number of times as you cast this spell.)\nWhen this creature enters, target opponent discards a card for each time it was kicked."
    })).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = compiler.compile_with_path(&input, &rules);
    assert_eq!(
        path,
        CompilePath::Node,
        "{:?}",
        compiler.audit_nodes(&input)
    );
    let card = result.unwrap();
    assert!(card.kicker_costs[0].as_ref().unwrap().repeatable);
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    let ability = catalog
        .abilities
        .iter()
        .find(|a| {
            a.trigger
                .as_ref()
                .is_some_and(|t| t.captures == [crate::TriggerCapture::TimesKicked])
        })
        .unwrap();
    let program = catalog
        .program(ability.programs.resolution.unwrap())
        .unwrap();
    let count = program
        .parameters
        .iter()
        .find(|p| p.value_type == vizier_rules::ValueType::Int)
        .unwrap();
    (program.clone(), *count)
}

#[test]
fn multikicker_entry_binds_the_target_and_their_private_discard() {
    let (program, count) = counted_discard_program();
    assert!(super::frame::entry_discard::bound(&program, count));
}

#[test]
fn kicker_count_refuses_a_targeted_discard_decision() {
    use super::frame::entry_discard::bound;
    use vizier_rules::{Operation, Register, ValueType};

    let (mut program, count) = counted_discard_program();
    assert!(!bound(&program, Register::new(u16::MAX, ValueType::Int)));
    let Operation::ApplyAction { inputs, .. } = &mut program.operations[1] else {
        unreachable!()
    };
    inputs[1] = Register::new(u16::MAX, ValueType::Player);
    assert!(!bound(&program, count));
}

#[test]
fn multikicker_and_replicate_keep_distinct_casting_operands() {
    use crate::compiler::keyword_procedures::PaymentCapture;
    use vizier_content_magic::ReplicateCost;

    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    for (kicker, replicate) in [("{0}", "{0}"), ("{2}", "{U}")] {
        let source = serde_json::from_value(serde_json::json!({
            "oracle_id":"00000000-0000-4000-8000-000000099111",
            "name":"Generic Combined Costs", "layout":"normal", "type_line":"Instant",
            "mana_cost":"{0}", "keywords":["Multikicker", "Replicate"],
            "oracle_text":format!("Multikicker {kicker}\nReplicate {replicate}\nYou gain 1 life.")
        }))
        .unwrap();
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert_eq!(path, CompilePath::Node, "{result:?}");
        let card = result.unwrap();
        let cost = card.kicker_costs[0].as_ref().unwrap();
        assert!(cost.repeatable);
        assert!(
            card.frame_syntax
                .iter()
                .any(|receipt| receipt.value().subject == crate::FrameSyntaxSubject::KickerCost)
        );
        let payments: Vec<_> = card
            .abilities
            .iter()
            .filter_map(|ability| match &ability.payment_capture {
                Some(PaymentCapture::Replicate(ReplicateCost::Mana(mana))) => Some(mana),
                _ => None,
            })
            .collect();
        assert_eq!(payments.len(), 1);
        if kicker != replicate {
            assert_eq!(cost.mana_cost.symbols, [crate::ManaSymbol::Generic(2)]);
            assert_eq!(
                payments[0].symbols,
                [crate::ManaSymbol::Kind(crate::ManaKind::Blue)]
            );
        }
        let replicate_cost = (*payments[0]).clone();
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        assert!(catalog.abilities.iter().any(|ability| {
            ability.trigger.as_ref().is_some_and(|trigger| {
                trigger.captures.iter().any(|capture| {
                    matches!(capture, crate::TriggerCapture::ReplicatePayments(ReplicateCost::Mana(id))
                        if catalog.cost(*id) == Some(&replicate_cost))
                })
            })
        }));
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
    }
}

#[test]
fn kicker_and_replicate_refuse_extra_casting_declarations() {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let source = serde_json::from_value(serde_json::json!({
        "oracle_id":"00000000-0000-4000-8000-000000099112",
        "name":"Extra Casting Cost", "layout":"normal", "type_line":"Instant",
        "mana_cost":"{0}", "keywords":["Multikicker", "Replicate", "Buyback"],
        "oracle_text":"Multikicker {0}\nReplicate {0}\nBuyback {1}\nYou gain 1 life."
    }))
    .unwrap();
    let (_, result) = compiler.compile_with_path(&source, &rules);
    assert!(result.is_err());
}
