use vizier_rules::{ActionKind, DecisionKind, Operation, Program, Register, ValueType};

use crate::{DefinitionCatalog, ReminderPolicy, RulesTextRenderer};

fn source() -> serde_json::Value {
    include_str!("../../../fixtures/cards/sets/ICE/candidates.jsonl")
        .lines()
        .map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap())
        .find(|row| row["name"] == "Demonic Consultation")
        .unwrap()
}

fn catalog(row: &serde_json::Value) -> DefinitionCatalog {
    let ruleset = crate::default_ruleset().unwrap();
    let compiled = crate::compile_oracle_fixture(&row.to_string(), &ruleset).unwrap();
    crate::compile_catalog(
        &ruleset,
        vec![compiled],
        None,
        crate::CatalogRulesTextPolicy::RequireComplete,
    )
    .unwrap()
    .catalog
}

fn resolution(catalog: &mut DefinitionCatalog) -> &mut Program {
    catalog
        .programs
        .iter_mut()
        .find(|program| {
            program.operations.iter().any(|operation| {
                matches!(
                    operation,
                    Operation::ApplyAction {
                        kind: ActionKind::ConsultLibraryForNamedCard,
                        ..
                    }
                )
            })
        })
        .unwrap()
}

fn text(catalog: &DefinitionCatalog) -> Option<String> {
    let report =
        RulesTextRenderer::new(catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
    report
        .is_complete()
        .then(|| report.plain_text(catalog).unwrap())
}

#[test]
fn named_consultation_renderer_requires_the_matching_card_name_choice() {
    let mut catalog = catalog(&source());
    assert!(text(&catalog).is_some());
    let program = resolution(&mut catalog);
    let choice = program
        .operations
        .iter_mut()
        .find(|operation| {
            matches!(
                operation,
                Operation::Choose {
                    kind: DecisionKind::NameCard,
                    ..
                }
            )
        })
        .unwrap();
    let Operation::Choose { kind, .. } = choice else {
        unreachable!()
    };
    *kind = DecisionKind::Color;
    assert!(
        text(&catalog).is_none(),
        "a different choice still renders Choose a card name"
    );
}

#[test]
fn named_consultation_renderer_rejects_valid_but_different_dataflow() {
    for mutation in 0..4 {
        let mut changed = catalog(&source());
        let program = resolution(&mut changed);
        match mutation {
            0 => {
                let other = Register::new(4, ValueType::Player);
                program.parameters.push(other);
                let Operation::Choose { player, .. } = &mut program.operations[1] else {
                    unreachable!()
                };
                *player = other;
            }
            1 => {
                let Operation::ConstInt { value, .. } = &mut program.operations[2] else {
                    unreachable!()
                };
                *value = -1;
            }
            2 => {
                program.operations.insert(
                    0,
                    Operation::ConstInt {
                        out: Register::new(4, ValueType::Int),
                        value: 9,
                    },
                );
            }
            3 => {
                let other = Register::new(4, ValueType::CardName);
                program.parameters.push(other);
                let Operation::ApplyAction { inputs, .. } = &mut program.operations[3] else {
                    unreachable!()
                };
                inputs[1] = other;
            }
            _ => unreachable!(),
        }
        crate::default_ruleset().unwrap().verify(program).unwrap();
        assert!(text(&changed).is_none(), "mutation {mutation}");
    }
}

#[test]
fn named_consultation_rejects_invalid_counts_and_unmatched_clauses() {
    let ruleset = crate::default_ruleset().unwrap();
    for replacement in ["-1 cards", "two card", "several cards", "4294967296 cards"] {
        let mut row = source();
        row["oracle_text"] = row["oracle_text"]
            .as_str()
            .unwrap()
            .replace("six cards", replacement)
            .into();
        assert!(
            crate::compile_oracle_fixture(&row.to_string(), &ruleset).is_err(),
            "{replacement}"
        );
    }
    let mut row = source();
    row["oracle_text"] = row["oracle_text"]
        .as_str()
        .unwrap()
        .replace("your hand", "your graveyard")
        .into();
    assert!(crate::compile_oracle_fixture(&row.to_string(), &ruleset).is_err());
}

#[test]
fn named_consultation_counts_render_and_round_trip() {
    let ruleset = crate::default_ruleset().unwrap();
    let mut hashes = std::collections::BTreeSet::new();
    for (printed, canonical) in [
        ("0 cards", "zero cards"),
        ("one card", "one card"),
        ("two cards", "two cards"),
        ("six cards", "six cards"),
        ("eight cards", "eight cards"),
        ("1025 cards", "1025 cards"),
        ("4294967295 cards", "4294967295 cards"),
    ] {
        let mut row = source();
        let oracle = row["oracle_text"].as_str().unwrap();
        let expected = oracle.replace("six cards", canonical);
        row["oracle_text"] = oracle.replace("six cards", printed).into();
        let source = row.to_string();
        let card = crate::compile_oracle_fixture(&source, &ruleset).unwrap();
        let evidence = crate::draft_evidence(&[card]).unwrap();
        let bytes = crate::compile_oracle_fixture_artifact(&source, &evidence).unwrap();
        let pack = crate::load_cardpack(&bytes).unwrap();
        assert_eq!(crate::encode_cardpack(&pack).unwrap(), bytes);
        assert_eq!(text(&pack.catalog).as_deref(), Some(expected.as_str()));
        assert!(hashes.insert(pack.catalog.canonical_hash()));
    }
}
