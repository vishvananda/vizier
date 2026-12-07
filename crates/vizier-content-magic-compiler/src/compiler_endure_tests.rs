//! Endure contract assertions executed by the accepted counter-mechanics test.
use crate::{ReminderPolicy, RulesTextRenderer};

pub(crate) fn assertions() {
    endure_compiles_renders_and_round_trips_choices_quantities_and_reminders();
    endure_refuses_malformed_quantities_subjects_and_changed_graphs();
    endure_renderer_rejects_wrong_token_and_mutated_trigger();
}

fn source(text: &str) -> String {
    serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000ed01",
        "name": "Generic Enduring Subject", "layout": "normal", "type_line": "Creature — Warrior",
        "power": "2", "toughness": "3", "oracle_text": text, "keywords": ["Endure"],
    })
    .to_string()
}

fn endure_compiles_renders_and_round_trips_choices_quantities_and_reminders() {
    let rules = crate::default_ruleset().unwrap();
    for text in [
        "When this creature enters, it endures 1. (Put a +1/+1 counter on it or create a 1/1 white Spirit creature token.)",
        "{1}: This creature endures 2.",
    ] {
        let source = source(text);
        let compiled =
            crate::compile_json_line(&source, &rules).unwrap_or_else(|e| panic!("{text}: {e:?}"));
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&compiled)).unwrap();
        let evidence = crate::draft_evidence(std::slice::from_ref(&compiled))
            .unwrap_or_else(|e| panic!("{text}: {e:?}; ability: {:?}", compiled.abilities[0]));
        let mut catalog = crate::build_catalog(vec![compiled], &linked).unwrap();
        for policy in [ReminderPolicy::None, ReminderPolicy::Standard] {
            let report = RulesTextRenderer::new(&catalog, policy).render_card(catalog.cards[0].id);
            assert!(report.is_complete(), "{text}: {:?}", report.errors);
            assert_eq!(report.plain_text(&catalog).unwrap(), text);
        }
        let artifact = crate::compile_cardpack_artifact(&source, &evidence).unwrap();
        let restored = crate::load_cardpack(&artifact).unwrap();
        // The artifact stores color order only for multicolored tokens.
        for token in &mut catalog.tokens {
            if token.printed_colors.len() == 1 {
                token.printed_colors.clear();
            }
        }
        assert_eq!(restored.catalog, catalog);
        assert_eq!(crate::encode_cardpack(&restored).unwrap(), artifact);
    }
}

fn endure_refuses_malformed_quantities_subjects_and_changed_graphs() {
    let rules = crate::default_ruleset().unwrap();
    for text in [
        "When this creature enters, it endures.",
        "When this creature enters, it endures -1.",
        "When this creature enters, it endures 65536.",
        "When this creature enters, target opponent endures 2.",
        "When this creature enters, it endures 2 extra.",
    ] {
        assert!(
            crate::compile_json_line(&source(text), &rules).is_err(),
            "{text}"
        );
    }
    for amount in [0, 1, 2, 12] {
        let program = vizier_content_magic::endure_program::program(
            amount,
            vizier_rules::ProgramKind::TriggerResolution,
        )
        .unwrap();
        assert!(vizier_content_magic::endure_program::matches(
            &program, amount
        ));
        assert!(!vizier_content_magic::endure_program::matches(
            &program,
            amount + 1
        ));
        if amount == 0 {
            assert_eq!(program.operations, [vizier_rules::Operation::Return]);
            continue;
        }
        let mut mutant = program;
        let vizier_rules::Operation::If {
            else_operations, ..
        } = &mut mutant.operations[7]
        else {
            unreachable!();
        };
        else_operations.clear();
        assert!(!vizier_content_magic::endure_program::matches(
            &mutant, amount
        ));
    }
}

fn endure_renderer_rejects_wrong_token_and_mutated_trigger() {
    let rules = crate::default_ruleset().unwrap();
    let compiled =
        crate::compile_json_line(&source("When this creature enters, it endures 2."), &rules)
            .unwrap();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&compiled)).unwrap();
    let catalog = crate::build_catalog(vec![compiled], &linked).unwrap();
    let mut mutant = catalog.clone();
    mutant.tokens[0].toughness = Some(crate::NumberExpr::Constant(3));
    assert!(
        !RulesTextRenderer::new(&mutant, ReminderPolicy::None)
            .render_card(mutant.cards[0].id)
            .is_complete()
    );
    let mut mutant = catalog;
    mutant.abilities[0].trigger.as_mut().unwrap().exclude_source = true;
    assert!(
        !RulesTextRenderer::new(&mutant, ReminderPolicy::None)
            .render_card(mutant.cards[0].id)
            .is_complete()
    );
}
