//! Admission contracts for handlers that consume one complete effect list.

use vizier_content_magic::{AbilityDefinition, AbilityKind, ProgramId, ResolutionSacrificeOutcome};
use vizier_rules::{ActionInvocation, ActionKind, Program, ProgramInvocations};

#[path = "resolution_whole_effect_copy_target.rs"]
mod copy_target;

#[derive(Clone, Copy)]
enum Owner {
    Spell,
    Ability,
    Either,
    CopyTargetSpell,
    ChosenDiscard,
}

fn owner(action: &ActionInvocation) -> Option<Owner> {
    match action.kind {
        ActionKind::LoseLifeDiscardAndSacrificeFraction
        | ActionKind::ControlPlayerToPlayChosenHandCard
        | ActionKind::EqualizeLandHandCreatureCounts
        | ActionKind::MoveTargetsToRegionInChosenOrder
        | ActionKind::OrderRegionCardsIntoRegion
        | ActionKind::RepeatedRegionCardChoiceWithOptionalManaPayment
        | ActionKind::DestroyTargetsThenDamageCreaturesAndPlayersByDestroyedCount
        | ActionKind::ForceLandManaAbilitiesAndTransferPool => Some(Owner::Spell),
        ActionKind::CopyTargetSpell => Some(Owner::CopyTargetSpell),
        ActionKind::ReassignSpellTarget
        | ActionKind::AttachTargetToTarget
        | ActionKind::DetachSource
        | ActionKind::ChooseTappedState => Some(Owner::Either),
        // Face-down exile uses the generic core-action planner, not the
        // standalone attached-object movement handler. Unknown operands must
        // support both possible paths.
        ActionKind::MoveAttachedObject if action.boolean_inputs.get(3) == Some(&Some(true)) => None,
        ActionKind::ReversibleAuraForm
        | ActionKind::MayCastCreatureCardFaceDown
        | ActionKind::MoveAttachedObject
        | ActionKind::RelocateAttachedObjectWithTapState => Some(Owner::Ability),
        ActionKind::TargetHandDiscardByChooser
        | ActionKind::TargetHandOptionalNonlandDiscardByChooser => Some(Owner::ChosenDiscard),
        _ => None,
    }
}

/// Shared staging boundary; callers separately validate the sacrifice owner.
pub(super) fn supports_context(
    definition: &AbilityDefinition,
    id: ProgramId,
    program: &Program,
    invocations: &ProgramInvocations,
) -> bool {
    invocations.actions_are_isolated
        && !super::super::handles(program)
        && definition.resolution_object_choice.is_none()
        && definition.resolution_payment.is_none()
        && definition.resolution_subgame.is_none()
        && (definition.programs.resolution == Some(id)
            || definition
                .mode_choice
                .as_ref()
                .is_some_and(|choice| choice.modes.iter().any(|mode| mode.program == id)))
}

pub(super) fn supports_invocation(
    definition: &AbilityDefinition,
    id: ProgramId,
    program: &Program,
    invocations: &ProgramInvocations,
) -> bool {
    if invocations
        .actions
        .iter()
        .any(|action| action.kind == ActionKind::ReversibleAuraForm)
        && vizier_content_magic::licid::decode_resolution(program).is_none()
    {
        return false;
    }
    if vizier_content_magic::decode_opponent_discard(program).is_some() {
        return definition.kind == AbilityKind::Triggered
            && definition.programs.resolution == Some(id)
            && definition.resolution_sacrifice.is_none()
            && definition.resolution_payment.is_none()
            && definition.resolution_object_choice.is_none();
    }
    // Triggered modal branches run through the instruction cursor, which owns
    // counted hand discard and resumes the next selected branch afterward.
    if definition.kind == AbilityKind::Triggered
        && definition
            .mode_choice
            .as_ref()
            .is_some_and(|choice| choice.modes.iter().any(|mode| mode.program == id))
        && definition.resolution_sacrifice.is_none()
        && definition.resolution_payment.is_none()
        && definition.resolution_object_choice.is_none()
        && invocations.actions.len() == 1
        && invocations.actions[0].kind == ActionKind::TargetHandDiscardByChooser
        && invocations.actions_are_isolated
    {
        return true;
    }
    let cursor_attachment =
        super::super::handles(program) && super::super::supports_invocation(definition, program);
    let chosen_equipment = cursor_attachment
        && definition.kind == AbilityKind::Spell
        && definition.programs.resolution == Some(id)
        && definition.resolution_payment.is_none()
        && program
            .required_capabilities
            .contains(&vizier_rules::Capability::CoreAction(
                ActionKind::AttachTargetToTarget,
            ))
        && vizier_content_magic::optional_equipment_attachment::decode(program).is_some();
    let mut owners = invocations
        .actions
        .iter()
        .filter(|action| !(cursor_attachment && action.kind == ActionKind::AttachSourceToTarget))
        .filter(|action| !(chosen_equipment && action.kind == ActionKind::AttachTargetToTarget))
        .filter_map(owner)
        .peekable();
    if owners.peek().is_none() {
        return true;
    }
    // The instruction cursor owns counted discard when a surrounding typed
    // instruction (such as Awaken) requires a resumable suffix. Other whole-list
    // handlers still require isolation and must not enter that cursor.
    if super::super::supports_invocation(definition, program)
        && owners
            .clone()
            .all(|owner| matches!(owner, Owner::ChosenDiscard))
    {
        return true;
    }
    if !supports_context(definition, id, program, invocations) {
        return false;
    }
    let spell = definition.kind == AbilityKind::Spell;
    let ability = matches!(
        definition.kind,
        AbilityKind::Activated | AbilityKind::Triggered
    );
    let ordinary = definition.resolution_sacrifice.is_none();
    owners.all(|owner| match owner {
        Owner::Spell => spell && ordinary,
        Owner::Ability => ability && ordinary,
        Owner::Either => (spell || ability) && ordinary,
        Owner::CopyTargetSpell => {
            (spell && ordinary)
                || copy_target::supports_ability(definition, id, program, invocations)
        }
        Owner::ChosenDiscard => {
            ((spell || targeted_discard_trigger(definition, program)) && ordinary)
                || (ability
                    && definition
                        .resolution_sacrifice
                        .as_ref()
                        .is_some_and(|sacrifice| {
                            sacrifice.effect_on == ResolutionSacrificeOutcome::Sacrificed
                        }))
        }
    })
}

/// An ordinary trigger owns a private counted discard only after announcing and
/// validating its player target. Captured-player sacrifice procedures retain
/// their separate owner and cannot bypass their payment by dropping metadata.
fn targeted_discard_trigger(definition: &AbilityDefinition, program: &Program) -> bool {
    use vizier_rules::{Operation, ValueType};
    let [target] = definition.targets.as_slice() else {
        return false;
    };
    let [player] = program.parameters.as_slice() else {
        return false;
    };
    if definition.kind != AbilityKind::Triggered
        || player.value_type != ValueType::Player
        || !matches!(
            target.predicate,
            vizier_content_magic::TargetPredicate::Player
                | vizier_content_magic::TargetPredicate::OpponentPlayer
        )
        || target.minimum != 1
        || target.maximum != 1
    {
        return false;
    }
    matches!(program.operations.as_slice(), [
        Operation::ValidateTarget { target: validated, target_spec: 1 },
        Operation::ConstInt { out: count, value },
        Operation::ApplyAction { kind: ActionKind::TargetHandDiscardByChooser, inputs, continuation_slot: Some(0), .. },
        Operation::Return,
    ] if validated == player && (1..=i64::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)).contains(value)
        && inputs.as_slice() == [*player, *player, *count])
}
