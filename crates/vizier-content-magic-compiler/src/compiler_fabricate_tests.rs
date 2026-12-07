use crate::{ReminderPolicy, RulesTextRenderer};

#[test]
fn printed_cayth_grants_a_distinct_fabricate_trigger_to_other_nontokens() {
    let text = "Fabricate 1 (When this creature enters, put a +1/+1 counter on it or create a 1/1 colorless Servo artifact creature token.)\nOther nontoken creatures you control have fabricate 1.\n{2}, {T}: Choose one —\n• Populate.\n• Proliferate.";
    let source = serde_json::json!({
        "oracle_id":"d18a014e-16a0-4641-9546-ff3729437eed", "name":"Cayth, Famed Mechanist",
        "layout":"normal", "type_line":"Legendary Creature — Dwarf Artificer",
        "mana_cost":"{1}{U}{R}{W}", "power":"3", "toughness":"3",
        "oracle_text":text, "keywords":["Fabricate", "Populate", "Proliferate"]
    })
    .to_string();
    let rules = crate::default_ruleset().unwrap();
    let mut card = crate::compile_oracle_fixture(&source, &rules).unwrap();
    let grant = card
        .abilities
        .iter()
        .find(|ability| matches!(ability.ast, crate::AbilityAst::StaticGrantAbility { .. }))
        .unwrap();
    let crate::AbilityAst::StaticGrantAbility {
        selector, granted, ..
    } = &grant.ast
    else {
        unreachable!()
    };
    assert_eq!(
        selector.controller,
        crate::StaticControllerScope::SourceController
    );
    assert_eq!(
        selector.object_relation,
        crate::StaticObjectRelation::OtherNontokenThanSource
    );
    assert_eq!(selector.permanent_types, [crate::PermanentType::Creature]);
    assert!(
        matches!(granted.as_ref(), crate::AbilityAst::TriggeredEffects { effects, .. } if matches!(effects.as_slice(), [crate::EffectSpec::Fabricate { amount: 1, .. }]))
    );
    let choice = card
        .abilities
        .iter()
        .find_map(|ability| ability.spec.mode_choice.as_ref())
        .expect("printed activated modal ability");
    assert_eq!((choice.minimum, choice.maximum), (1, 1));
    assert_eq!(choice.modes.len(), 2);
    assert!(matches!(
        choice.modes[0].effects.as_slice(),
        [crate::EffectSpec::Populate {
            times: crate::NumberExpr::Constant(1)
        }]
    ));
    assert!(matches!(
        choice.modes[1].effects.as_slice(),
        [crate::EffectSpec::Proliferate {
            times: crate::NumberExpr::Constant(1)
        }]
    ));
    for ability in &mut card.abilities {
        ability.source.clear();
    }
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    let report =
        RulesTextRenderer::new(&catalog, ReminderPolicy::Standard).render_card(catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    assert_eq!(report.plain_text(&catalog).unwrap(), text);
    let no_reminders =
        RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
    assert!(no_reminders.is_complete(), "{:?}", no_reminders.errors);
    assert_eq!(no_reminders.plain_text(&catalog).unwrap(), text);
}

fn source(text: &str) -> String {
    serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000fab1",
        "name": "Generic Fabricator", "layout": "normal", "type_line": "Creature — Artificer",
        "power": "2", "toughness": "3", "oracle_text": text, "keywords": if text.contains("Flying") { vec!["Flying", "Fabricate"] } else { vec!["Fabricate"] },
    }).to_string()
}

fn compile(text: &str) -> Result<crate::CompiledCard, Box<crate::CardCoverage>> {
    crate::compile_json_line(&source(text), &crate::default_ruleset().unwrap())
}

pub(crate) fn fabricate_quantities_reminders_composition_and_catalog_roundtrip() {
    for text in [
        "Fabricate 0",
        "Fabricate 1",
        "Fabricate 2",
        "Fabricate 3",
        "Fabricate 12",
        "Fabricate 1 (When this creature enters, put a +1/+1 counter on it or create a 1/1 colorless Servo artifact creature token.)",
        "Fabricate 2 (When this creature enters, put two +1/+1 counters on it or create two 1/1 colorless Servo artifact creature tokens.)",
        "Flying\nFabricate 2",
        "Fabricate 1\nFabricate 2",
    ] {
        let compiled = compile(text).unwrap_or_else(|e| panic!("{text}: {e:?}"));
        let rules = crate::default_ruleset().unwrap();
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&compiled)).unwrap();
        let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).unwrap();
        let catalog = crate::build_catalog(vec![compiled], &linked).unwrap();
        for policy in [ReminderPolicy::None, ReminderPolicy::Standard] {
            let report = RulesTextRenderer::new(&catalog, policy).render_card(catalog.cards[0].id);
            assert!(report.is_complete(), "{text}: {:?}", report.errors);
            let rendered = report.plain_text(&catalog).unwrap();
            if !text.contains("Flying") && !text.contains('\n') && !text.contains(',') {
                assert_eq!(rendered, text);
            }
        }
        let artifact = crate::compile_cardpack_artifact(&source(text), &evidence).unwrap();
        let restored = crate::load_cardpack(&artifact).unwrap();
        assert_eq!(restored.catalog, catalog);
        assert_eq!(crate::encode_cardpack(&restored).unwrap(), artifact);
    }
}

pub(crate) fn fabricate_refuses_invalid_numbers_and_decodes_exact_branches() {
    for text in [
        "Fabricate",
        "Fabricate X",
        "Fabricate -1",
        "Fabricate 2 extra",
        "Fabricate 9223372036854775808",
    ] {
        assert!(compile(text).is_err(), "{text}");
    }
    for amount in [0, 1, 2, 12] {
        let program = vizier_content_magic::fabricate_program::program(amount).unwrap();
        assert_eq!(
            vizier_content_magic::fabricate_program::decode(&program),
            Some(amount)
        );
        let mut mutant = program.clone();
        let vizier_rules::Operation::If {
            else_operations, ..
        } = &mut mutant.operations[4]
        else {
            unreachable!()
        };
        else_operations.clear();
        assert_eq!(
            vizier_content_magic::fabricate_program::decode(&mutant),
            None
        );
        let mut mutant = program;
        let vizier_rules::Operation::If {
            then_operations, ..
        } = &mut mutant.operations[4]
        else {
            unreachable!()
        };
        let vizier_rules::Operation::If {
            then_operations, ..
        } = &mut then_operations[2]
        else {
            unreachable!()
        };
        let vizier_rules::Operation::ConstInt { value, .. } = &mut then_operations[1] else {
            unreachable!()
        };
        *value = crate::CounterKind::Charge.runtime_tag();
        assert_eq!(
            vizier_content_magic::fabricate_program::decode(&mutant),
            None
        );
    }
}

pub(crate) fn fabricate_renderer_refuses_changed_token_and_trigger_contracts() {
    let compiled = compile("Fabricate 2").unwrap();
    let rules = crate::default_ruleset().unwrap();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&compiled)).unwrap();
    let original = crate::build_catalog(vec![compiled], &linked).unwrap();
    let mut mutant = original.clone();
    mutant.tokens[0].power = Some(crate::NumberExpr::Constant(2));
    assert!(
        !RulesTextRenderer::new(&mutant, ReminderPolicy::None)
            .render_card(mutant.cards[0].id)
            .is_complete()
    );
    let mut mutant = original;
    mutant.abilities[0].trigger.as_mut().unwrap().exclude_source = true;
    assert!(
        !RulesTextRenderer::new(&mutant, ReminderPolicy::None)
            .render_card(mutant.cards[0].id)
            .is_complete()
    );
}
