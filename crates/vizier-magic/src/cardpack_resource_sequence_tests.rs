use super::*;
use vizier_content_magic::{AbilityDefId, DefinitionCatalog, ProgramId};
use vizier_rules::{
    ActionKind, Capability, Operation, Program, ProposalKind, Register, SelectorKind, ValueType,
};

fn sequence(program: &mut Program, mode: i64) {
    let player = program.parameters[0];
    let players = Register::new(10, ValueType::PlayerSet);
    let operand = Register::new(11, ValueType::Int);
    let parameter = Register::new(12, ValueType::Int);
    let kind = ActionKind::EachPlayerResourceSequence;
    program.operations = vec![
        Operation::Select {
            out: players,
            selector: SelectorKind::PlayersInTurnOrder,
            inputs: vec![],
            maximum: 2,
        },
        Operation::ConstInt {
            out: operand,
            value: mode,
        },
        Operation::ConstInt {
            out: parameter,
            value: if mode == 1 { 3 } else { i64::from(mode == 2) },
        },
        Operation::ApplyAction {
            kind,
            inputs: vec![players, operand, parameter, player],
            continuation_slot: Some(0),
            item_bound: 2,
        },
        Operation::Return,
    ];
    program.required_capabilities = kind
        .contract()
        .required_capabilities
        .iter()
        .copied()
        .collect();
    program
        .required_capabilities
        .insert(Capability::CoreAction(kind));
}

fn fixture(pack: &CardPack, name: &str, mode: i64) -> (DefinitionCatalog, AbilityDefId, ProgramId) {
    let ability = pack.abilities(pack.id_for_name(name).unwrap())[0].id;
    let program = pack
        .catalog()
        .ability(ability)
        .unwrap()
        .primary_program()
        .unwrap();
    let mut catalog = pack.catalog().clone();
    sequence(
        &mut catalog.programs[usize::try_from(program.index()).unwrap()],
        mode,
    );
    (catalog, ability, program)
}

fn life(program: &mut Program, before: bool) {
    let amount = Register::new(13, ValueType::Int);
    let operations = [
        Operation::ConstInt {
            out: amount,
            value: 1,
        },
        Operation::ProposeEvent {
            kind: ProposalKind::LifeChange,
            inputs: vec![program.parameters[0], amount],
        },
    ];
    let offset = if before {
        0
    } else {
        program.operations.len() - 1
    };
    program.operations.splice(offset..offset, operations);
    program
        .required_capabilities
        .insert(Capability::LifeChangeProposal);
}

fn admit(
    pack: &CardPack,
    catalog: DefinitionCatalog,
    program: ProgramId,
) -> Result<CardPack, CardPackError> {
    pack.ruleset()
        .verify(catalog.program(program).unwrap())
        .expect("valid typed resource sequence");
    let hash = catalog.canonical_hash();
    CardPack::from_compiled_catalog(catalog, pack.ruleset().clone(), hash)
}

#[test]
fn legacy_resource_modes_require_the_whole_spell_owner() {
    let pack = pack();
    for mode in [1, 2, 4] {
        let (catalog, _, program) = fixture(&pack, "Library Spell", mode);
        admit(&pack, catalog, program).expect("standalone resource spell");
        let (catalog, ability, program) = fixture(&pack, "Library Device", mode);
        assert_eq!(
            admit(&pack, catalog, program).unwrap_err(),
            CardPackError::UnsupportedResolutionInvocation { ability, program },
            "mode {mode} has no activated continuation owner"
        );
    }
}

#[test]
fn legacy_resource_sequences_reject_surrounding_effects() {
    let pack = pack();
    for mode in [1, 2, 4] {
        for before in [false, true] {
            let (mut catalog, ability, program) = fixture(&pack, "Library Spell", mode);
            life(
                &mut catalog.programs[usize::try_from(program.index()).unwrap()],
                before,
            );
            assert_eq!(
                admit(&pack, catalog, program).unwrap_err(),
                CardPackError::UnsupportedResolutionInvocation { ability, program },
                "mode {mode}, before={before}"
            );
        }
    }
}

#[test]
fn legacy_resource_sequences_reject_sequential_actions() {
    let pack = pack();
    for mode in [1, 2, 4] {
        let (mut catalog, ability, program) = fixture(&pack, "Library Spell", mode);
        let body = &mut catalog.programs[usize::try_from(program.index()).unwrap()];
        let mut second = body.operations[3].clone();
        let Operation::ApplyAction {
            continuation_slot, ..
        } = &mut second
        else {
            unreachable!()
        };
        *continuation_slot = Some(1);
        body.operations.insert(4, second);
        assert!(matches!(admit(&pack, catalog, program),
            Err(CardPackError::UnsupportedResolutionInvocation { ability: found, program: id })
                if found == ability && id == program));
    }
}

#[test]
fn coordinated_resource_sequences_admit_composed_spell_and_ability_invocations() {
    let pack = pack();
    for name in ["Library Spell", "Library Device"] {
        for before in [false, true] {
            let (mut catalog, _, program) = fixture(&pack, name, 3);
            let body = &mut catalog.programs[usize::try_from(program.index()).unwrap()];
            life(body, before);
            admit(&pack, catalog, program).expect("instruction-owned resource mode");
        }
    }
}

#[test]
fn resource_modes_need_an_established_continuation_owner() {
    let pack = pack();
    for name in ["Library Spell", "Library Device"] {
        for mode in [0, 5, 256] {
            let (catalog, _, program) = fixture(&pack, name, mode);
            assert!(matches!(
                admit(&pack, catalog, program),
                Err(CardPackError::UnsupportedResolutionInvocation { .. })
            ));
        }
        let (mut catalog, _, program) = fixture(&pack, name, 3);
        let body = &mut catalog.programs[usize::try_from(program.index()).unwrap()];
        let Operation::ConstInt { out, .. } = body.operations.remove(1) else {
            unreachable!()
        };
        let one = Register::new(14, ValueType::Int);
        let two = Register::new(15, ValueType::Int);
        body.operations.splice(
            1..1,
            [
                Operation::ConstInt { out: one, value: 1 },
                Operation::ConstInt { out: two, value: 2 },
                Operation::CheckedAdd {
                    out,
                    left: one,
                    right: two,
                },
            ],
        );
        assert!(matches!(
            admit(&pack, catalog, program),
            Err(CardPackError::UnsupportedResolutionInvocation { .. })
        ));
    }
}

#[test]
fn exclusive_branches_cannot_mix_continuation_owners() {
    let pack = pack();
    for (left, right, accepted) in [(1, 2, true), (2, 4, true), (1, 3, false), (3, 3, true)] {
        let (mut catalog, _, program) = fixture(&pack, "Library Spell", left);
        let body = &mut catalog.programs[usize::try_from(program.index()).unwrap()];
        let then_operations = body.operations[1..4].to_vec();
        sequence(body, right);
        let mut else_operations = body.operations[1..4].to_vec();
        let Operation::ApplyAction {
            continuation_slot, ..
        } = &mut else_operations[2]
        else {
            unreachable!()
        };
        *continuation_slot = Some(1);
        let condition = Register::new(14, ValueType::Bool);
        body.operations.truncate(1);
        body.operations.extend([
            Operation::ConstBool {
                out: condition,
                value: true,
            },
            Operation::If {
                condition,
                then_operations,
                else_operations,
            },
            Operation::Return,
        ]);
        let result = admit(&pack, catalog, program);
        if accepted {
            result.expect("exclusive actions with one continuation owner");
        } else {
            assert!(matches!(
                result,
                Err(CardPackError::UnsupportedResolutionInvocation { .. })
            ));
        }
    }
}

#[test]
fn resource_sequences_reject_payment_branches() {
    let pack = pack();
    let draw = pack.abilities(pack.id_for_name("Draw Device").unwrap())[0]
        .primary_program()
        .unwrap();
    for name in ["Library Spell", "Library Device"] {
        for mode in 1..=4 {
            for preparation in [false, true] {
                let (mut catalog, ability, program) = fixture(&pack, name, mode);
                let definition = &mut catalog.abilities[usize::try_from(ability.index()).unwrap()];
                definition.programs.resolution = Some(draw);
                definition.resolution_payment = Some(Box::new(ResolutionPaymentDefinition {
                    cost: ResolutionPaymentCost::AnyAmount,
                    payer: TriggerPlayer::AbilityController,
                    effect_on: ResolutionPaymentOutcome::Paid,
                    preparation_program: preparation.then_some(program),
                    alternate_program: (!preparation).then_some(program),
                }));
                assert!(matches!(
                    admit(&pack, catalog, program),
                    Err(CardPackError::UnsupportedResolutionInvocation { .. })
                ));
            }
        }
    }
}

#[test]
fn legacy_resource_modes_keep_isolated_modal_spell_invocations() {
    let pack = pack();
    let draw = pack.abilities(pack.id_for_name("Draw Device").unwrap())[0]
        .primary_program()
        .unwrap();
    for mode in [1, 2, 4] {
        let (mut catalog, ability, program) = fixture(&pack, "Library Spell", mode);
        let definition = &mut catalog.abilities[usize::try_from(ability.index()).unwrap()];
        definition.programs.resolution = Some(draw);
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
                program,
            }],
        }));
        admit(&pack, catalog.clone(), program).expect("isolated modal resource spell");
        life(
            &mut catalog.programs[usize::try_from(program.index()).unwrap()],
            false,
        );
        assert!(matches!(
            admit(&pack, catalog, program),
            Err(CardPackError::UnsupportedResolutionInvocation { .. })
        ));
    }
}
