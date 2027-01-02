use super::*;
use vizier_content_magic::{AbilityDefId, DefinitionCatalog, ProgramId};
use vizier_rules::{
    ActionKind, ActionSuspension, Capability, Operation, Program, ProposalKind, Register, ValueType,
};

const FAMILIES: &[(ActionKind, &str)] = &[
    (
        ActionKind::LoseLifeDiscardAndSacrificeFraction,
        "Library Spell",
    ),
    (
        ActionKind::ControlPlayerToPlayChosenHandCard,
        "Library Spell",
    ),
    (ActionKind::EqualizeLandHandCreatureCounts, "Library Spell"),
    (
        ActionKind::MoveTargetsToRegionInChosenOrder,
        "Library Spell",
    ),
    (ActionKind::OrderRegionCardsIntoRegion, "Library Spell"),
    (
        ActionKind::RepeatedRegionCardChoiceWithOptionalManaPayment,
        "Library Spell",
    ),
    (
        ActionKind::DestroyTargetsThenDamageCreaturesAndPlayersByDestroyedCount,
        "Library Spell",
    ),
    (
        ActionKind::ForceLandManaAbilitiesAndTransferPool,
        "Library Spell",
    ),
    (ActionKind::CopyTargetSpell, "Library Spell"),
    (ActionKind::TargetHandDiscardByChooser, "Library Spell"),
    (ActionKind::RetargetStackObject, "Library Spell"),
    (ActionKind::AttachTargetToTarget, "Library Spell"),
    (ActionKind::ChooseTappedState, "Library Spell"),
    (ActionKind::RetargetStackObject, "Library Device"),
    (ActionKind::AttachTargetToTarget, "Library Device"),
    (ActionKind::ChooseTappedState, "Library Device"),
    (ActionKind::MayCastCreatureCardFaceDown, "Library Device"),
    (ActionKind::MoveAttachedObject, "Library Device"),
    (
        ActionKind::RelocateAttachedObjectWithTapState,
        "Library Device",
    ),
];

fn fixture(
    pack: &CardPack,
    kind: ActionKind,
    name: &str,
) -> (DefinitionCatalog, AbilityDefId, ProgramId) {
    let ability = pack.abilities(pack.id_for_name(name).unwrap())[0].id;
    let id = pack
        .catalog()
        .ability(ability)
        .unwrap()
        .primary_program()
        .unwrap();
    let mut catalog = pack.catalog().clone();
    let program = &mut catalog.programs[usize::try_from(id.index()).unwrap()];
    let contract = kind.contract();
    program.kind = contract.allowed_program_kinds[0];
    program.parameters = contract
        .inputs
        .iter()
        .enumerate()
        .map(|(index, kind)| Register::new(u16::try_from(index).unwrap(), *kind))
        .collect();
    program.captures.clear();
    program.required_capabilities = contract.required_capabilities.iter().copied().collect();
    program
        .required_capabilities
        .insert(Capability::CoreAction(kind));
    program.operations = vec![
        Operation::ApplyAction {
            kind,
            inputs: program.parameters.clone(),
            continuation_slot: (contract.suspension != ActionSuspension::Never).then_some(0),
            item_bound: 4,
        },
        Operation::Return,
    ];
    (catalog, ability, id)
}

fn admit(
    pack: &CardPack,
    catalog: DefinitionCatalog,
    program: ProgramId,
) -> Result<CardPack, CardPackError> {
    pack.ruleset()
        .verify(catalog.program(program).unwrap())
        .expect("verified whole-effect test program");
    let hash = catalog.canonical_hash();
    CardPack::from_compiled_catalog(catalog, pack.ruleset().clone(), hash)
}

/// Admits a changed copy of a published release, whose tables keep the IDs of
/// retired definitions.
fn admit_release(
    pack: &CardPack,
    catalog: DefinitionCatalog,
    program: ProgramId,
) -> Result<CardPack, CardPackError> {
    pack.ruleset()
        .verify(catalog.program(program).unwrap())
        .expect("verified whole-effect test program");
    let hash = catalog.canonical_hash();
    CardPack::from_release_catalog(catalog, pack.ruleset().clone(), hash)
}

fn extra_life(program: &mut Program, before: bool) {
    let player = Register::new(40, ValueType::Player);
    let amount = Register::new(41, ValueType::Int);
    program.parameters.push(player);
    let offset = if before {
        0
    } else {
        program.operations.len() - 1
    };
    program.operations.splice(
        offset..offset,
        [
            Operation::ConstInt {
                out: amount,
                value: 1,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::LifeChange,
                inputs: vec![player, amount],
            },
        ],
    );
    program
        .required_capabilities
        .insert(Capability::LifeChangeProposal);
}

/// A chosen discard and new targets can wait between other effects, because
/// the position of their decision is recorded.
fn staged(kind: ActionKind) -> bool {
    matches!(
        kind,
        ActionKind::TargetHandDiscardByChooser | ActionKind::RetargetStackObject
    )
}

fn refuses(result: &Result<CardPack, CardPackError>) -> bool {
    matches!(
        result,
        Err(CardPackError::UnsupportedResolutionInvocation { .. })
    )
}

#[test]
fn standalone_legacy_families_reject_surrounding_effects() {
    let pack = pack();
    for &(kind, name) in FAMILIES {
        let (catalog, _, id) = fixture(&pack, kind, name);
        admit(&pack, catalog, id).expect("isolated action's existing invocation");
        for before in [false, true] {
            let (mut catalog, ability, id) = fixture(&pack, kind, name);
            extra_life(
                &mut catalog.programs[usize::try_from(id.index()).unwrap()],
                before,
            );
            let result = admit(&pack, catalog, id);
            if staged(kind) {
                assert!(result.is_ok(), "{kind:?}, {name}, before={before}");
                continue;
            }
            assert!(
                matches!(result,
                Err(CardPackError::UnsupportedResolutionInvocation { ability: found, program })
                    if found == ability && program == id),
                "{kind:?}, {name}, before={before}"
            );
        }
    }
}

#[test]
fn legacy_actions_reject_execution_contexts_without_an_owner() {
    super::copy_activation::activated_aura_copy_and_temporary_pump_pass_cardpack_admission();
    let pack = pack();
    for kind in [
        ActionKind::LoseLifeDiscardAndSacrificeFraction,
        ActionKind::ControlPlayerToPlayChosenHandCard,
        ActionKind::CopyTargetSpell,
        ActionKind::TargetHandDiscardByChooser,
    ] {
        let (catalog, _, program) = fixture(&pack, kind, "Library Device");
        assert!(
            matches!(
                admit(&pack, catalog, program),
                Err(CardPackError::UnsupportedResolutionInvocation { .. })
            ),
            "{kind:?}"
        );
    }
    let (catalog, _, program) = fixture(
        &pack,
        ActionKind::MayCastCreatureCardFaceDown,
        "Library Spell",
    );
    assert!(matches!(
        admit(&pack, catalog, program),
        Err(CardPackError::UnsupportedResolutionInvocation { .. })
    ));
}

fn second_action(operation: &Operation) -> Operation {
    let mut second = operation.clone();
    let Operation::ApplyAction {
        continuation_slot, ..
    } = &mut second
    else {
        unreachable!()
    };
    if continuation_slot.is_some() {
        *continuation_slot = Some(1);
    }
    second
}

#[test]
fn legacy_isolation_distinguishes_branches_from_sequences() {
    let pack = pack();
    for &(kind, name) in FAMILIES {
        let (mut catalog, _, id) = fixture(&pack, kind, name);
        let program = &mut catalog.programs[usize::try_from(id.index()).unwrap()];
        program
            .operations
            .insert(1, second_action(&program.operations[0]));
        assert_eq!(
            refuses(&admit(&pack, catalog, id)),
            !staged(kind),
            "sequential {kind:?}, {name}"
        );
        let (mut catalog, _, id) = fixture(&pack, kind, name);
        let program = &mut catalog.programs[usize::try_from(id.index()).unwrap()];
        let condition = Register::new(42, ValueType::Bool);
        let action = program.operations[0].clone();
        program.operations = vec![
            Operation::ConstBool {
                out: condition,
                value: true,
            },
            Operation::If {
                condition,
                then_operations: vec![action.clone()],
                else_operations: vec![second_action(&action)],
            },
            Operation::Return,
        ];
        admit(&pack, catalog, id).expect("exclusive legacy actions");
    }
}

#[test]
fn legacy_actions_cannot_hide_in_modal_or_payment_programs() {
    let pack = pack();
    let draw = pack.abilities(pack.id_for_name("Draw Device").unwrap())[0]
        .primary_program()
        .unwrap();
    for &(kind, name) in FAMILIES {
        for site in 0..3 {
            let (mut catalog, ability, id) = fixture(&pack, kind, name);
            let definition = &mut catalog.abilities[usize::try_from(ability.index()).unwrap()];
            definition.programs.resolution = Some(draw);
            if site == 0 {
                definition.mode_choice = Some(Box::new(ModeChoiceDefinition {
                    chooser: vizier_content_magic::ModeChooser::default(),
                    branch: None,
                    unchosen: None,
                    allow_repetition: false,
                    commander_both: false,
                    maximum_condition: None,
                    weights: Vec::new(),
                    spree_costs: Vec::new(),
                    awaken: None,
                    cleave: None,
                    overload: None,
                    escalate: None,
                    entwine: None,
                    minimum: 1,
                    maximum: 1,
                    modes: vec![ModeDefinition {
                        resolution_object_choice: None,
                        continuous_programs: Vec::new(),
                        token_definitions: Vec::new(),
                        ordinal: 0,
                        targets: vec![],
                        program: id,
                    }],
                }));
                admit(&pack, catalog.clone(), id).expect("isolated modal invocation");
                extra_life(
                    &mut catalog.programs[usize::try_from(id.index()).unwrap()],
                    false,
                );
            } else {
                definition.resolution_payment = Some(Box::new(ResolutionPaymentDefinition {
                    cost: ResolutionPaymentCost::AnyAmount,
                    payer: TriggerPlayer::AbilityController,
                    effect_on: ResolutionPaymentOutcome::Paid,
                    preparation_program: (site == 1).then_some(id),
                    alternate_program: (site == 2).then_some(id),
                }));
            }
            assert_eq!(
                refuses(&admit(&pack, catalog, id)),
                site != 0 || !staged(kind),
                "{kind:?}, {name}, site={site}"
            );
        }
    }
}

#[test]
fn chosen_discard_retains_its_sacrifice_trigger_owner() {
    let pack = crate::bench_boards::pack();
    let ability = pack.abilities(pack.id_for_name("Mindstab Thrull").unwrap())[0].id;
    let program = pack
        .catalog()
        .ability(ability)
        .unwrap()
        .primary_program()
        .unwrap();
    let definition = pack.catalog().ability(ability).unwrap();
    assert!(definition.resolution_sacrifice.is_some());
    assert!(
        pack.catalog()
            .program(program)
            .unwrap()
            .required_capabilities
            .contains(&Capability::CoreAction(
                ActionKind::TargetHandDiscardByChooser
            ))
    );
    // Without the sacrifice it is an ordinary trigger whose chosen discard the
    // instruction cursor owns.
    let mut catalog = pack.catalog().clone();
    catalog.abilities[usize::try_from(ability.index()).unwrap()].resolution_sacrifice = None;
    admit_release(&pack, catalog, program).expect("the cursor owns a chosen discard");
    for mutation in 1..4 {
        let mut catalog = pack.catalog().clone();
        let definition = &mut catalog.abilities[usize::try_from(ability.index()).unwrap()];
        match mutation {
            1 => {
                definition.resolution_sacrifice.as_mut().unwrap().effect_on =
                    vizier_content_magic::ResolutionSacrificeOutcome::Always;
            }
            _ => extra_life(
                &mut catalog.programs[usize::try_from(program.index()).unwrap()],
                mutation == 2,
            ),
        }
        assert!(
            matches!(admit_release(&pack, catalog, program),
            Err(CardPackError::UnsupportedResolutionInvocation { ability: found, program: id })
                if found == ability && id == program),
            "sacrifice mutation {mutation}"
        );
    }
}

fn face_down_operand(program: &mut Program, shape: u8) {
    let flag = program.parameters.pop().unwrap();
    assert_eq!(flag.value_type, ValueType::Bool);
    let operations = match shape {
        0 | 1 => vec![Operation::ConstBool {
            out: flag,
            value: shape == 1,
        }],
        2 => {
            let number = Register::new(43, ValueType::Int);
            vec![
                Operation::ConstInt {
                    out: number,
                    value: 1,
                },
                Operation::CompareInt {
                    out: flag,
                    left: number,
                    right: number,
                    comparison: vizier_rules::IntegerComparison::Equal,
                },
            ]
        }
        3 => {
            program.captures.push(vizier_rules::CaptureSpec {
                tag: 0,
                kind: vizier_rules::CaptureKind::ChosenValue,
                value_type: ValueType::Bool,
            });
            vec![Operation::LoadCapture {
                out: flag,
                capture_tag: 0,
            }]
        }
        4 => {
            program.parameters.push(flag);
            vec![]
        }
        _ => unreachable!(),
    };
    program.operations.splice(0..0, operations);
}

#[test]
fn face_down_exile_composes_but_attached_movement_requires_its_owner() {
    let pack = pack();
    for name in ["Library Spell", "Library Device"] {
        for shape in 0..5 {
            for composed in [false, true] {
                let (mut catalog, _, id) = fixture(&pack, ActionKind::MoveAttachedObject, name);
                let program = &mut catalog.programs[usize::try_from(id.index()).unwrap()];
                face_down_operand(program, shape);
                if composed {
                    extra_life(program, false);
                }
                let result = admit(&pack, catalog, id);
                if shape == 1 || (name == "Library Device" && !composed) {
                    result.expect("generic exile or isolated ability-owned movement");
                } else {
                    assert!(
                        matches!(
                            result,
                            Err(CardPackError::UnsupportedResolutionInvocation { .. })
                        ),
                        "{name}, shape={shape}, composed={composed}"
                    );
                }
            }
        }
    }
}

#[test]
fn face_down_exile_cannot_mask_attached_movement_in_another_branch() {
    let pack = pack();
    for other_face_down in [false, true] {
        let (mut catalog, _, id) = fixture(&pack, ActionKind::MoveAttachedObject, "Library Device");
        let program = &mut catalog.programs[usize::try_from(id.index()).unwrap()];
        let flag = program.parameters.pop().unwrap();
        let condition = Register::new(42, ValueType::Bool);
        program.parameters.push(condition);
        let action = program.operations[0].clone();
        program.operations[0] = Operation::If {
            condition,
            then_operations: vec![
                Operation::ConstBool {
                    out: flag,
                    value: true,
                },
                action.clone(),
            ],
            else_operations: vec![
                Operation::ConstBool {
                    out: flag,
                    value: other_face_down,
                },
                action,
            ],
        };
        extra_life(program, false);
        let result = admit(&pack, catalog, id);
        if other_face_down {
            result.expect("both branches use composable exile");
        } else {
            assert!(matches!(
                result,
                Err(CardPackError::UnsupportedResolutionInvocation { .. })
            ));
        }
    }
}

/// New targets that one branch alone asks for are the one effect of the
/// program. The pack loads, and the owner of the whole list takes it (rules
/// 115.7 and 608.2c).
#[test]
fn a_lone_change_of_targets_in_a_branch_keeps_its_owner() {
    let pack = pack();
    for name in ["Library Spell", "Library Device"] {
        let (mut catalog, _, id) = fixture(&pack, ActionKind::RetargetStackObject, name);
        let program = &mut catalog.programs[usize::try_from(id.index()).unwrap()];
        let condition = Register::new(42, ValueType::Bool);
        program.operations = vec![
            Operation::ConstBool {
                out: condition,
                value: true,
            },
            Operation::If {
                condition,
                then_operations: vec![program.operations[0].clone()],
                else_operations: Vec::new(),
            },
            Operation::Return,
        ];
        admit(&pack, catalog, id).expect("a change of targets in a branch");
    }
}
