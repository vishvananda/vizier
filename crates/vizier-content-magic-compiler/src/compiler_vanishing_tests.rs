use crate::*;
use vizier_rules::{Operation, ProgramKind};

fn source(text: &str, permanent_type: &str) -> String {
    serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000006263",
        "name":"Generic Vanishing Subject", "layout":"normal", "type_line":permanent_type,
        "oracle_text":text, "keywords":["Vanishing"],
        "power": if permanent_type == "Creature" { Some("3") } else { None },
        "toughness": if permanent_type == "Creature" { Some("4") } else { None }})
    .to_string()
}

pub(crate) fn vanishing_compiles_renders_roundtrips_and_rejects_mutants() {
    for (text, kind, count) in [
        ("Vanishing", "Enchantment", 2),
        ("Vanishing 0", "Creature", 3),
        ("Vanishing 1", "Artifact", 3),
        ("Vanishing 12", "Creature", 3),
        (
            "Vanishing 2 (This creature enters with two time counters on it. At the beginning of your upkeep, remove a time counter from it. When the last is removed, sacrifice it.)",
            "Creature",
            3,
        ),
        ("Vanishing 2\nVanishing 4", "Creature", 6),
    ] {
        let ruleset = default_ruleset().unwrap();
        let card = crate::compile_oracle_fixture(&source(text, kind), &ruleset).unwrap();
        assert_eq!(card.abilities.len(), count);
        let evidence = draft_evidence(&[card]).unwrap();
        let bytes = crate::compile_oracle_fixture_artifact(&source(text, kind), &evidence).unwrap();
        let pack = load_cardpack(&bytes).unwrap();
        assert_eq!(encode_cardpack(&pack).unwrap(), bytes);
        let renderer = RulesTextRenderer::new(&pack.catalog, ReminderPolicy::None);
        let report = renderer.render_card(pack.catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        let output = report.plain_text(&pack.catalog).unwrap();
        assert_eq!(output, text.split(" (").next().unwrap());
        // Each of the independent clauses is necessary for this keyword contract.
        for index in 0..pack.catalog.abilities.len() {
            let mut mutant = pack.catalog.clone();
            let ability = &mut mutant.abilities[index];
            if let Some(trigger) = &mut ability.trigger {
                trigger.event = TriggerEventKind::DrawCard;
            } else {
                ability.programs.replacement = None;
            }
            assert!(
                !RulesTextRenderer::new(&mutant, ReminderPolicy::None)
                    .render_card(mutant.cards[0].id)
                    .is_complete()
            );
        }
        for index in 0..pack.catalog.programs.len() {
            let mut mutant = pack.catalog.clone();
            let operations = &mut mutant.programs[index].operations;
            if let Some(Operation::ConstInt { value, .. }) = operations
                .iter_mut()
                .find(|op| matches!(op, Operation::ConstInt { .. }))
            {
                *value += 1;
            } else {
                operations.clear();
            }
            // Changing the printed entry number remains a different valid keyword.
            if pack.catalog.programs[index].kind != ProgramKind::Replacement {
                assert!(
                    !RulesTextRenderer::new(&mutant, ReminderPolicy::None)
                        .render_card(mutant.cards[0].id)
                        .is_complete()
                );
            }
        }
    }
    let ruleset = default_ruleset().unwrap();
    for text in [
        "Vanishing X",
        "Vanishing -1",
        "Vanishing 2 extra",
        "Vanishingly 2",
        "Vanishing 1.5",
        "Vanishing 4294967296",
    ] {
        assert!(
            crate::compile_oracle_fixture(&source(text, "Creature"), &ruleset).is_err(),
            "{text}"
        );
    }
}
