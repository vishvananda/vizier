use vizier_content_magic::{TriggerCapture, TriggerPlayer};
use vizier_core::{ObjectId, PlayerId};
use vizier_rules::{ActionKind, Operation, Register};

use super::{MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::state::{
    ObjectReference, ObjectRole, StackAbilityKind, StackAbilityState, TargetRef, TypedValue,
};
#[path = "optional_resolution_exile.rs"]
pub(in crate::game) mod exile;
#[path = "optional_resolution_prompt.rs"]
mod prompt;
pub(super) use prompt::is_pending;

pub(super) fn choice(
    engine: &MagicEngine,
    stack_object: ObjectId,
    ability: &StackAbilityState,
) -> Option<(PlayerId, Vec<ObjectId>)> {
    matches!(ability.kind, StackAbilityKind::Triggered { .. }).then_some(())?;
    let instruction = instruction(engine, ability)?;
    let player = optional_player(engine, ability, instruction)?;
    let available = match instruction {
        // An intervening "if" that no longer holds offers no copy (603.4).
        OptionalInstruction::ControllerEffect | OptionalInstruction::ObservedSpellCopy => {
            let trigger = engine
                .pack
                .catalog()
                .ability(ability.definition)?
                .trigger
                .as_ref()?;
            super::trigger_condition::resolution_holds(engine, ability, trigger)
        }
        // A player who can't draw may not choose to draw (rule 121.3).
        OptionalInstruction::Always => !super::skip_replacement::cant_draw(engine, player).ok()?,
        OptionalInstruction::Search
        | OptionalInstruction::ThisTurnDrawnCardsLifeSettlement
        | OptionalInstruction::ChooseColor
        | OptionalInstruction::CombatDamage
        | OptionalInstruction::ObjectCombatDamagePrevention
        | OptionalInstruction::Mana
        | OptionalInstruction::SourceCounters
        | OptionalInstruction::FixedTokens => true,
        OptionalInstruction::LifeGain(_) | OptionalInstruction::DynamicLifeGain => {
            super::life_gain_prohibition::gain_allowed(engine.rules_query(), player).ok()?
        }
        OptionalInstruction::UnblockedAssignmentAndDiscard => {
            matches!(ability.captured.as_slice(),
                [TypedValue::Player(defender), TypedValue::Object(attacker)]
                if engine.player(*defender).is_some()
                    && engine.rules_query().reference_object(attacker).is_some())
        }
        OptionalInstruction::SourceSuccessor(origin) => {
            source_successor_available(engine, ability, origin)?
        }
        OptionalInstruction::CounterMove => super::counter_move::available(engine, ability),
        OptionalInstruction::SourceSacrifice => source_sacrifice_available(engine, ability),
        OptionalInstruction::Counters
        | OptionalInstruction::LegalRecopyTarget
        | OptionalInstruction::ContinuousEffect
        | OptionalInstruction::UntapTargetAndSource => {
            let definition = engine.pack.catalog().ability(ability.definition)?;
            let [target_definition] = definition.targets.as_slice() else {
                return None;
            };
            let mut targets = ability.choices.targets();
            let target = targets.next()?;
            if targets.next().is_some() {
                return None;
            }
            super::query::target_matches(
                engine,
                &target_definition.predicate,
                ability.controller,
                &ability.source,
                Some(&ability.choices.variables),
                target,
            )
        }
        OptionalInstruction::ConditionedMove => {
            let definition = engine.pack.catalog().ability(ability.definition)?;
            let trigger = definition.trigger.as_ref()?;
            super::trigger_condition::resolution_holds(engine, ability, trigger)
                && (trigger.captures != [TriggerCapture::SourceZoneChangeSuccessor]
                    || source_return_available(engine, ability))
        }
    };
    Some((
        player,
        available.then_some(stack_object).into_iter().collect(),
    ))
}

fn optional_player(
    engine: &MagicEngine,
    ability: &StackAbilityState,
    instruction: OptionalInstruction,
) -> Option<PlayerId> {
    if matches!(
        instruction,
        OptionalInstruction::ControllerEffect | OptionalInstruction::FixedTokens
    ) {
        return Some(ability.controller);
    }
    let definition = engine.pack.catalog().ability(ability.definition)?;
    if instruction == OptionalInstruction::Search
        && engine
            .pack
            .catalog()
            .program(ability.program)
            .is_some_and(|program| {
                vizier_content_magic::bound_library_search::announced_player_searches(
                    engine.pack.catalog(),
                    definition,
                    program,
                )
            })
    {
        let Some(&TargetRef::Player(player)) = ability.choices.targets().next() else {
            return None;
        };
        return Some(player);
    }
    if instruction == OptionalInstruction::CombatDamage
        && vizier_content_magic::attached_combat_power_damage_program::observes_attached_attacker(
            definition,
        )
    {
        let [TypedValue::Player(_), TypedValue::Object(attacker)] = ability.captured.as_slice()
        else {
            return None;
        };
        let query = engine.rules_query();
        let mut attacker = attacker.clone();
        query.resume_information_reference(&mut attacker)?;
        return match attacker {
            ObjectReference::Live(attacker) => query.controller(attacker),
            ObjectReference::LastKnown(id) => query.last_known(id)?.characteristics.controller,
        };
    }
    let trigger = definition.trigger.as_ref()?;
    // An opponent's activation leaves the "may" to the controller (603.5).
    if trigger.event == vizier_content_magic::TriggerEventKind::AbilityActivated
        && trigger.controller_scope
            != vizier_content_magic::TriggerControllerScope::OpponentOfSourceController
    {
        ability.captured.iter().find_map(|value| match value {
            TypedValue::Player(player) => Some(*player),
            _ => None,
        })
    } else if trigger.captures == [TriggerCapture::DefendingPlayer] {
        super::triggers::resolution_trigger_player(
            engine.rules_query(),
            ability,
            TriggerPlayer::DefendingPlayer,
        )
    } else {
        Some(ability.controller)
    }
}

/// A declined fixed cost opens a separate optional draw for its controller.
pub(super) fn draw_after_declined_payment(
    engine: &MagicEngine,
    ability: &StackAbilityState,
    definition: &vizier_content_magic::AbilityDefinition,
) -> bool {
    use vizier_content_magic::{ResolutionPaymentCost, ResolutionPaymentOutcome};
    definition
        .resolution_payment
        .as_ref()
        .is_some_and(|payment| {
            matches!(payment.cost, ResolutionPaymentCost::Fixed(_))
                && payment.effect_on == ResolutionPaymentOutcome::Declined
                && payment.preparation_program.is_none()
                && payment.alternate_program.is_none()
        })
        && instruction(engine, ability) == Some(OptionalInstruction::Always)
        && engine
            .pack
            .catalog()
            .program(ability.program)
            .is_some_and(|program| {
                program
                    .required_capabilities
                    .contains(&vizier_rules::Capability::CoreAction(
                        ActionKind::MayDrawCards,
                    ))
            })
}

pub(super) fn current_candidates(
    engine: &MagicEngine,
    stack_object: ObjectId,
) -> Option<Vec<ObjectId>> {
    let ability = engine
        .state
        .objects()
        .get(stack_object)
        .and_then(|object| match &object.role {
            ObjectRole::StackAbility(ability) => Some(ability),
            _ => None,
        })?;
    Some(choice(engine, stack_object, ability)?.1)
}

pub(in crate::game) fn public_combat_damage_choice(
    engine: &MagicEngine,
    object: ObjectId,
) -> Option<(PlayerId, Vec<ObjectId>)> {
    let ObjectRole::StackAbility(ability) = &engine.rules_query().object(object)?.role else {
        return None;
    };
    (instruction(engine, ability)? == OptionalInstruction::CombatDamage)
        .then(|| choice(engine, object, ability))
        .flatten()
}

pub(in crate::game) fn public_token_choice(
    engine: &MagicEngine,
    object: ObjectId,
) -> Option<(PlayerId, Vec<ObjectId>)> {
    let ObjectRole::StackAbility(ability) = &engine.rules_query().object(object)?.role else {
        return None;
    };
    let catalog = engine.pack.catalog();
    let definition = catalog.ability(ability.definition)?;
    let program = catalog.program(ability.program)?;
    vizier_content_magic::optional_token_program::supports(definition, program)
        .then(|| (ability.controller, vec![object]))
}

/// Demonstrate's optional instruction exposes just its own public trigger
/// before either copy is made. Later questions use their own decision owners.
pub(super) fn is_demonstrate(
    ability: &vizier_content_magic::AbilityDefinition,
    program: &vizier_rules::Program,
) -> bool {
    use vizier_content_magic::{AbilityTrait, AbilityZone, TriggerEventKind, TriggerSubject};
    let [spell] = program.parameters.as_slice() else {
        return false;
    };
    ability.traits.contains(&AbilityTrait::OptionalResolution)
        && ability.active_zones.zones == [AbilityZone::Stack]
        && ability.trigger.as_ref().is_some_and(|trigger| {
            trigger.event == TriggerEventKind::SpellCast
                && trigger.subject == TriggerSubject::Source
                && trigger.additional_events.is_empty()
                && trigger.captures.is_empty()
                && trigger.condition_program.is_none()
                && trigger.intervening_condition.is_none()
        })
        && ability.targets.is_empty()
        && ability.mode_choice.is_none()
        && ability.resolution_payment.is_none()
        && ability.resolution_sacrifice.is_none()
        && ability.resolution_object_choice.is_none()
        && ability.resolution_number_choice.is_none()
        && program.kind == vizier_rules::ProgramKind::TriggerResolution
        && program.captures.is_empty()
        && spell.value_type == vizier_rules::ValueType::Object
        && matches!(program.operations.as_slice(), [
            Operation::ApplyAction {
                kind: ActionKind::DemonstrateCopy,
                inputs,
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ] if inputs.as_slice() == [*spell])
}

pub(in crate::game) fn public_spell_copy_choice(
    engine: &MagicEngine,
    object: ObjectId,
) -> Option<(PlayerId, Vec<ObjectId>)> {
    let ObjectRole::StackAbility(ability) = &engine.rules_query().object(object)?.role else {
        return None;
    };
    (instruction(engine, ability)? == OptionalInstruction::ObservedSpellCopy)
        .then(|| (ability.controller, vec![object]))
}

/// This prompt selects only its own public stack occurrence. Drawing and any
/// resulting private information occur after the answer, in the ordinary draw owner.
pub(super) fn public_draw_choice(engine: &MagicEngine, object: ObjectId) -> bool {
    current_candidates(engine, object).is_some()
        && engine
            .rules_query()
            .object(object)
            .is_some_and(|row| match &row.role {
                ObjectRole::StackAbility(ability) => engine
                    .pack
                    .catalog()
                    .program(ability.program)
                    .and_then(vizier_content_magic::optional_draw_program::count)
                    .is_some(),
                ObjectRole::ZoneCard
                | ObjectRole::Permanent(_)
                | ObjectRole::Spell(_)
                | ObjectRole::InherentAbility(_)
                | ObjectRole::Emblem { .. } => false,
            })
}

pub(super) fn prompt(engine: &MagicEngine, stack_object: ObjectId) -> Option<&'static str> {
    let ability = engine
        .state
        .objects()
        .get(stack_object)
        .and_then(|object| match &object.role {
            ObjectRole::StackAbility(ability) => Some(ability),
            _ => None,
        })?;
    match instruction(engine, ability)? {
        OptionalInstruction::Always => Some("Draw a card?"),
        OptionalInstruction::Search => Some("Search your library?"),
        OptionalInstruction::ThisTurnDrawnCardsLifeSettlement => Some("Draw two additional cards?"),
        OptionalInstruction::LifeGain(amount) => {
            if amount == 1 {
                Some("Gain 1 life?")
            } else {
                Some("Gain life?")
            }
        }
        OptionalInstruction::DynamicLifeGain => Some("Gain life?"),
        OptionalInstruction::ChooseColor => Some("Choose a color?"),
        OptionalInstruction::LegalRecopyTarget => Some("Become a copy of the target creature?"),
        OptionalInstruction::ContinuousEffect | OptionalInstruction::ControllerEffect => {
            Some("Apply this effect?")
        }
        OptionalInstruction::ConditionedMove | OptionalInstruction::SourceSuccessor(_) => {
            Some("Move this object?")
        }
        OptionalInstruction::ObjectCombatDamagePrevention
        | OptionalInstruction::UnblockedAssignmentAndDiscard => {
            Some("Have it assign no combat damage this turn?")
        }
        OptionalInstruction::CombatDamage => Some("Have this creature deal damage to the target?"),
        OptionalInstruction::UntapTargetAndSource => {
            Some("Untap the target creature and this creature?")
        }
        OptionalInstruction::SourceSacrifice => Some("Sacrifice this land?"),
        OptionalInstruction::Mana => Some("Add mana?"),
        OptionalInstruction::CounterMove => {
            Some("Move a +1/+1 counter onto the entering creature?")
        }
        OptionalInstruction::Counters => Some("Put counters on the target?"),
        OptionalInstruction::SourceCounters => Some("Put counters on this permanent?"),
        OptionalInstruction::FixedTokens => Some("Create the tokens?"),
        OptionalInstruction::ObservedSpellCopy => Some("Copy the spell?"),
    }
}

pub(super) fn finish(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    chosen: Option<ObjectId>,
    continued: &super::in_flight::InFlightAction,
) -> MagicOutcome {
    engine.resolve_stack_ability_optional_outcome(
        meta,
        stack_object,
        chosen == Some(stack_object),
        Some(continued),
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OptionalInstruction {
    /// The controller chooses whether the entire triggered effect happens.
    ControllerEffect,
    Search,
    Always,
    ThisTurnDrawnCardsLifeSettlement,
    LifeGain(i64),
    DynamicLifeGain,
    UnblockedAssignmentAndDiscard,
    ChooseColor,
    LegalRecopyTarget,
    ContinuousEffect,
    ConditionedMove,
    SourceSuccessor(vizier_rules::RegionKind),
    ObjectCombatDamagePrevention,
    CombatDamage,
    UntapTargetAndSource,
    SourceSacrifice,
    Mana,
    CounterMove,
    Counters,
    SourceCounters,
    FixedTokens,
    ObservedSpellCopy,
}

fn instruction(engine: &MagicEngine, ability: &StackAbilityState) -> Option<OptionalInstruction> {
    let program = engine.pack.catalog().program(ability.program)?;
    if let Some((origin, _)) = vizier_content_magic::source_successor_program::decode(program) {
        return Some(OptionalInstruction::SourceSuccessor(origin));
    }
    let definition = engine.pack.catalog().ability(ability.definition);
    if definition.is_some_and(|definition| {
        vizier_content_magic::optional_token_program::supports(definition, program)
    }) {
        return Some(OptionalInstruction::FixedTokens);
    }
    if definition.is_some_and(|definition| {
        vizier_content_magic::casualty::is_optional_observed_copy(definition, program)
            || is_demonstrate(definition, program)
    }) {
        return Some(OptionalInstruction::ObservedSpellCopy);
    }
    // Only a declared optional ability turns an unconditional effect action
    // into a decision; every other consumer of that action stays mandatory.
    let optional = definition.is_some_and(|definition| {
        definition
            .traits
            .contains(&vizier_content_magic::AbilityTrait::OptionalResolution)
    });
    if optional
        && (program
            .required_capabilities
            .contains(&vizier_rules::Capability::CoreAction(
                ActionKind::SearchRegion,
            ))
            || definition.is_some_and(super::resolution_object_choice::selects_from_library)
            || definition.is_some_and(|definition| {
                vizier_content_magic::bound_library_search::supports_optional(
                    engine.pack.catalog(),
                    definition,
                    program,
                )
            }))
    {
        return Some(OptionalInstruction::Search);
    }
    if optional
        && program
            .required_capabilities
            .contains(&vizier_rules::Capability::CoreAction(
                ActionKind::TargetHandDiscardByChooser,
            ))
        && program.operations.iter().any(|operation| {
            matches!(
                operation,
                Operation::ProposeEvent {
                    kind: vizier_rules::ProposalKind::Draw,
                    ..
                }
            )
        })
    {
        return Some(OptionalInstruction::Always);
    }
    if optional && vizier_content_magic::attached_source_return::is_program(program, true) {
        return Some(OptionalInstruction::ConditionedMove);
    }
    if optional && vizier_content_magic::decode_counter_move(program).is_some() {
        return Some(OptionalInstruction::CounterMove);
    }
    if optional
        && vizier_content_magic::source_counter_transfer::source_placement(program).is_some()
    {
        return Some(OptionalInstruction::SourceCounters);
    }
    if optional && vizier_content_magic::source_counter_transfer::is_placement(program) {
        return Some(OptionalInstruction::Counters);
    }
    if optional && is_target_and_source_untap(program) {
        return Some(OptionalInstruction::UntapTargetAndSource);
    }
    if optional && is_optional_mana_program(program) {
        return Some(OptionalInstruction::Mana);
    }
    if optional
        && program.operations.iter().any(|operation| {
            matches!(
                operation,
                Operation::Choose {
                    kind: vizier_rules::DecisionKind::Color,
                    maximum: 1,
                    ..
                }
            )
        })
        && program.operations.iter().any(|operation| {
            matches!(
                operation,
                Operation::ApplyAction {
                    kind: ActionKind::CreateContinuousEffect,
                    ..
                }
            )
        })
    {
        return Some(OptionalInstruction::ChooseColor);
    }
    if optional && vizier_content_magic::unblocked_assignment_and_discard::is_program(program) {
        return Some(OptionalInstruction::UnblockedAssignmentAndDiscard);
    }
    if optional
        && (vizier_content_magic::attached_combat_power_damage_program::decode(program).is_some()
            || vizier_content_magic::attached_combat_power_damage_program::decode_source_combat_prevention(program).is_some())
    {
        return Some(OptionalInstruction::CombatDamage);
    }
    // Rule 603.5. Announced targets have passed their legality check
    // before this prompt. The controller can decline the entire effect
    // without running its program. Staged actions use their own owners.
    if optional
        && program.kind == vizier_rules::ProgramKind::TriggerResolution
        && (!program
            .required_capabilities
            .contains(&vizier_rules::Capability::PlayerDecision)
            || (definition.is_some_and(|ability| ability.targets.is_empty())
                && vizier_content_magic::controller_draw_discard::is_program(program)))
        && definition.is_some_and(|ability| {
            ability.resolution_payment.is_none()
                && ability.resolution_object_choice.is_none()
                && ability.resolution_sacrifice.is_none()
                && ability.resolution_number_choice.is_none()
                && ability.mode_choice.is_none()
        })
    {
        return Some(OptionalInstruction::ControllerEffect);
    }
    let mut calls = program
        .operations
        .iter()
        .filter_map(|operation| match operation {
            Operation::ApplyAction {
                kind: ActionKind::MayDrawCards,
                inputs,
                ..
            } => Some(OptionalCall::Draw(inputs.as_slice())),
            Operation::ApplyAction {
                kind: ActionKind::ThisTurnDrawnCardsLifeSettlement,
                inputs,
                ..
            } => Some(OptionalCall::ThisTurnDrawnCardsLifeSettlement(
                inputs.as_slice(),
            )),
            Operation::ApplyAction {
                kind: ActionKind::OptionalLifeGain,
                inputs,
                ..
            } => Some(OptionalCall::LifeGain(inputs.as_slice())),
            Operation::ApplyAction {
                kind: ActionKind::MayBecomeCopyOfTarget,
                inputs,
                ..
            } => Some(OptionalCall::Recopy(inputs.as_slice())),
            Operation::ApplyAction {
                kind: ActionKind::MayMoveObject,
                inputs,
                ..
            } => Some(OptionalCall::MoveObject(inputs.as_slice())),
            Operation::ApplyAction {
                kind: ActionKind::MayCreateObjectCombatDamagePrevention,
                inputs,
                ..
            } => Some(OptionalCall::ObjectCombatDamagePrevention(
                inputs.as_slice(),
            )),
            Operation::ApplyAction {
                kind: ActionKind::ManageLinkedExile,
                inputs,
                ..
            } => Some(OptionalCall::SourceSacrifice(inputs.as_slice())),
            Operation::ApplyAction {
                kind: ActionKind::CreateContinuousEffect,
                inputs,
                ..
            } if optional => Some(OptionalCall::ContinuousEffect(inputs.as_slice())),
            _ => None,
        });
    let call = calls.next()?;
    if calls.next().is_some() {
        return None;
    }
    match call {
        OptionalCall::Draw([_, _]) => Some(OptionalInstruction::Always),
        OptionalCall::ThisTurnDrawnCardsLifeSettlement([_, _, _, _]) => {
            Some(OptionalInstruction::ThisTurnDrawnCardsLifeSettlement)
        }
        OptionalCall::LifeGain([_, amount]) => Some(life_gain_instruction(program, *amount)),
        OptionalCall::Recopy([_, _, _]) => Some(OptionalInstruction::LegalRecopyTarget),
        OptionalCall::ContinuousEffect([_, _]) => Some(OptionalInstruction::ContinuousEffect),
        OptionalCall::MoveObject([_, _, _, _]) => Some(OptionalInstruction::ConditionedMove),
        OptionalCall::ObjectCombatDamagePrevention([_]) => {
            Some(OptionalInstruction::ObjectCombatDamagePrevention)
        }
        OptionalCall::SourceSacrifice([_, mode])
            if vizier_rules::LinkedExileProcedureKind::from_operand(
                super::evaluator::constant_int(program, *mode)?,
            ) == Some(vizier_rules::LinkedExileProcedureKind::SacrificeSourceAndReturn) =>
        {
            Some(OptionalInstruction::SourceSacrifice)
        }
        _ => None,
    }
}

fn life_gain_instruction(program: &vizier_rules::Program, amount: Register) -> OptionalInstruction {
    super::evaluator::constant_int(program, amount).map_or(
        OptionalInstruction::DynamicLifeGain,
        OptionalInstruction::LifeGain,
    )
}

fn is_optional_mana_program(program: &vizier_rules::Program) -> bool {
    program.operations.iter().any(|operation| {
        let Operation::If {
            then_operations,
            else_operations,
            ..
        } = operation
        else {
            return false;
        };
        [then_operations, else_operations]
            .into_iter()
            .all(|branch| {
                branch
                    .iter()
                    .filter(|operation| {
                        matches!(
                            operation,
                            Operation::ApplyAction {
                                kind: ActionKind::AddResource,
                                ..
                            }
                        )
                    })
                    .count()
                    == 1
            })
    })
}

enum OptionalCall<'a> {
    Draw(&'a [Register]),
    ThisTurnDrawnCardsLifeSettlement(&'a [Register]),
    LifeGain(&'a [Register]),
    Recopy(&'a [Register]),
    ContinuousEffect(&'a [Register]),
    MoveObject(&'a [Register]),
    ObjectCombatDamagePrevention(&'a [Register]),
    SourceSacrifice(&'a [Register]),
}

fn source_sacrifice_available(engine: &MagicEngine, ability: &StackAbilityState) -> bool {
    let crate::state::ObjectReference::Live(source) = ability.source else {
        return false;
    };
    engine
        .state
        .objects()
        .get(source)
        .is_some_and(|object| matches!(object.role, ObjectRole::Permanent(_)))
        && engine.rules_query().controller(source) == Some(ability.controller)
}

fn is_target_and_source_untap(program: &vizier_rules::Program) -> bool {
    let [player, target, source] = program.parameters.as_slice() else {
        return false;
    };
    let [
        Operation::ValidateTarget {
            target: validated_target,
            target_spec: 1,
        },
        Operation::AsTarget {
            out: source_target,
            input: converted_source,
        },
        Operation::ConstBool {
            out: untapped,
            value: false,
        },
        Operation::ApplyAction {
            kind: ActionKind::SetObjectTapped,
            inputs: target_inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::ApplyAction {
            kind: ActionKind::SetObjectTapped,
            inputs: source_inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return false;
    };
    program.kind == vizier_rules::ProgramKind::TriggerResolution
        && player.value_type == vizier_rules::ValueType::Player
        && target.value_type == vizier_rules::ValueType::Target
        && source.value_type == vizier_rules::ValueType::Object
        && source_target.value_type == vizier_rules::ValueType::Target
        && validated_target == target
        && converted_source == source
        && target_inputs.as_slice() == [*target, *untapped]
        && source_inputs.as_slice() == [*source_target, *untapped]
}

#[cfg(test)]
#[path = "optional_resolution_modular_tests.rs"]
pub(in crate::game) mod modular_tests;

fn source_successor_available(
    engine: &MagicEngine,
    ability: &StackAbilityState,
    origin: vizier_rules::RegionKind,
) -> Option<bool> {
    use super::evaluator::{RuntimeLookup, RuntimeQueries};
    let query = engine.rules_query();
    let reference = query.information_reference(&ability.source)?;
    let current = match query.immediate_successor(&reference) {
        RuntimeLookup::Present(crate::state::ObjectReference::Live(current)) => current,
        RuntimeLookup::Present(crate::state::ObjectReference::LastKnown(_))
        | RuntimeLookup::Absent => return Some(false),
        RuntimeLookup::Unavailable => return None,
    };
    Some(query.object(current)?.location == query.region(origin, Some(ability.controller))?)
}

fn source_return_available(engine: &MagicEngine, ability: &StackAbilityState) -> bool {
    let [TypedValue::Object(ObjectReference::Live(object))] = ability.captured.as_slice() else {
        return false;
    };
    let query = engine.rules_query();
    query.object(*object).is_some_and(|object| {
        object.location
            == query.location(crate::state::ZoneKind::Graveyard, Some(ability.controller))
    })
}
