use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, MAXIMUM_BOUNDED_ITEMS, Operation,
    Program, ProgramKind, RegionKind, Register, ValueType,
};

use crate::ability_spec::{AbilitySpec, EffectSpec};
use crate::{
    AbilityAst, AbilityKind, AbilityZone, EffectPlayer, InspectionSubject, LibraryTopAction,
    TargetSpecPredicate, ZoneMoveDestination,
};

pub(crate) fn activated_graveyard_return(
    mut activation: crate::ActivationSpec,
    additional: Vec<crate::AdditionalCostSpec>,
) -> (AbilityAst, &'static str, &'static str) {
    activation.active_zones = Some(vec![AbilityZone::Graveyard]);
    (
        AbilityAst::ActivatedEffects {
            activation,
            additional_costs: additional,
            targets: Vec::new(),
            mode_choice: None,
            effects: vec![
                crate::compiler_activated::source_return::move_source_effect(
                    ZoneMoveDestination::SourceControllerBattlefield,
                ),
            ],
            duration: None,
        },
        "activated.return_source_from_graveyard",
        "zone.return_source_to_battlefield",
    )
}

pub(crate) fn inspected_hand_choice(
    effects: &[EffectSpec],
) -> Option<&crate::ResolutionObjectChoiceSpec> {
    let [EffectSpec::LibraryTop(LibraryTopAction::ChooseInspectedCardToHand { choice, .. })] =
        effects
    else {
        return None;
    };
    Some(choice)
}

pub(super) fn lower_effects(spec: &AbilitySpec) -> Option<Program> {
    match spec.effects.as_slice() {
        [
            EffectSpec::LibraryTop(LibraryTopAction::ChooseInspectedCardToHand {
                count,
                remainder,
                ..
            }),
        ] if spec.targets.is_empty()
            && spec.mode_choice.is_none()
            && spec.duration.is_none()
            && (1..=MAXIMUM_BOUNDED_ITEMS).contains(count) =>
        {
            let kind = match spec.kind {
                crate::AbilityKind::Spell | crate::AbilityKind::Activated => {
                    ProgramKind::Resolution
                }
                crate::AbilityKind::Triggered => ProgramKind::TriggerResolution,
                crate::AbilityKind::Static => return None,
            };
            Some(vizier_content_magic::inspected_library_hand::program(
                *count, *remainder, kind,
            ))
        }
        [
            EffectSpec::LibraryTop(LibraryTopAction::AttachedControllerLandBranch {
                power,
                toughness,
            }),
        ] if spec.kind == crate::AbilityKind::Triggered
            && spec.targets.is_empty()
            && spec.mode_choice.is_none()
            && spec.duration.is_none()
            && spec.trigger.as_ref().is_some_and(|trigger| {
                trigger.event == crate::TriggerEventKind::StepOrPhase
                    && trigger.step == Some(crate::TriggerStep::Upkeep)
                    && trigger.controller_scope == crate::TriggerControllerScope::AttachedController
                    && trigger.subject == crate::TriggerSubject::AttachedObject
            }) =>
        {
            Some(
                vizier_content_magic::attached_trigger_programs::reveal_land_or_modify(
                    *power, *toughness,
                ),
            )
        }

        [
            EffectSpec::LibraryTop(LibraryTopAction::ChooseInspectedPlacement {
                card_type,
                tapped,
                fallback,
            }),
        ] if spec.targets.is_empty() && spec.mode_choice.is_none() && spec.duration.is_none() => {
            let kind = match spec.kind {
                crate::AbilityKind::Activated => ProgramKind::Resolution,
                crate::AbilityKind::Triggered => ProgramKind::TriggerResolution,
                crate::AbilityKind::Spell | crate::AbilityKind::Static => return None,
            };
            Some(vizier_content_magic::inspected_top_placement::program(
                *card_type, *tapped, *fallback, kind,
            ))
        }
        [EffectSpec::Inspect(subject)] => lower_inspection(spec, *subject),
        [EffectSpec::LibraryTop(LibraryTopAction::ExileForPlay { count, duration })]
            if *count > 0 && *count <= MAXIMUM_BOUNDED_ITEMS =>
        {
            Some(super::exile_play::lower(*count, Some(duration.clone())))
        }
        [
            EffectSpec::LibraryTop(LibraryTopAction::ExileForPlayIfFreerunning { ordinary_count }),
        ] if spec.kind == crate::AbilityKind::Spell
            && spec.targets.is_empty()
            && spec.mode_choice.is_none()
            && spec.duration.is_none() =>
        {
            vizier_rules::freerunning_top_exile_program(*ordinary_count)
        }
        [EffectSpec::LibraryTop(LibraryTopAction::ExileUntilNextExile)]
            if spec.targets.is_empty() && spec.mode_choice.is_none() && spec.duration.is_none() =>
        {
            let kind = match spec.kind {
                crate::AbilityKind::Activated => ProgramKind::Resolution,
                crate::AbilityKind::Triggered => ProgramKind::TriggerResolution,
                crate::AbilityKind::Spell | crate::AbilityKind::Static => return None,
            };
            Some(vizier_rules::top_exile_grant_program(kind))
        }
        [EffectSpec::LibraryTop(LibraryTopAction::ExileAndPlayDuringResolution { count })]
            if (1..=MAXIMUM_BOUNDED_ITEMS).contains(count) && spec.targets.is_empty() =>
        {
            Some(super::exile_play::lower(*count, None))
        }
        [EffectSpec::LibraryTop(LibraryTopAction::RandomExileAndReorder { look, count })]
            if spec.kind == crate::AbilityKind::Activated
                && *look > 0
                && *count > 0
                && *count <= *look
                && *look <= MAXIMUM_BOUNDED_ITEMS =>
        {
            Some(lower_randomly_exile_top_cards(*look, *count))
        }
        _ => None,
    }
}

fn lower_inspection(spec: &AbilitySpec, subject: InspectionSubject) -> Option<Program> {
    let kind = resolution_kind(spec.kind)?;
    match subject {
        InspectionSubject::LibraryTop { owner, count } => {
            let targeted = match owner {
                EffectPlayer::AbilityController if spec.targets.is_empty() => false,
                EffectPlayer::Target if single_player_target(spec) => true,
                _ => return None,
            };
            lower_look_at_library_top(count, targeted, kind)
        }
        InspectionSubject::TargetObject
            if matches!(spec.targets.as_slice(), [target]
                if target.minimum == 1
                    && target.maximum == 1
                    && target.predicate == TargetSpecPredicate::FaceDownCreature) =>
        {
            Some(lower_look_at_object(kind))
        }
        InspectionSubject::TargetHand { random_card } if single_player_target(spec) => {
            let mut program = crate::compiler_effects::inspect_hand_program(kind, random_card);
            if kind == ProgramKind::TriggerResolution {
                validate_inspection_target(&mut program);
            }
            Some(program)
        }
        InspectionSubject::TargetObject | InspectionSubject::TargetHand { .. } => None,
    }
}

fn resolution_kind(kind: AbilityKind) -> Option<ProgramKind> {
    match kind {
        AbilityKind::Spell | AbilityKind::Activated => Some(ProgramKind::Resolution),
        AbilityKind::Triggered => Some(ProgramKind::TriggerResolution),
        AbilityKind::Static => None,
    }
}

fn single_player_target(spec: &AbilitySpec) -> bool {
    matches!(spec.targets.as_slice(), [target]
        if target.minimum == 1
            && target.maximum == 1
            && matches!(target.predicate, TargetSpecPredicate::Player | TargetSpecPredicate::OpponentPlayer))
}

fn validate_inspection_target(program: &mut Program) {
    program
        .required_capabilities
        .insert(Capability::TargetValidation);
    program.operations.insert(
        0,
        Operation::ValidateTarget {
            target: program.parameters[0],
            target_spec: 1,
        },
    );
}

pub(super) fn lower_look_at_library_top(
    count: u16,
    targeted: bool,
    kind: ProgramKind,
) -> Option<Program> {
    if !(1..=MAXIMUM_BOUNDED_ITEMS).contains(&count) {
        return None;
    }
    let owner = Register::new(0, ValueType::Player);
    let viewer = if targeted {
        Register::new(1, ValueType::Player)
    } else {
        owner
    };
    let count_value = Register::new(2, ValueType::Int);
    let mut program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind,
        parameters: if targeted {
            vec![owner, viewer]
        } else {
            vec![viewer]
        },
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::RegionQuery,
            Capability::CoreAction(ActionKind::InspectLibraryTop),
        ]),
        operations: vec![
            Operation::ConstInt {
                out: count_value,
                value: i64::from(count),
            },
            Operation::ApplyAction {
                kind: ActionKind::InspectLibraryTop,
                inputs: vec![viewer, owner, count_value],
                continuation_slot: None,
                item_bound: count,
            },
            Operation::Return,
        ],
    };
    if targeted && kind == ProgramKind::TriggerResolution {
        validate_inspection_target(&mut program);
    }
    Some(program)
}

fn lower_look_at_object(kind: ProgramKind) -> Program {
    let target = Register::new(0, ValueType::Target);
    let viewer = Register::new(1, ValueType::Player);
    let mut program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind,
        parameters: vec![target, viewer],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::CoreAction(ActionKind::InspectObject)]),
        operations: vec![
            Operation::ApplyAction {
                kind: ActionKind::InspectObject,
                inputs: vec![viewer, target],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    };
    validate_inspection_target(&mut program);
    program
}

fn lower_randomly_exile_top_cards(look: u16, count: u16) -> Program {
    let controller = Register::new(0, ValueType::Player);
    let library = Register::new(1, ValueType::Region);
    let exile = Register::new(2, ValueType::Region);
    let look_value = Register::new(3, ValueType::Int);
    let count_value = Register::new(4, ValueType::Int);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![controller],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::RegionQuery,
            Capability::CoreAction(ActionKind::RandomlyExileTopCards),
            Capability::CoreAction(ActionKind::ReorderRegionTop),
        ]),
        operations: vec![
            Operation::ResolveRegion {
                out: library,
                kind: RegionKind::Library,
                owner: Some(controller),
            },
            Operation::ResolveRegion {
                out: exile,
                kind: RegionKind::Exile,
                owner: None,
            },
            Operation::ConstInt {
                out: look_value,
                value: i64::from(look),
            },
            Operation::ConstInt {
                out: count_value,
                value: i64::from(count),
            },
            Operation::ApplyAction {
                kind: ActionKind::RandomlyExileTopCards,
                inputs: vec![controller, library, exile, look_value, count_value],
                continuation_slot: None,
                item_bound: look,
            },
            Operation::ApplyAction {
                kind: ActionKind::ReorderRegionTop,
                inputs: vec![controller, library, count_value],
                continuation_slot: Some(0),
                item_bound: count,
            },
            Operation::Return,
        ],
    }
}
