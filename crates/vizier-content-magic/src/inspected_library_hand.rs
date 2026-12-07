//! The controller selects one eligible card from a bounded private inspection.
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, MAXIMUM_BOUNDED_ITEMS, Operation,
    Program, ProgramKind, RegionKind, Register, ValueType,
};

const PLAYER: Register = Register::new(0, ValueType::Player);
const COUNT: Register = Register::new(1, ValueType::Int);
const ORDER: Register = Register::new(2, ValueType::Bool);
const GRAVEYARD: Register = Register::new(2, ValueType::Region);
const ACTION: ActionKind = ActionKind::InspectedLibraryCardToHand;
const CAPABILITIES: [Capability; 6] = [
    Capability::CandidateSelection,
    Capability::PlayerDecision,
    Capability::RegionQuery,
    Capability::RevealProposal,
    Capability::ZoneMoveProposal,
    Capability::CoreAction(ACTION),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Remainder<Zone = ()> {
    RandomBottom,
    ChosenBottom,
    Graveyard(Zone),
}

impl<Zone> Remainder<Zone> {
    #[must_use]
    pub const fn needs_order(&self) -> bool {
        matches!(self, Self::ChosenBottom | Self::Graveyard(_))
    }

    #[must_use]
    pub const fn bottom(chosen: bool) -> Self {
        if chosen {
            Self::ChosenBottom
        } else {
            Self::RandomBottom
        }
    }
}

#[must_use]
pub fn program(count: u16, remainder: Remainder, kind: ProgramKind) -> Program {
    let (destination, operand) = match remainder {
        Remainder::RandomBottom | Remainder::ChosenBottom => (
            Operation::ConstBool {
                out: ORDER,
                value: remainder.needs_order(),
            },
            ORDER,
        ),
        Remainder::Graveyard(()) => (
            Operation::ResolveRegion {
                out: GRAVEYARD,
                kind: RegionKind::Graveyard,
                owner: Some(PLAYER),
            },
            GRAVEYARD,
        ),
    };
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind,
        parameters: vec![PLAYER],
        captures: Vec::new(),
        required_capabilities: CAPABILITIES.into(),
        operations: vec![
            Operation::ConstInt {
                out: COUNT,
                value: i64::from(count),
            },
            destination,
            Operation::ApplyAction {
                kind: ACTION,
                inputs: vec![PLAYER, COUNT, operand],
                continuation_slot: Some(0),
                item_bound: count,
            },
            Operation::Return,
        ],
    }
}

#[must_use]
pub fn decode(program: &Program) -> Option<(u16, Remainder)> {
    if !program
        .required_capabilities
        .contains(&Capability::CoreAction(ACTION))
    {
        return None;
    }
    let [
        Operation::ConstInt { out: COUNT, value },
        destination,
        Operation::ApplyAction {
            kind: ACTION,
            inputs,
            continuation_slot: Some(0),
            item_bound,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return None;
    };
    let (remainder, operand) = match destination {
        Operation::ConstBool { out: ORDER, value } => (Remainder::bottom(*value), ORDER),
        Operation::ResolveRegion {
            out: GRAVEYARD,
            kind: RegionKind::Graveyard,
            owner: Some(PLAYER),
        } => (Remainder::Graveyard(()), GRAVEYARD),
        _ => return None,
    };
    (matches!(
        program.kind,
        ProgramKind::Resolution | ProgramKind::TriggerResolution
    ) && program.parameters == [PLAYER]
        && program.captures.is_empty()
        && program.required_capabilities.len() == CAPABILITIES.len()
        && CAPABILITIES
            .iter()
            .all(|capability| program.required_capabilities.contains(capability))
        && inputs == &[PLAYER, COUNT, operand]
        && (1..=MAXIMUM_BOUNDED_ITEMS).contains(item_bound)
        && *value == i64::from(*item_bound))
    .then_some((*item_bound, remainder))
}

/// Return the selection for an ordinary, nonmodal invocation.
#[must_use]
pub fn choice(
    ability: &crate::AbilityDefinition,
) -> Option<&crate::ResolutionObjectChoiceDefinition> {
    if !ability.targets.is_empty() || ability.mode_choice.is_some() {
        return None;
    }
    ability
        .resolution_object_choice
        .as_deref()
        .filter(|choice| valid_choice(choice))
}

/// Return the selection attached to an individual mode.
#[must_use]
pub fn mode_choice(
    mode: &crate::ModeDefinition,
) -> Option<&crate::ResolutionObjectChoiceDefinition> {
    if !mode.targets.is_empty() {
        return None;
    }
    mode.resolution_object_choice
        .as_deref()
        .filter(|choice| valid_choice(choice))
}

fn valid_choice(choice: &crate::ResolutionObjectChoiceDefinition) -> bool {
    use crate::{AbilityZone::Library, TargetPredicate, TriggerPlayer::AbilityController};
    choice.source_player == AbilityController
        && choice.chooser == AbilityController
        && choice.minimum <= 1
        && choice.maximum == 1
        && matches!(
            &choice.predicate,
            TargetPredicate::SourceControllerZoneCards { zone: Library, .. }
                | TargetPredicate::SourceControllerZoneCardsWithAnySubtype { zone: Library, .. }
                | TargetPredicate::SourceControllerZoneCardsWithColors { zone: Library, .. }
                | TargetPredicate::SourceControllerZoneCardsWithTypesAndManaValue {
                    zone: Library,
                    ..
                }
                | TargetPredicate::ZoneCards { zone: Library, .. }
        )
}

fn owns_choice(program: &Program) -> bool {
    program
        .required_capabilities
        .contains(&Capability::CoreAction(ACTION))
}

fn compatible_staging(ability: &crate::AbilityDefinition) -> bool {
    ability.resolution_payment.is_none()
        && ability.resolution_sacrifice.is_none()
        && ability.resolution_number_choice.is_none()
        && ability.resolution_subgame.is_none()
        && ability.resolution_objects.is_empty()
}

/// Verify that an inspected choice cannot enter an unrelated staging owner.
pub(crate) fn valid_staging(
    ability: &crate::AbilityDefinition,
    catalog: &crate::DefinitionCatalog,
) -> Option<bool> {
    let program = catalog.program(ability.programs.resolution?)?;
    owns_choice(program).then(|| {
        decode(program).is_some() && choice(ability).is_some() && compatible_staging(ability)
    })
}

/// A mode that owns an inspection supplies the complete policy for its continuation.
pub(crate) fn valid_modes(
    ability: &crate::AbilityDefinition,
    catalog: &crate::DefinitionCatalog,
) -> bool {
    let Some(choice) = &ability.mode_choice else {
        return true;
    };
    choice.modes.iter().all(|mode| {
        let Some(program) = catalog.program(mode.program) else {
            return false;
        };
        if !owns_choice(program) {
            return mode.resolution_object_choice.is_none();
        }
        choice.minimum == 1
            && choice.maximum == 1
            && !choice.allow_repetition
            && !choice.commander_both
            && ability.resolution_object_choice.is_none()
            && compatible_staging(ability)
            && mode_choice(mode).is_some()
            && decode(program).is_some()
    })
}
