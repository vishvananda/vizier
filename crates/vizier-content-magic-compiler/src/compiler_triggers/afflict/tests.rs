use crate::{CoverageStatus, ReminderPolicy, RulesTextRenderer, TriggerCapture};

fn compile(text: &str, keywords: &[&str]) -> crate::CompiledCard {
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000aff1",
        "name": "Generic Afflict Subject", "layout": "normal", "type_line": "Creature",
        "power": "2", "toughness": "3", "oracle_text": text, "keywords": keywords,
    });
    crate::compile_json_line(&source.to_string(), &crate::default_ruleset().unwrap()).unwrap()
}

pub(crate) fn afflict_compiles_renders_and_roundtrips_numeric_and_independent_instances() {
    for (text, keywords, amounts) in [
        ("Afflict 0", vec![], vec![0]),
        ("Afflict 1", vec![], vec![1]),
        ("Afflict 12", vec!["Afflict"], vec![12]),
        (
            "Afflict 2 (Whenever this creature becomes blocked, defending player loses 2 life.)",
            vec!["Afflict"],
            vec![2],
        ),
        ("Flying, afflict 3", vec!["Flying", "Afflict"], vec![3]),
        ("Afflict 1\nAfflict 2", vec!["Afflict"], vec![1, 2]),
        ("Afflict 1, afflict 2", vec!["Afflict"], vec![1, 2]),
    ] {
        let card = compile(text, &keywords);
        assert_eq!(card.coverage.status, CoverageStatus::Parsed, "{text}");
        assert_eq!(card.abilities.len(), amounts.len(), "{text}");
        for (ability, amount) in card.abilities.iter().zip(&amounts) {
            let trigger = ability.spec.trigger.as_ref().unwrap();
            assert_eq!(trigger.event, crate::TriggerEventKind::BecomesBlocked);
            assert_eq!(trigger.subject, crate::TriggerSubject::Source);
            assert!(trigger.additional_events.is_empty());
            assert!(ability.spec.targets.is_empty());
            assert_eq!(
                ability.spec.effects,
                [crate::EffectSpec::TriggerPlayerChange {
                    effect: crate::TriggerEffect::LoseLife {
                        player: crate::TriggerPlayer::DefendingPlayer,
                        amount: *amount,
                    },
                }]
            );
        }
        let rules = crate::default_ruleset().unwrap();
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card.clone()], &linked).unwrap();
        for ability in &catalog.abilities {
            assert_eq!(
                ability.trigger.as_ref().unwrap().captures,
                [TriggerCapture::DefendingPlayer]
            );
        }
        for policy in [ReminderPolicy::None, ReminderPolicy::Standard] {
            let report = RulesTextRenderer::new(&catalog, policy).render_card(catalog.cards[0].id);
            assert!(report.is_complete(), "{text}: {:?}", report.errors);
            let rendered = report.plain_text(&catalog).unwrap();
            for amount in &amounts {
                assert!(rendered.contains(&format!("Afflict {amount} (Whenever this creature becomes blocked, defending player loses {amount} life.)")), "{rendered}");
            }
            assert!(!rendered.lines().any(|line| line == "Afflict"));
        }
        let evidence = crate::draft_evidence(std::slice::from_ref(&card)).unwrap();
        let source = serde_json::json!({
            "oracle_id":"00000000-0000-4000-8000-00000000aff1", "name":"Generic Afflict Subject",
            "layout":"normal", "type_line":"Creature", "power":"2", "toughness":"3",
            "oracle_text":text, "keywords":keywords,
        })
        .to_string();
        let bytes = crate::compile_cardpack_artifact(&source, &evidence).unwrap();
        let loaded = crate::load_cardpack(&bytes).unwrap();
        assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
    }
}

pub(crate) fn afflict_renderer_rejects_trigger_and_effect_mutants() {
    let rules = crate::default_ruleset().unwrap();
    let card = compile("Afflict 2", &["Afflict"]);
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let base = crate::build_catalog(vec![card], &linked).unwrap();
    for mutation in 0..5 {
        let mut catalog = base.clone();
        let trigger = catalog.abilities[0].trigger.as_mut().unwrap();
        match mutation {
            0 => trigger.event = crate::TriggerEventKind::BecomesBlocking,
            1 => trigger.captures.clear(),
            2 => trigger.subject = crate::TriggerSubject::Any,
            3 | 4 => {
                let program = catalog
                    .programs
                    .iter_mut()
                    .find(|program| program.kind == vizier_rules::ProgramKind::TriggerResolution)
                    .unwrap();
                if mutation == 3 {
                    let vizier_rules::Operation::ConstInt { value, .. } =
                        &mut program.operations[0]
                    else {
                        panic!("amount")
                    };
                    *value = 2;
                } else {
                    let vizier_rules::Operation::ProposeEvent { kind, .. } =
                        &mut program.operations[1]
                    else {
                        panic!("proposal")
                    };
                    *kind = vizier_rules::ProposalKind::Damage;
                }
            }
            _ => unreachable!(),
        }
        let report =
            RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
        assert!(!report.is_complete(), "mutant {mutation}");
    }
}
