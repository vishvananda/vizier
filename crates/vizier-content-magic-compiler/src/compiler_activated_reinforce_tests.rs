use crate::*;

fn source(kind: &str, text: &str) -> String {
    serde_json::json!({
        "oracle_id":"00000000-0000-4000-8000-000000007277", "name":"Generic Reinforcer",
        "layout":"normal", "type_line":kind, "power":"3", "toughness":"2",
        "oracle_text":text, "keywords":["Reinforce"]
    })
    .to_string()
}

fn oracle_codec_and_rendering() {
    let base = default_ruleset().unwrap();
    for (kind, amount, cost, word) in [
        ("Creature", 1, "{1}{W}", "a"),
        ("Instant", 2, "{2}{G}", "two"),
        ("Land", 3, "{1}{W}", "three"),
        ("Sorcery", 5, "{B/G}", "five"),
    ] {
        let keyword_text = format!("Reinforce {amount}—{cost}");
        let reminder = format!(
            "{keyword_text} ({cost}, Discard this card: Put {word} +1/+1 counter{} on target creature.)",
            if amount == 1 { "" } else { "s" }
        );
        for text in [&keyword_text, &reminder] {
            let source = source(kind, text);
            let compiled = compile_json_line(&source, &base).unwrap();
            let AbilityAst::ActivatedEffects {
                activation,
                effects,
                targets,
                ..
            } = &compiled.abilities[0].ast
            else {
                panic!("activation");
            };
            assert_eq!(activation.active_zones, Some(vec![AbilityZone::Hand]));
            assert_eq!(activation.timing, ActivationTiming::Any);
            assert_eq!(
                activation.source_disposition,
                ActivationSourceDisposition::Discard
            );
            assert!(!activation.taps_source);
            assert_eq!(targets.len(), 1);
            assert_eq!(
                targets[0].predicate,
                TargetSpecPredicate::PermanentTypes(vec![PermanentType::Creature])
            );
            assert_eq!(
                effects.as_slice(),
                [EffectSpec::Primitive(
                    EffectPrimitive::ChangeObjectCounters {
                        optional: false,
                        counter: Some(CounterKind::PlusOnePlusOne),
                        amount: CounterChangeAmount::Fixed(amount),
                        recipient: EffectRecipient::Target,
                    }
                )]
            );
            let evidence = draft_evidence(std::slice::from_ref(&compiled)).unwrap();
            let bytes = compile_cardpack_artifact(&source, &evidence).unwrap();
            let loaded = load_cardpack(&bytes).unwrap();
            assert_eq!(encode_cardpack(&loaded).unwrap(), bytes);
            for (policy, expected) in [
                (ReminderPolicy::None, &keyword_text),
                (ReminderPolicy::Standard, &reminder),
            ] {
                let report = RulesTextRenderer::new(&loaded.catalog, policy)
                    .render_card(loaded.catalog.cards[0].id);
                assert!(report.is_complete(), "{:?}", report.errors);
                assert_eq!(report.plain_text(&loaded.catalog).unwrap(), *expected);
            }
        }
    }
    let word_count = crate::compile_oracle_fixture(&source("Creature", "Reinforce two—{W}"), &base)
        .expect("Reinforce with a spelled-out counter count");
    assert!(matches!(
        word_count.abilities[0].spec.effects.as_slice(),
        [EffectSpec::Primitive(
            EffectPrimitive::ChangeObjectCounters {
                counter: Some(CounterKind::PlusOnePlusOne),
                amount: CounterChangeAmount::Fixed(2),
                recipient: EffectRecipient::Target,
                optional: false,
            }
        )]
    ));
    for text in ["Reinforce 2", "Reinforce 2—{W}: Draw a card."] {
        assert_eq!(
            audit_oracle_fixtures(&source("Creature", text), &base).cards[0].status,
            CoverageStatus::Unsupported
        );
    }
}

fn decoder_mutants() {
    let base = default_ruleset().unwrap();
    let compiled = compile_json_line(&source("Creature", "Reinforce 2—{W}"), &base).unwrap();
    let rules = ruleset_for_cards(&base, std::slice::from_ref(&compiled)).unwrap();
    let catalog = build_catalog(vec![compiled], &rules).unwrap();
    for mutation in 0..7 {
        let mut mutant = catalog.clone();
        let ability = &mut mutant.abilities[0];
        match mutation {
            0 => ability.activation.as_mut().unwrap().timing = ActivationTiming::Sorcery,
            1 => ability.active_zones.zones = vec![AbilityZone::Graveyard],
            2 => {
                ability.activation.as_mut().unwrap().source_disposition =
                    ActivationSourceDisposition::Exile;
            }
            3 => ability.targets[0].minimum = 0,
            4 => ability.targets[0].predicate = TargetPredicate::Player,
            5 => {
                let program =
                    &mut mutant.programs[ability.programs.resolution.unwrap().index() as usize];
                let counter = program
                    .operations
                    .iter()
                    .find_map(|op| match op {
                        vizier_rules::Operation::ProposeEvent { inputs, .. } => Some(inputs[1]),
                        _ => None,
                    })
                    .unwrap();
                for op in &mut program.operations {
                    if let vizier_rules::Operation::ConstInt { out, value } = op
                        && *out == counter
                    {
                        *value = CounterKind::MinusOneMinusOne.runtime_tag();
                    }
                }
            }
            6 => {
                let program =
                    &mut mutant.programs[ability.programs.resolution.unwrap().index() as usize];
                program
                    .operations
                    .insert(0, vizier_rules::Operation::Return);
            }
            _ => unreachable!(),
        }
        let report = RulesTextRenderer::new(&mutant, ReminderPolicy::Standard)
            .render_card(mutant.cards[0].id);
        assert!(!report.is_complete(), "accepted mutant {mutation}");
    }
}

// Run beside the accepted keyword-family test so the canonical test inventory stays fixed.
pub(crate) fn assert_reinforce_contract() {
    oracle_codec_and_rendering();
    decoder_mutants();
}
