use crate::{DefinitionCatalog, ReminderPolicy, RulesTextRenderer};
use vizier_rules::{ActionKind, Operation};

#[test]
#[cfg(feature = "oracle-grammar")]
fn published_procedure_programs_keep_artifact_bytes() {
    let path = crate::content_parts::supported_playtest_pack();
    let pack = crate::content_parts::load_pack(&path).unwrap();
    let procedure_actions = [
        ActionKind::EachPlayerResourceSequence,
        ActionKind::RandomHandProcedure,
        ActionKind::ManageLinkedExile,
    ];
    for action in procedure_actions {
        assert!(
            pack.catalog.programs.iter().any(|program| {
                program
                    .operations
                    .iter()
                    .any(|op| matches!(op, Operation::ApplyAction { kind, .. } if *kind == action))
            }),
            "missing published procedure {action:?}"
        );
    }
    assert_sources_rebuild(&path, &pack);
}

/// The published bytes come back from the published sources. A release keeps
/// its reserved IDs through its ledger; a whole artifact must encode again.
#[cfg(feature = "oracle-grammar")]
fn assert_sources_rebuild(path: &std::path::Path, pack: &crate::LoadedCardPack) {
    use crate::content_parts::{produce_release, read_release_directory, release_files};
    let source = crate::published_test_sources::supported_source();
    if path.is_dir() {
        // The link drafts the evidence of these cards and refuses any other.
        let evidence = std::fs::read_to_string(path.join("cards.evidence")).unwrap();
        let evidence = crate::EvidenceManifest::from_text(&evidence).unwrap();
        // The link compiles under the default ruleset, as these cards were.
        let compiled = crate::published_test_sources::supported_by_line();
        let recorded = crate::IdLedger::read(&path.join("ledger.txt"), false).unwrap();
        let mut ledger = recorded.clone();
        let linked = crate::artifact::link_oracle_grammar_release(
            source,
            &evidence,
            true,
            Some(&mut ledger),
            |line, _| Ok(compiled[line].clone()),
        )
        .unwrap();
        assert_eq!(ledger, recorded, "the ledger holds every published ID");
        assert_eq!(
            release_files(&produce_release(&linked).unwrap()).unwrap(),
            release_files(&read_release_directory(path).unwrap()).unwrap()
        );
    } else {
        let published = std::fs::read(path).unwrap();
        assert_eq!(crate::encode_cardpack(pack).unwrap(), published);
        let evidence = std::fs::read_to_string(path.with_extension("evidence")).unwrap();
        let evidence = crate::EvidenceManifest::from_text(&evidence).unwrap();
        let rebuilt = crate::published_test_sources::snapshot()
            .compile_cardpack_artifact(source, &evidence)
            .unwrap();
        assert_eq!(rebuilt, published);
    }
}

fn raiding_party(renamed: bool) -> DefinitionCatalog {
    let name = "Raiding Party";
    let line = crate::published_test_sources::supported_source()
        .lines()
        .find(|line| serde_json::from_str::<serde_json::Value>(line).unwrap()["name"] == name)
        .unwrap();
    let mut source: serde_json::Value = serde_json::from_str(line).unwrap();
    if renamed {
        source["name"] = "Generic Procedure".into();
        source["oracle_text"] = source["oracle_text"]
            .as_str()
            .unwrap()
            .replace(name, "Generic Procedure")
            .into();
    }
    let source = source.to_string();
    let current = super::catalog(&source);
    // Node cards retain their printed text. Mutating a procedure operand
    // exercises the source-blind renderer only in a catalog without it.
    let ruleset = crate::default_ruleset().unwrap();
    let mut card = crate::compile_oracle_fixture(&source, &ruleset).unwrap();
    let ability = card
        .abilities
        .iter_mut()
        .find(|ability| ability.program.all_players_resource_sequence().is_some())
        .unwrap();
    ability.display = None;
    "choice.tap_white_creatures_choose_plains_destroy_unchosen"
        .clone_into(&mut ability.mechanic_id);
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).unwrap();
    let decoded = crate::build_catalog(vec![card], &linked).unwrap();
    assert_eq!(current.programs, decoded.programs);
    decoded
}

fn complete(catalog: &DefinitionCatalog) -> bool {
    RulesTextRenderer::new(catalog, ReminderPolicy::None)
        .render_card(catalog.cards[0].id)
        .is_complete()
}

fn replace_operand(catalog: &mut DefinitionCatalog, kind: ActionKind, index: usize, new: i64) {
    let mut changed = 0;
    for program in &mut catalog.programs {
        let operands = program
            .operations
            .iter()
            .filter_map(|op| match op {
                Operation::ApplyAction {
                    kind: actual,
                    inputs,
                    ..
                } if *actual == kind => Some(inputs[index]),
                _ => None,
            })
            .collect::<Vec<_>>();
        for operation in &mut program.operations {
            if let Operation::ConstInt { out, value } = operation
                && operands.contains(out)
            {
                *value = new;
                changed += 1;
            }
        }
    }
    assert!(changed > 0, "no {kind:?} operand changed");
}

#[test]
fn coordinated_land_text_rejects_other_resource_modes_and_nonzero_parameters() {
    for renamed in [false, true] {
        let original = raiding_party(renamed);
        assert!(complete(&original));
        for (index, operand) in [(1, 1), (1, 2), (1, 4), (1, 0), (2, 1), (2, -1)] {
            let mut changed = original.clone();
            replace_operand(
                &mut changed,
                ActionKind::EachPlayerResourceSequence,
                index,
                operand,
            );
            assert!(
                !complete(&changed),
                "operand {index}={operand} must not describe coordinated land selection"
            );
        }
    }
}

#[test]
fn coordinated_land_text_rejects_extra_effects_and_unmatched_register_wiring() {
    let original = raiding_party(false);
    for mutation in 0..3 {
        let mut changed = original.clone();
        let program = changed
            .programs
            .iter_mut()
            .find(|program| {
                program.operations.iter().any(|op| {
                    matches!(
                        op,
                        Operation::ApplyAction {
                            kind: ActionKind::EachPlayerResourceSequence,
                            ..
                        }
                    )
                })
            })
            .unwrap();
        let controller = program.parameters[0];
        let inputs = program
            .operations
            .iter()
            .find_map(|op| match op {
                Operation::ApplyAction {
                    kind: ActionKind::EachPlayerResourceSequence,
                    inputs,
                    ..
                } => Some(inputs.clone()),
                _ => None,
            })
            .unwrap();
        match mutation {
            0 => program.operations.insert(
                program.operations.len() - 1,
                Operation::ProposeEvent {
                    kind: vizier_rules::ProposalKind::LifeChange,
                    inputs: vec![controller, inputs[1]],
                },
            ),
            1 => {
                for operation in &mut program.operations {
                    if let Operation::ApplyAction { inputs, .. } = operation {
                        inputs.swap(1, 2);
                    }
                }
            }
            2 => {
                let Operation::Select { inputs, .. } = &mut program.operations[0] else {
                    panic!("player selector")
                };
                inputs.push(controller);
            }
            _ => unreachable!(),
        }
        assert!(!complete(&changed), "program mutation {mutation}");
    }
}
