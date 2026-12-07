use crate::{DefinitionCatalog, ReminderPolicy, RulesTextRenderer};
use vizier_rules::{ActionKind, Operation};

#[test]
#[cfg(feature = "oracle-grammar")]
fn published_procedure_programs_keep_artifact_bytes() {
    let published = include_bytes!("../../../fixtures/cardpacks/supported-playtest.vzc");
    let pack = crate::load_cardpack(published).unwrap();
    assert_eq!(crate::encode_cardpack(&pack).unwrap(), published);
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
    let source = crate::published_test_sources::SUPPORTED;
    let evidence = crate::EvidenceManifest::from_text(include_str!(
        "../../../fixtures/cardpacks/supported-playtest.evidence"
    ))
    .unwrap();
    let rebuilt = crate::published_test_sources::snapshot()
        .compile_cardpack_artifact(source, &evidence)
        .unwrap();
    assert_eq!(rebuilt, published);
}

fn catalog(name: &str, renamed: bool) -> DefinitionCatalog {
    let line = include_str!("../../../fixtures/cards/supported-playtest.jsonl")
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
    super::catalog(&source.to_string())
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
        let original = catalog("Raiding Party", renamed);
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
fn procedure_renderers_share_mode_and_parameter_domains() {
    for (name, action) in [
        ("Rag Man", ActionKind::RandomHandProcedure),
        ("Wand of Ith", ActionKind::RandomHandProcedure),
        ("Tempest Efreet", ActionKind::RandomHandProcedure),
        ("Safe Haven", ActionKind::ManageLinkedExile),
        ("Tawnos's Coffin", ActionKind::ManageLinkedExile),
        ("Pox", ActionKind::EachPlayerResourceSequence),
        ("Mind Bomb", ActionKind::EachPlayerResourceSequence),
        ("Eureka", ActionKind::EachPlayerResourceSequence),
    ] {
        for renamed in [false, true] {
            let original = catalog(name, renamed);
            assert!(complete(&original), "{name}");
            for operand in [i64::MIN, -1, 0, 5, 257, i64::MAX] {
                let mut changed = original.clone();
                replace_operand(&mut changed, action, 1, operand);
                assert!(!complete(&changed), "{name}: mode {operand}");
            }
            if action == ActionKind::EachPlayerResourceSequence {
                for parameter in [-1, 65_536, i64::MAX] {
                    let mut changed = original.clone();
                    replace_operand(&mut changed, action, 2, parameter);
                    assert!(!complete(&changed), "{name}: parameter {parameter}");
                }
            }
        }
    }
}

#[test]
fn coordinated_land_text_rejects_extra_effects_and_unmatched_register_wiring() {
    let original = catalog("Raiding Party", false);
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
