use super::*;
use vizier_content_magic::{AbilityDefId, DefinitionCatalog, ProgramId};
use vizier_rules::{ActionKind, Capability, Operation, Register, ValueType};

#[derive(Clone, Copy, Debug)]
enum Site {
    Primary,
    Mode,
    Preparation,
    Alternative,
}

fn stage(
    catalog: &mut DefinitionCatalog,
    ability: AbilityDefId,
    program: ProgramId,
    draw: ProgramId,
    site: Site,
) {
    let ability = &mut catalog.abilities[usize::try_from(ability.index()).unwrap()];
    if matches!(site, Site::Primary | Site::Mode) {
        ability.resolution_number_choice = Some(Box::new(number_choice()));
    }
    if !matches!(site, Site::Primary) {
        ability.programs.resolution = Some(draw);
    }
    match site {
        Site::Primary => {}
        Site::Mode => {
            ability.mode_choice = Some(Box::new(ModeChoiceDefinition {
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
        }
        Site::Preparation | Site::Alternative => {
            ability.resolution_payment = Some(Box::new(ResolutionPaymentDefinition {
                cost: ResolutionPaymentCost::AnyAmount,
                payer: TriggerPlayer::AbilityController,
                effect_on: ResolutionPaymentOutcome::Paid,
                preparation_program: matches!(site, Site::Preparation).then_some(program),
                alternate_program: matches!(site, Site::Alternative).then_some(program),
            }));
        }
    }
}

fn random_program(program: &mut vizier_rules::Program, mode: i64, computed: bool) {
    let player = program.parameters[0];
    let operand = Register::new(10, ValueType::Int);
    let one = Register::new(11, ValueType::Int);
    program.operations = if computed {
        vec![
            Operation::ConstInt { out: one, value: 1 },
            Operation::CheckedAdd {
                out: operand,
                left: one,
                right: one,
            },
        ]
    } else {
        vec![Operation::ConstInt {
            out: operand,
            value: mode,
        }]
    };
    program.operations.extend([
        Operation::ApplyAction {
            kind: ActionKind::RandomHandProcedure,
            inputs: vec![player, operand],
            continuation_slot: Some(0),
            item_bound: 8,
        },
        Operation::Return,
    ]);
    program.required_capabilities = [
        Capability::CandidateSelection,
        Capability::PlayerDecision,
        Capability::DiscardProposal,
        Capability::LifeChangeProposal,
        Capability::RevealProposal,
        Capability::CoreAction(ActionKind::RandomHandProcedure),
    ]
    .into();
}

#[test]
fn interactive_random_modes_reject_separate_staging_in_all_program_slots() {
    let pack = pack();
    for name in ["Library Spell", "Library Device"] {
        let ability = pack.abilities(pack.id_for_name(name).unwrap())[0].id;
        let program = pack
            .catalog()
            .ability(ability)
            .unwrap()
            .primary_program()
            .unwrap();
        let draw = pack.abilities(pack.id_for_name("Draw Device").unwrap())[0]
            .primary_program()
            .unwrap();
        for site in [
            Site::Primary,
            Site::Mode,
            Site::Preparation,
            Site::Alternative,
        ] {
            for computed in [false, true] {
                let mut catalog = pack.catalog().clone();
                let body = &mut catalog.programs[usize::try_from(program.index()).unwrap()];
                random_program(body, 2, computed);
                pack.ruleset().verify(body).expect("valid random procedure");
                stage(&mut catalog, ability, program, draw, site);
                let hash = catalog.canonical_hash();
                assert!(
                    matches!(CardPack::from_compiled_catalog(catalog, pack.ruleset().clone(), hash),
                    Err(CardPackError::UnsupportedResolutionInvocation { ability: found, program: id })
                        if found == ability && id == program),
                    "{name}: {site:?}, computed={computed}"
                );
            }
        }
    }
}

#[test]
fn noninteractive_random_payment_branches_keep_their_existing_owner() {
    let pack = pack();
    let ability = pack.abilities(pack.id_for_name("Library Device").unwrap())[0].id;
    let program = pack
        .catalog()
        .ability(ability)
        .unwrap()
        .primary_program()
        .unwrap();
    let draw = pack.abilities(pack.id_for_name("Draw Device").unwrap())[0]
        .primary_program()
        .unwrap();
    for mode in [1, 3] {
        for site in [Site::Preparation, Site::Alternative] {
            let mut catalog = pack.catalog().clone();
            let body = &mut catalog.programs[usize::try_from(program.index()).unwrap()];
            random_program(body, mode, false);
            pack.ruleset()
                .verify(body)
                .expect("valid noninteractive procedure");
            stage(&mut catalog, ability, program, draw, site);
            let hash = catalog.canonical_hash();
            CardPack::from_compiled_catalog(catalog, pack.ruleset().clone(), hash)
                .expect("noninteractive mode does not require a live choice invocation");
        }
    }
}

#[test]
fn ordinary_discard_requires_a_choice_capable_invocation() {
    let pack = pack();
    let ability = pack.abilities(pack.id_for_name("Library Device").unwrap())[0].id;
    let mut catalog = pack.catalog().clone();
    let definition = &mut catalog.abilities[usize::try_from(ability.index()).unwrap()];
    definition.resolution_number_choice = Some(Box::new(number_choice()));
    let program = definition.primary_program().unwrap();
    let body = &mut catalog.programs[usize::try_from(program.index()).unwrap()];
    let player = body.parameters[0];
    body.operations = vec![
        Operation::ApplyAction {
            kind: ActionKind::DiscardChosen,
            inputs: vec![player, player],
            continuation_slot: Some(0),
            item_bound: 8,
        },
        Operation::Return,
    ];
    body.required_capabilities = [
        Capability::CandidateSelection,
        Capability::PlayerDecision,
        Capability::CoreAction(ActionKind::DiscardChosen),
    ]
    .into();
    pack.ruleset().verify(body).expect("valid ordinary discard");
    let hash = catalog.canonical_hash();
    assert!(matches!(
        CardPack::from_compiled_catalog(catalog, pack.ruleset().clone(), hash),
        Err(CardPackError::UnsupportedResolutionInvocation { .. })
    ));
}

#[test]
fn random_mode_constants_follow_lexical_branch_scope() {
    let pack = pack();
    let ability = pack.abilities(pack.id_for_name("Library Device").unwrap())[0].id;
    let program = pack
        .catalog()
        .ability(ability)
        .unwrap()
        .primary_program()
        .unwrap();
    let draw = pack.abilities(pack.id_for_name("Draw Device").unwrap())[0]
        .primary_program()
        .unwrap();
    for (left, right, accepted) in [(2, 3, false), (3, 2, false), (1, 3, true)] {
        let mut catalog = pack.catalog().clone();
        let body = &mut catalog.programs[usize::try_from(program.index()).unwrap()];
        random_program(body, left, false);
        let then_operations = body.operations[..2].to_vec();
        random_program(body, right, false);
        let mut else_operations = body.operations[..2].to_vec();
        if let Operation::ApplyAction {
            continuation_slot, ..
        } = &mut else_operations[1]
        {
            *continuation_slot = Some(1);
        }
        let condition = Register::new(20, ValueType::Bool);
        body.operations = vec![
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
        ];
        pack.ruleset()
            .verify(body)
            .expect("valid sibling-local registers");
        stage(&mut catalog, ability, program, draw, Site::Alternative);
        let hash = catalog.canonical_hash();
        let result = CardPack::from_compiled_catalog(catalog, pack.ruleset().clone(), hash);
        if accepted {
            result.expect("both branches are noninteractive");
        } else {
            assert!(
                matches!(
                    result,
                    Err(CardPackError::UnsupportedResolutionInvocation { .. })
                ),
                "branches {left}, {right}"
            );
        }
    }
}

fn damage_result_program(program: &mut vizier_rules::Program) {
    let player = program.parameters[0];
    let target = Register::new(10, ValueType::Target);
    let amount = Register::new(11, ValueType::Int);
    let result = Register::new(12, ValueType::DamageResult);
    let kind = ActionKind::GainLifeEqualToDamageDealtBoundedByRecipient;
    program.operations = vec![
        Operation::AsTarget {
            out: target,
            input: player,
        },
        Operation::ConstInt {
            out: amount,
            value: 1,
        },
        Operation::ProposeEventWithResult {
            out: result,
            kind: vizier_rules::ProposalKind::Damage,
            inputs: vec![target, amount],
        },
        Operation::ApplyAction {
            kind,
            inputs: vec![player, result, target],
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ];
    program.required_capabilities =
        [Capability::DamageProposal, Capability::CoreAction(kind)].into();
}

#[test]
fn damage_results_require_instruction_evaluation_in_all_program_slots() {
    let pack = pack();
    let draw = pack.abilities(pack.id_for_name("Draw Device").unwrap())[0]
        .primary_program()
        .unwrap();
    for name in ["Library Spell", "Library Device"] {
        let ability = pack.abilities(pack.id_for_name(name).unwrap())[0].id;
        let program = pack
            .catalog()
            .ability(ability)
            .unwrap()
            .primary_program()
            .unwrap();
        for site in [
            Site::Primary,
            Site::Mode,
            Site::Preparation,
            Site::Alternative,
        ] {
            let mut catalog = pack.catalog().clone();
            let body = &mut catalog.programs[usize::try_from(program.index()).unwrap()];
            damage_result_program(body);
            pack.ruleset()
                .verify(body)
                .expect("verified damage-result program");
            stage(&mut catalog, ability, program, draw, site);
            let hash = catalog.canonical_hash();
            assert!(
                matches!(
                CardPack::from_compiled_catalog(catalog.clone(), pack.ruleset().clone(), hash),
                Err(CardPackError::UnsupportedResolutionInvocation { ability: found, program: id })
                    if found == ability && id == program),
                "{name}: {site:?}"
            );
            if matches!(site, Site::Primary | Site::Mode) {
                catalog.abilities[usize::try_from(ability.index()).unwrap()]
                    .resolution_number_choice = None;
                let hash = catalog.canonical_hash();
                CardPack::from_compiled_catalog(catalog, pack.ruleset().clone(), hash)
                    .expect("ordinary or modal damage-result invocation");
            }
        }
    }
}
