//! Admission contracts for handlers that consume one complete effect list.

use std::collections::{BTreeMap, BTreeSet};

use vizier_content_magic::{AbilityDefinition, AbilityKind, ProgramId, ResolutionSacrificeOutcome};
use vizier_rules::{
    ActionInvocation, ActionKind, Program, ProgramInvocations, choice_prefix, register_flow,
};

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
        ActionKind::RetargetStackObject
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
    (invocations.actions_are_isolated
        // Only a spell commits effects beside its new targets.
        || (definition.kind == AbilityKind::Spell
            && vizier_rules::choice_prefix::beside_retarget(program)))
        // A resolution that first asks for a sacrifice keeps its own owner:
        // the cursor takes no ability with one.
        && (definition.resolution_sacrifice.is_some() || !super::super::handles(program))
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
    if vizier_content_magic::decode_group_discard(program).is_some() {
        return matches!(
            (definition.kind, program.kind),
            (
                AbilityKind::Triggered,
                vizier_rules::ProgramKind::TriggerResolution
            ) | (
                AbilityKind::Activated | AbilityKind::Spell,
                vizier_rules::ProgramKind::Resolution
            )
        ) && definition.targets.is_empty()
            && definition.mode_choice.is_none()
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
    let sequenced_retarget = super::super::retarget::sequenced(program);
    let mut owners = invocations
        .actions
        .iter()
        .filter(|action| !(cursor_attachment && action.kind == ActionKind::AttachSourceToTarget))
        .filter(|action| !(chosen_equipment && action.kind == ActionKind::AttachTargetToTarget))
        // The cursor owns new targets inside a sequence.
        .filter(|action| !(sequenced_retarget && action.kind == ActionKind::RetargetStackObject))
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
            (spell && ordinary) || copy_target::supports_ability(definition, id, invocations)
        }
        Owner::ChosenDiscard => {
            ((spell || targeted_discard_ability(definition, program)) && ordinary)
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

/// A single captured payment count can determine a private discard. The
/// validated target owns the hand and chooses the cards (rules 603.3d,
/// 701.9b and 702.33c). No additional instructions may use that capture.
fn entry_payment_discard(definition: &AbilityDefinition, program: &Program) -> bool {
    use vizier_content_magic::{
        AbilityZone, TargetPredicate, TriggerCapture, TriggerEventKind, TriggerSubject,
    };
    use vizier_rules::{Operation, ProgramKind, ValueType};

    let Some(trigger) = definition.trigger.as_ref() else {
        return false;
    };
    let [target] = definition.targets.as_slice() else {
        return false;
    };
    let [
        Operation::ValidateTarget {
            target: player,
            target_spec: 1,
        },
        Operation::ApplyAction {
            kind: ActionKind::TargetHandDiscardByChooser,
            inputs,
            continuation_slot: Some(0),
            ..
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return false;
    };
    let [hand, chooser, amount] = inputs.as_slice() else {
        return false;
    };
    definition.kind == AbilityKind::Triggered
        && definition.activation.is_none()
        && definition.mode_choice.is_none()
        && definition.resolution_sacrifice.is_none()
        && definition.resolution_payment.is_none()
        && definition.resolution_number_choice.is_none()
        && definition.resolution_object_choice.is_none()
        && definition.resolution_objects.is_empty()
        && trigger.event == TriggerEventKind::ZoneChange
        && trigger.subject == TriggerSubject::Source
        && trigger.to_zone == Some(AbilityZone::Battlefield)
        && trigger.intervening_condition.is_none()
        && trigger.captures == [TriggerCapture::TimesKicked]
        && target.minimum == 1
        && target.maximum == 1
        && target.predicate == TargetPredicate::OpponentPlayer
        && program.kind == ProgramKind::TriggerResolution
        && program.captures.is_empty()
        && program.parameters.len() == 2
        && program.parameters.contains(player)
        && program.parameters.contains(amount)
        && player.value_type == ValueType::Player
        && hand == player
        && chooser == player
        && amount.value_type == ValueType::Int
}

/// An ordinary ability owns a private counted discard only after announcing and
/// validating its player target. Captured-player sacrifice procedures retain
/// their separate owner and cannot bypass their payment by dropping metadata.
fn targeted_discard_ability(definition: &AbilityDefinition, program: &Program) -> bool {
    use vizier_rules::ValueType;
    if entry_payment_discard(definition, program) {
        return true;
    }
    let [target] = definition.targets.as_slice() else {
        return false;
    };
    let Some((&player, extra)) = program.parameters.split_first() else {
        return false;
    };
    let activated = definition.kind == AbilityKind::Activated
        && definition.activation.is_some()
        && definition.trigger.is_none()
        && program.kind == vizier_rules::ProgramKind::Resolution;
    let triggered = definition.kind == AbilityKind::Triggered
        && program.kind == vizier_rules::ProgramKind::TriggerResolution;
    // Such an ability reads no object but its source.
    let plain = definition.mode_choice.is_none()
        && definition.resolution_number_choice.is_none()
        && definition.resolution_objects.is_empty();
    if !((activated && plain) || definition.kind == AbilityKind::Triggered)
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
    // With no paid or attached objects, the object parameter of an activation
    // or a trigger is its source, also as the last known object after it left
    // (rule 608.2h). A player parameter is the controller or another player of
    // the ability, which no answer changes.
    let bare_source = plain
        && definition.additional_costs.is_empty()
        && definition.link.is_none()
        && !definition
            .traits
            .contains(&vizier_content_magic::AbilityTrait::UsesAttachedObject);
    let bound = extra.iter().all(|parameter| match parameter.value_type {
        ValueType::Object => bare_source,
        ValueType::Player => plain,
        ValueType::Bool
        | ValueType::Int
        | ValueType::ObjectSet
        | ValueType::Region
        | ValueType::Definition
        | ValueType::Ability
        | ValueType::Target
        | ValueType::TargetSet
        | ValueType::Cost
        | ValueType::Payment
        | ValueType::Characteristics
        | ValueType::Duration
        | ValueType::ScheduleBoundary
        | ValueType::EventProposal
        | ValueType::EventSet
        | ValueType::DecisionOptionSet
        | ValueType::Visibility
        | ValueType::Unit
        | ValueType::PlayerSet
        | ValueType::Subtype
        | ValueType::DamageResult
        | ValueType::EntryValueDomain
        | ValueType::VoteDomain
        | ValueType::CapturedRule
        | ValueType::CombatMembership
        | ValueType::CardName
        | ValueType::Color
        | ValueType::BasicLandType
        | ValueType::CounterKind => false,
    }) && extra
        .iter()
        .filter(|parameter| parameter.value_type == ValueType::Object)
        .count()
        <= 1;
    bound
        && (activated || triggered || extra.is_empty())
        && self_discard_inputs(&program.operations, player, extra.iter().copied())
}

/// The private hand belongs to the validated target and that player alone
/// chooses. The engine evaluates the whole program again at each answer, so
/// the count can be any value that the program reads or computes from its
/// player, its other bound inputs and the state. A printed count has the hand selection's
/// bound, and the selection limits the discard to the cards there are (609.3).
/// Work is linear in the program.
fn self_discard_inputs(
    operations: &[vizier_rules::Operation],
    player: vizier_rules::Register,
    bound: impl IntoIterator<Item = vizier_rules::Register>,
) -> bool {
    use vizier_rules::{CounterKind, Operation, QueryKind};
    let [
        instructions @ ..,
        Operation::ApplyAction {
            kind: ActionKind::TargetHandDiscardByChooser,
            inputs: discard,
            continuation_slot: Some(0),
            ..
        },
        Operation::Return,
    ] = operations
    else {
        return false;
    };
    let [_, _, count] = discard.as_slice() else {
        return false;
    };
    let mut validated = false;
    let mut constants = BTreeMap::new();
    let mut known = BTreeSet::from([player.index]);
    known.extend(bound.into_iter().map(|register| register.index));
    for operation in instructions {
        if let Operation::ValidateTarget {
            target,
            target_spec: 1,
        } = operation
        {
            if validated || *target != player {
                return false;
            }
            validated = true;
            continue;
        }
        // A capture is a value of an earlier time, not of this resolution.
        if !choice_prefix::read_only(operation)
            || matches!(
                operation,
                Operation::Capture { .. }
                    | Operation::LoadCapture { .. }
                    | Operation::ValidateTarget { .. }
            )
            || !register_flow::reads(operation)
                .iter()
                .all(|register| known.contains(&register.index))
        {
            return false;
        }
        if let Operation::ConstInt { out, value } = operation {
            constants.insert(out.index, *value);
        }
        if let Operation::Query {
            kind: QueryKind::ObjectReferenceCounterCount,
            inputs,
            ..
        } = operation
            && inputs
                .get(1)
                .and_then(|tag| constants.get(&tag.index))
                .is_none_or(|tag| CounterKind::from_runtime_tag(*tag).is_none())
        {
            return false;
        }
        known.extend(register_flow::defines(operation).map(|register| register.index));
    }
    validated
        && discard.as_slice() == [player, player, *count]
        && known.contains(&count.index)
        && constants.get(&count.index).is_none_or(|value| {
            (1..=i64::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)).contains(value)
        })
}

/// The printed text compiles, builds its catalog and passes this admission.
#[test]
fn a_targeted_trigger_admits_a_discard_count_that_it_computes() {
    let source = r#"{"oracle_id":"d17bfa94-5046-46ae-80af-be5d1d35af13","name":"Lord Xander, the Collector","layout":"normal","mana_cost":"{4}{U}{B}{R}","type_line":"Legendary Creature — Vampire Demon Noble","power":"6","toughness":"6","keywords":["Mill"],"oracle_text":"When Lord Xander enters, target opponent discards half the cards in their hand, rounded down.\nWhenever Lord Xander attacks, defending player mills half their library, rounded down.\nWhen Lord Xander dies, target opponent sacrifices half the nonland permanents they control of their choice, rounded down."}"#;
    let pack = crate::CardPack::from_json_lines(source).unwrap();
    super::verify_invocations(pack.catalog()).unwrap();
}

#[test]
fn counted_discard_requires_a_validated_chooser_and_a_bound_amount() {
    use vizier_rules::{CounterKind, Operation, QueryKind, Register, ValueType};

    let player = Register::new(0, ValueType::Player);
    let source = Register::new(1, ValueType::Object);
    let tag = Register::new(2, ValueType::Int);
    let count = Register::new(3, ValueType::Int);
    let validate = Operation::ValidateTarget {
        target: player,
        target_spec: 1,
    };
    let constant = |value| Operation::ConstInt { out: tag, value };
    let read = Operation::Query {
        out: count,
        kind: QueryKind::ObjectReferenceCounterCount,
        inputs: vec![source, tag],
    };
    let choose = |chooser, amount| Operation::ApplyAction {
        kind: ActionKind::TargetHandDiscardByChooser,
        inputs: vec![player, chooser, amount],
        continuation_slot: Some(0),
        item_bound: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
    };
    let counter = |kind, chooser| {
        [
            validate.clone(),
            constant(kind),
            read.clone(),
            choose(chooser, count),
            Operation::Return,
        ]
    };
    let charge = CounterKind::Charge.runtime_tag();
    let paid = counter(charge, player);
    assert!(self_discard_inputs(&paid, player, Some(source)));
    assert!(!self_discard_inputs(&paid[1..], player, Some(source)));
    assert!(!self_discard_inputs(&paid, player, None));
    assert!(!self_discard_inputs(
        &counter(-1, player),
        player,
        Some(source)
    ));
    let other = Register::new(4, ValueType::Player);
    assert!(!self_discard_inputs(
        &counter(charge, other),
        player,
        Some(source)
    ));
    for amount in [0, 2, i64::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS) + 1] {
        let fixed = [
            validate.clone(),
            constant(amount),
            choose(player, tag),
            Operation::Return,
        ];
        assert_eq!(self_discard_inputs(&fixed, player, None), amount == 2);
    }
    // Half of the cards in the hand: a count that the program computes.
    let size = Register::new(5, ValueType::Int);
    let half = Register::new(6, ValueType::Int);
    let computed = [
        validate.clone(),
        Operation::Query {
            out: size,
            kind: QueryKind::PlayerHandSize,
            inputs: vec![player],
        },
        constant(2),
        Operation::CheckedDivide {
            out: half,
            dividend: size,
            divisor: tag,
            rounding: vizier_rules::IntegerDivisionRounding::Floor,
        },
        choose(player, half),
        Operation::Return,
    ];
    assert!(self_discard_inputs(&computed, player, None));
    let mut unread = computed.to_vec();
    unread.remove(1);
    assert!(!self_discard_inputs(&unread, player, None));
}

#[test]
fn entry_discard_rejects_an_unbound_chooser_or_quantity() {
    use vizier_content_magic::TriggerCapture;
    use vizier_rules::{Operation, Register, ValueType};
    let source = r#"{"oracle_id":"93e1d3a6-e12f-4a0a-be0f-fbf568d89f1a","name":"Bloodhusk Ritualist","layout":"normal","type_line":"Creature — Vampire Shaman","mana_cost":"{2}{B}","power":"2","toughness":"2","keywords":["Multikicker"],"oracle_text":"Multikicker {B} (You may pay an additional {B} any number of times as you cast this spell.)\nWhen this creature enters, target opponent discards a card for each time it was kicked."}"#;
    let pack = crate::CardPack::from_json_lines(source).unwrap();
    let catalog = pack.catalog();
    let ability = catalog
        .abilities
        .iter()
        .find(|ability| {
            ability
                .trigger
                .as_ref()
                .is_some_and(|t| t.captures == [TriggerCapture::TimesKicked])
        })
        .unwrap();
    let original = catalog
        .program(ability.programs.resolution.unwrap())
        .unwrap();
    assert!(entry_payment_discard(ability, original));
    for (index, ty) in [
        (0, ValueType::Player),
        (1, ValueType::Player),
        (2, ValueType::Int),
    ] {
        let mut program = original.clone();
        let Operation::ApplyAction { inputs, .. } = &mut program.operations[1] else {
            unreachable!()
        };
        inputs[index] = Register::new(u16::MAX, ty);
        assert!(!entry_payment_discard(ability, &program));
    }
}
