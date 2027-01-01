//! Scoped inputs and evaluation for a resolving stack ability.

use crate::game::evaluator::EvaluationContinuationExt as _;
use vizier_content_magic::attached_entry_power_damage_program;
use vizier_content_magic::{AbilityDefinition, AbilityLinkRole, ProgramId};
use vizier_rules::ValueType;

use crate::game::EngineFault;
use crate::game::evaluator::sequence::{Chunk, Mode, Stop};
use crate::game::evaluator::{ProgramEffect, RuntimeValue, evaluate_verified};
use crate::game::query::{AbilityTargetQueries, RulesQuery};
use crate::game::resolution_evaluation::settled::SettledTargets;
use crate::game::resolve::{GroupReads, group_input, has_input};
use crate::game::trigger_event_values;
use crate::state::{
    ObjectReference, ObjectRole, StackAbilityKind, StackAbilityState, StackChoices, TargetRef,
    TypedValue,
};

/// Whether a modal ability has no chosen mode, so that no program of it is the
/// one that resolves. [`selected_resolution_program`] then names the program of
/// the ability itself, which can be the program of one mode. A reader that
/// shows cards for a program must not use it (rules 400.2 and 603.3c).
pub(in crate::game) fn awaits_modes(
    definition: &AbilityDefinition,
    choices: &StackChoices,
) -> bool {
    definition.mode_choice.is_some() && choices.modes.is_empty()
}

/// The program of a modal trigger is selected by its announced mode, while
/// the stack record retains the trigger's base program for an unannounced
/// ability. Mode choices are themselves authoritative stack state, so this
/// remains stable across replay without duplicating the selected program.
pub(in crate::game) fn selected_resolution_program(
    definition: &AbilityDefinition,
    ability: &StackAbilityState,
    choices: &StackChoices,
) -> ProgramId {
    let announced_choices = if choices.modes.is_empty() {
        &ability.choices
    } else {
        choices
    };
    announced_choices
        .modes
        .first()
        .and_then(|selected| {
            definition.mode_choice.as_ref().and_then(|choice| {
                choice
                    .modes
                    .iter()
                    .find(|mode| mode.ordinal == selected.0)
                    .map(|mode| mode.program)
            })
        })
        .unwrap_or(ability.program)
}

pub(in crate::game) fn new_stack_evaluation(
    engine: RulesQuery<'_>,
    ability: &StackAbilityState,
) -> Result<crate::state::ProgramEvaluation, EngineFault> {
    new_stack_evaluation_with_choices(engine, ability, &ability.choices)
}

pub(in crate::game) fn new_stack_evaluation_with_choices(
    engine: RulesQuery<'_>,
    ability: &StackAbilityState,
    choices: &StackChoices,
) -> Result<crate::state::ProgramEvaluation, EngineFault> {
    let definition = engine
        .pack
        .catalog()
        .ability(ability.definition)
        .ok_or(EngineFault::AbilityDefinition)?;
    let program_id = selected_resolution_program(definition, ability, choices);
    let (program, report) = engine
        .pack
        .verified_program(program_id)
        .ok_or(EngineFault::AbilityProgram)?;
    let parameters = stack_parameters(engine, program, definition, ability, choices, None)
        .ok_or(EngineFault::ProgramEvaluation)?;
    Ok(crate::state::ProgramEvaluation {
        caller: None,
        splice_ordinal: None,
        mode_ordinal: None,
        completed_mode_credit: 0,
        clash_replenished_work: 0,
        completed_vote: None,
        entry_copy_answers: Vec::new(),
        awaits_discard_placement: false,
        program: program_id,
        continuation: crate::state::EvaluationContinuation::new(
            program,
            parameters,
            report.register_count,
            report.worst_case_work,
        )
        .map_err(|_| EngineFault::ProgramEvaluation)?,
        requests: std::collections::VecDeque::new(),
    })
}

pub(in crate::game) fn resume_stack_evaluation(
    engine: RulesQuery<'_>,
    ability: &StackAbilityState,
    evaluation: &mut crate::state::ProgramEvaluation,
    work: u64,
    settled: Option<SettledTargets<'_>>,
) -> Result<crate::game::evaluator::sequence::Chunk, EngineFault> {
    let definition = engine
        .pack
        .catalog()
        .ability(ability.definition)
        .ok_or(EngineFault::AbilityDefinition)?;
    let (program, report) = engine
        .pack
        .verified_program(evaluation.program)
        .ok_or(EngineFault::AbilityProgram)?;
    if evaluation.program != selected_resolution_program(definition, ability, &ability.choices) {
        return Err(EngineFault::AbilityProgram);
    }
    let mode = if super::super::schedule::returned_object_watcher(
        engine.pack.catalog(),
        definition,
        program,
    )
    .is_some()
    {
        // Plan the move with its watcher so the watcher can capture the
        // successful battlefield arrival.
        if work < report.worst_case_work {
            return Ok(Chunk {
                effects: Vec::new(),
                complete: false,
                fizzled: false,
                stop: Stop::Work {
                    required: report.worst_case_work,
                },
            });
        }
        Mode::Drain
    } else {
        Mode::SliceUntilEffect { work }
    };
    let targets =
        selected_mode_targets(definition, &ability.choices).unwrap_or(&definition.targets);
    let mut chunk = evaluation
        .continuation
        .resume(
            &AbilityTargetQueries {
                observation: crate::game::query::TargetObservation::for_ability(
                    definition,
                    &ability.captured,
                    engine,
                ),
                query: engine.of_activation_paid_by(&ability.payment),
                ability: definition.id,
                groups: targets,
                choices: &ability.choices,
                source_controller: ability.controller,
                source: ability.source.clone(),
                variables: Some(&ability.choices.variables),
                settled,
            },
            engine.pack.ruleset(),
            program,
            mode,
        )
        .map_err(|_| EngineFault::ProgramEvaluation)?;
    crate::game::text_words::stack_program_effects(engine, ability, definition, &mut chunk.effects);
    Ok(chunk)
}

#[path = "triggers_meld_inputs.rs"]
pub(super) mod meld_inputs;

use super::targets::selected_mode_targets;

pub(in crate::game) fn conditional_stack_effects<'a>(
    engine: impl Into<RulesQuery<'a>>,
    ability: &StackAbilityState,
    definition: &AbilityDefinition,
    applies: bool,
    program_override: Option<vizier_content_magic::ProgramId>,
    payment_choices: &StackChoices,
) -> Result<Vec<ProgramEffect>, EngineFault> {
    let engine = engine.into();
    let applies = applies && resolution_condition_holds(engine, ability, definition)?;
    stack_effects(
        engine,
        ability,
        definition,
        applies,
        program_override,
        payment_choices,
    )
}

pub(in crate::game) fn resolution_condition_holds(
    engine: RulesQuery<'_>,
    ability: &StackAbilityState,
    definition: &AbilityDefinition,
) -> Result<bool, EngineFault> {
    if matches!(
        ability.kind,
        StackAbilityKind::Triggered { .. } | StackAbilityKind::ReflexiveTriggered { .. }
    ) {
        // An event body has no trigger condition to check again.
        if definition.programs.event_body == Some(ability.program) {
            return Ok(true);
        }
        let trigger = definition
            .trigger
            .as_ref()
            .ok_or(EngineFault::ZoneTriggerMissingMetadata)?;
        if !crate::game::trigger_condition::resolution_holds(engine, ability, trigger) {
            return Ok(false);
        }
        // Cumulative upkeep checks that its source is on the battlefield at
        // resolution (CR 702.24a). Printed counter-based payments can still
        // consult last known information after their source leaves.
        if engine
            .pack
            .catalog()
            .registries
            .mechanics
            .get(definition.mechanic)
            .is_some_and(|mechanic| {
                matches!(
                    mechanic.external_id.as_str(),
                    "upkeep.cumulative_payment"
                        | "upkeep.cumulative_life_payment"
                        | "upkeep.cumulative_sacrifice_land_payment"
                )
            })
            && !matches!(&ability.source, ObjectReference::Live(source)
                if engine.object(*source).is_some_and(|row|
                    matches!(&row.role, ObjectRole::Permanent(permanent) if !permanent.phased_out)))
        {
            return Ok(false);
        }
    }
    Ok(true)
}

pub(in crate::game) fn stack_effects(
    engine: RulesQuery<'_>,
    ability: &StackAbilityState,
    definition: &AbilityDefinition,
    applies: bool,
    program_override: Option<vizier_content_magic::ProgramId>,
    payment_choices: &StackChoices,
) -> Result<Vec<ProgramEffect>, EngineFault> {
    if !applies
        || (ability.captured.is_empty()
            && (vizier_content_magic::discarded_card_exile::is_ability(
                engine.pack.catalog(),
                definition,
            ) || vizier_content_magic::scheduled_exile_return::is_payload(
                engine.pack.catalog(),
                definition,
            )))
    {
        return Ok(Vec::new());
    }
    let program_id = program_override
        .unwrap_or_else(|| selected_resolution_program(definition, ability, payment_choices));
    let (program, verification) = engine
        .pack
        .verified_program(program_id)
        .ok_or(EngineFault::AbilityProgram)?;
    let parameters =
        match stack_parameters(engine, program, definition, ability, payment_choices, None) {
            Some(parameters) => parameters,
            // An ability on the stack exists independently of its source and
            // resolves for as much as it can. An Aura's ability whose attached
            // object can no longer be determined has nothing to act on: the
            // object it was attached to left the battlefield, which ended the
            // attachment before the Aura's own last known information was
            // recorded. That is a resolution that does nothing, not a malformed
            // program. Rules invariants the parameters also check, an unknown
            // controller among them, still fault.
            None if resolves_without_attachment(engine, definition, ability) => {
                return Ok(Vec::new());
            }
            None => return Err(EngineFault::ProgramEvaluation),
        };
    let mut effects = evaluate_stack_program(
        engine,
        ability,
        definition,
        program,
        verification,
        parameters,
    )
    .map_err(|_| EngineFault::ProgramEvaluation)?;
    crate::game::text_words::stack_program_effects(engine, ability, definition, &mut effects);
    Ok(effects)
}

pub(in crate::game) fn evaluate_stack_program(
    engine: RulesQuery<'_>,
    ability: &StackAbilityState,
    definition: &AbilityDefinition,
    program: &vizier_rules::Program,
    verification: vizier_rules::VerificationReport,
    parameters: Vec<RuntimeValue>,
) -> Result<Vec<ProgramEffect>, crate::game::evaluator::EvaluationError> {
    let targets =
        selected_mode_targets(definition, &ability.choices).unwrap_or(&definition.targets);
    evaluate_verified(
        &AbilityTargetQueries {
            observation: crate::game::query::TargetObservation::for_ability(
                definition,
                &ability.captured,
                engine,
            ),
            query: engine.of_activation_paid_by(&ability.payment),
            ability: definition.id,
            groups: targets,
            choices: &ability.choices,
            source_controller: ability.controller,
            source: ability.source.clone(),
            variables: Some(&ability.choices.variables),
            settled: None,
        },
        engine.pack.ruleset(),
        program,
        verification,
        parameters,
    )
}

/// Whether this ability needs an attached object it cannot find.
///
/// Only the attachment is allowed to be missing. The controller must still
/// be a real player, so a genuine state invariant keeps faulting.
pub(in crate::game) fn resolves_without_attachment(
    engine: RulesQuery<'_>,
    definition: &AbilityDefinition,
    ability: &StackAbilityState,
) -> bool {
    // These observers carry the relevant incarnation in their event payload.
    if definition.trigger.as_ref().is_some_and(|trigger| {
        trigger.captures.iter().any(|capture| {
            matches!(
                capture,
                vizier_content_magic::TriggerCapture::ZoneChangeSuccessor
                    | vizier_content_magic::TriggerCapture::StepAttachedObject
            )
        })
    }) {
        return false;
    }
    // An attack observer of the attached object keeps the attacker in its
    // capture, so the rest of its effect happens after the attacker left
    // (rules 508.5 and 608.2h).
    if definition.trigger.as_ref().is_some_and(|trigger| {
        trigger.subject == vizier_content_magic::TriggerSubject::AttachedObject
            && trigger.event == vizier_content_magic::TriggerEventKind::AttackersDeclared
    }) {
        return false;
    }
    // Player-attachment observers retain the event's player in their capture.
    // Their resolution does not need an attached object, including after the
    // observing Aura has departed or changed attachments.
    if definition.trigger.as_ref().is_some_and(|trigger| {
        matches!(
            trigger.subject,
            vizier_content_magic::TriggerSubject::AttacksAttachedPlayer
                | vizier_content_magic::TriggerSubject::AttacksAttachedOrSourcePlayer
                | vizier_content_magic::TriggerSubject::PlayerAttacksSourceController
        )
    }) {
        return false;
    }
    !vizier_content_magic::aura_reincarnation::valid_capture(definition, engine.pack.catalog())
        && definition
            .traits
            .contains(&vizier_content_magic::AbilityTrait::UsesAttachedObject)
        && engine.player(ability.controller).is_some()
        && crate::game::query::attached_object_for_reference(engine, &ability.source).is_none()
        // Player Auras have no attached object. Their player relation is
        // nevertheless a valid attachment, including in last-known information.
        && !matches!(
            crate::game::player_relations::object_player(
                engine,
                vizier_rules::QueryKind::AttachedPlayer,
                &ability.source,
            ),
            crate::game::evaluator::RuntimeLookup::Present(_)
        )
}

pub(in crate::game) fn stack_parameters(
    engine: RulesQuery<'_>,
    program: &vizier_rules::Program,
    definition: &AbilityDefinition,
    ability: &StackAbilityState,
    payment_choices: &StackChoices,
    random_outcome: Option<bool>,
) -> Option<Vec<RuntimeValue>> {
    engine.reference_object(&ability.source)?;
    engine.player(ability.controller)?;
    match ability.kind {
        StackAbilityKind::Activated => activated_parameters(
            engine,
            program,
            definition,
            ability,
            payment_choices,
            random_outcome,
        ),
        StackAbilityKind::Triggered { .. }
            if vizier_content_magic::damage_history_return::is_return_program(program) =>
        {
            // The damage receipts retain the source's incarnation while it phases out.
            Some(vec![
                RuntimeValue::Ability(definition.id),
                RuntimeValue::Object(ability.source.clone()),
            ])
        }
        StackAbilityKind::Triggered { .. } | StackAbilityKind::ReflexiveTriggered { .. } => {
            triggered_parameters(
                engine,
                program,
                definition,
                ability,
                payment_choices,
                random_outcome,
            )
        }
    }
}

fn triggered_parameters(
    engine: RulesQuery<'_>,
    program: &vizier_rules::Program,
    definition: &AbilityDefinition,
    ability: &StackAbilityState,
    payment_choices: &StackChoices,
    random_outcome: Option<bool>,
) -> Option<Vec<RuntimeValue>> {
    // The color words of the ability are no capture of its program.
    let (captured, _) = crate::game::activation_announcement::split_color_words(
        engine.pack.catalog(),
        definition,
        &ability.captured,
    );
    // The grantor follows the values of the event, and only the parameter
    // that the program states reads it.
    let granting = vizier_content_magic::granting_object::parameter(program);
    let (captured, grantor) = match (granting, captured.split_last()) {
        (None, _) => (captured, None),
        (Some(_), Some((TypedValue::Object(grantor), rest))) => (rest, Some(grantor)),
        (Some(_), _) => return None,
    };
    // The participant identifies the graveyard of this event. They are
    // neither a member nor the controller of a copy of this ability.
    let captured = if definition
        .trigger
        .as_deref()
        .is_some_and(vizier_content_magic::event_members::manifest_dread)
    {
        let [TypedValue::Player(_), members @ ..] = captured else {
            return None;
        };
        members
    } else {
        captured
    };
    // An event body of a prevention reads its target from the record.
    let mut targets = ability
        .choices
        .targets()
        .cloned()
        .chain(super::super::event_body::target(
            engine,
            definition,
            program,
            &ability.captured,
        ));
    let mut players = captured
        .iter()
        .filter_map(|value| match value {
            TypedValue::Player(player) => Some(*player),
            _ => None,
        })
        .skip(trigger_event_values::unnamed_players(
            engine.pack.catalog(),
            definition,
            program,
        ));
    // Player-set members never supply a scalar player input ("you").
    let vote = super::super::finished_vote::observes(definition);
    // The members of a grouped event are one set, never "it".
    let keeps_members = super::super::event_members::keeps(definition);
    let mut objects = captured
        .iter()
        .filter(|_| !keeps_members)
        .filter_map(|value| match value {
            TypedValue::Object(object) => Some(object.clone()),
            _ => None,
        });
    let mut definitions = definition.token_definitions.iter().copied();
    // A chosen amount of life is the only number of its program.
    let chosen_life = definition
        .resolution_payment
        .as_ref()
        .is_some_and(|payment| {
            matches!(
                payment.cost,
                vizier_content_magic::ResolutionPaymentCost::AnyLife { .. }
            )
        });
    let mut integers = captured
        .iter()
        .filter_map(|value| match value {
            TypedValue::Integer(value)
                if definition.resolution_number_choice.is_none() && !chosen_life =>
            {
                Some(value)
            }
            _ => None,
        })
        .chain(payment_choices.variables.values());
    let uses_attached = definition
        .traits
        .contains(&vizier_content_magic::AbilityTrait::UsesAttachedObject);
    let observed_attachment = definition.trigger.as_ref().is_some_and(|trigger| {
        trigger.captures == [vizier_content_magic::TriggerCapture::StepAttachedObject]
    });
    let attached = if observed_attachment {
        let [TypedValue::Player(_), TypedValue::Object(reference)] = captured else {
            return None;
        };
        Some(engine.reference_object(reference)?.id)
    } else if definition.trigger.as_ref().is_some_and(|trigger| {
        trigger.subject == vizier_content_magic::TriggerSubject::DamageRecipientAttachedObject
    }) {
        crate::game::trigger_reference::damaged_attachment(engine, definition, ability)
    } else {
        uses_attached
            .then(|| crate::game::query::attached_object_for_reference(engine, &ability.source))
            .flatten()
    };
    if vizier_content_magic::combat_destruction_followup::is_destruction(program) {
        // The first captured object binds the destruction target below.
        // The object parameter receives the remaining, original combatant.
        objects.next()?;
    }
    let linked_target = if definition
        .link
        .is_some_and(|link| link.role == AbilityLinkRole::Pair)
        || vizier_content_magic::combat_destruction_followup::is_reward(
            engine.pack.catalog(),
            definition,
        ) {
        match captured.iter().find_map(|value| match value {
            TypedValue::Object(reference) => Some(reference),
            _ => None,
        }) {
            Some(reference) => Some(RuntimeValue::Target(TargetRef::Object(
                engine.reference_object(reference)?.id,
            ))),
            None => None,
        }
    } else {
        None
    };
    let captured_player_target = definition
        .trigger
        .as_ref()
        .is_some_and(|trigger| {
            // Only the player Aura reads the attacker as a target.
            trigger.subject == vizier_content_magic::TriggerSubject::PlayerAttacksSourceController
        })
        .then(|| {
            captured.iter().find_map(|value| match value {
                TypedValue::Player(player) => Some(TargetRef::Player(*player)),
                TypedValue::Bool(_)
                | TypedValue::Integer(_)
                | TypedValue::Object(_)
                | TypedValue::Component(_)
                | TypedValue::AbilityDefinition(_)
                | TypedValue::BasicLandType(_)
                | TypedValue::CardDefinition(_)
                | TypedValue::CardName(_)
                | TypedValue::CreatureType(_)
                | TypedValue::CardType(_)
                | TypedValue::Color(_)
                | TypedValue::KeywordAbility(_)
                | TypedValue::Rule(_) => None,
            })
        })
        .flatten();
    let captured_object_set =
        super::super::schedule::registered_turn::is_ability(engine.pack.catalog(), definition.id)
            || vizier_content_magic::delayed_arrivals::producer(engine.pack.catalog(), definition)
                .is_some()
            || super::super::trigger_capture_schema::created_tokens::payload(program)
            || *program == vizier_content_magic::captured_exile_set_return_to_battlefield_program()
            || *program == vizier_content_magic::damage_history_return::sacrifice_program()
            || vizier_content_magic::aura_reanimation::return_for_sacrifice(
                engine.pack.catalog(),
                definition.id,
            )
            .is_some()
            || vizier_content_magic::destroys_nonattackers_from_observed_group(
                engine.pack.catalog(),
                definition,
            )
            || vizier_content_magic::captured_set_sacrifice::is_ability(
                engine.pack.catalog(),
                definition,
            );
    let controller_parameter = crate::game::trigger_controller_binding::parameter(program);
    let source_object_parameter = source_object_parameter(program, || {
        crate::game::trigger_capture_schema::registered_object(
            definition,
            engine.pack.catalog(),
            captured,
        )
    });
    let copy_attachment =
        vizier_content_magic::artifact_name_group_program::minimum(program).is_some();
    // An exploit trigger stores the exploited creature. One payoff reads it;
    // the object input of every other payoff is its source (CR 702.110b).
    let exploit_source = definition.trigger.as_ref().is_some_and(|trigger| {
        trigger.zone_change_reason
            == vizier_content_magic::ZoneChangeReasonFilter::ExploitedBySource
            && trigger.captures.is_empty()
    }) && *program != vizier_content_magic::exploit::return_smaller_program();
    let mut own = GroupReads::new(program, definition, &ability.choices);
    program
        .parameters
        .iter()
        .map(|parameter| match parameter.value_type {
            ValueType::Player if conditional_exile_binding(program, *parameter) == Some(ConditionalExileBinding::Controller) => {
                Some(RuntimeValue::Player(ability.controller))
            }
            ValueType::Object if conditional_exile_binding(program, *parameter) == Some(ConditionalExileBinding::Source) => {
                let mut source = ability.source.clone();
                engine.resume_information_reference(&mut source)?;
                Some(RuntimeValue::Object(source))
            }
            ValueType::Player | ValueType::Object | ValueType::Int
                if trigger_event_values::by_role(program, *parameter, captured) =>
            {
                trigger_event_values::value(engine, program, ability, *parameter)
            }
            ValueType::Player | ValueType::Target
                if let Some(target) = own.next(*parameter)
                    && has_input(parameter.value_type, target.as_ref()) =>
            {
                // The flat order still moves past this target.
                targets.next();
                group_input(parameter.value_type, target, ability.controller)
            }
            ValueType::Player => {
                let player = if super::super::trigger_parameter_role::is_validated_target(
                    program, *parameter,
                ) {
                    match targets.next()? {
                        TargetRef::Player(player) => player,
                        TargetRef::Object(_) | TargetRef::Team(_) => return None,
                    }
                } else if vote || controller_parameter == Some(*parameter) {
                    ability.controller
                } else if definition.trigger.as_ref().is_some_and(|trigger| {
                    matches!(
                        trigger.captures.as_slice(),
                        [vizier_content_magic::TriggerCapture::SpellCaster
                            | vizier_content_magic::TriggerCapture::DrawingPlayer
                            | vizier_content_magic::TriggerCapture::BattlefieldEntryController
                            | vizier_content_magic::TriggerCapture::DiscardCauseController
                            | vizier_content_magic::TriggerCapture::DiscardingPlayer
                            | vizier_content_magic::TriggerCapture::BattlefieldEntryActor]
                    )
                }) {
                    players.next()?
                } else {
                    players.next().unwrap_or(ability.controller)
                };
                engine.player(player)?;
                Some(RuntimeValue::Player(player))
            }
            ValueType::Object => {
                let object = if granting == Some(*parameter) {
                    grantor?.clone()
                } else if attached_entry_power_damage_program::is_program(program) {
                    attached
                        .map(ObjectReference::Live)
                        .or_else(|| objects.next())?
                } else if source_object_parameter == Some(*parameter)
                    || exploit_source
                    || definition.trigger.as_ref().is_some_and(|trigger| {
                        matches!(trigger.captures.as_slice(), [capture] if capture.is_spell_payment())
                    })
                {
                    ability.source.clone()
                } else if observed_attachment {
                    objects.next()?
                } else if uses_attached
                    && definition.trigger.as_ref().is_some_and(|trigger| {
                        trigger.subject == vizier_content_magic::TriggerSubject::AttachedObject
                            && trigger.event == vizier_content_magic::TriggerEventKind::StepOrPhase
                    })
                {
                    // Prefer the current attachment; a departed Aura can use
                    // only the exact observed host's last-known information.
                    attached
                        .map(ObjectReference::Live)
                        .or_else(|| objects.next())?
                } else {
                    objects.next().unwrap_or_else(|| ability.source.clone())
                };
                Some(RuntimeValue::Object(engine.information_reference(&object)?))
            }
            // Preserve the resolving definition's identity. Linked payloads use
            // it to locate their own delayed follow-up; continuous-effect
            // creation resolves the primary owner separately through
            // `DefinitionCatalog::continuous_program_owner`.
            ValueType::Ability => Some(RuntimeValue::Ability(definition.id)),
            ValueType::Definition => definitions.next().map(RuntimeValue::TokenDefinition),
            ValueType::Target
                if let Some(actor) = crate::game::action_replacement::replaced_actor(
                    engine, definition, captured,
                ) =>
            {
                Some(RuntimeValue::Target(actor))
            }
            ValueType::Target
                if source_object_parameter == Some(*parameter)
                    || super::super::trigger_parameter_role::is_controlled_source(
                        program, *parameter,
                    ) =>
            {
                let source = match &ability.source {
                    ObjectReference::Live(source) => *source,
                    ObjectReference::LastKnown(id) => engine.last_known(*id)?.object.id,
                };
                Some(RuntimeValue::Target(TargetRef::Object(source)))
            }
            ValueType::Target => targets.next().map(RuntimeValue::Target).or_else(|| {
                linked_target.clone().or_else(|| {
                    captured_player_target
                        .clone()
                        .map(RuntimeValue::Target)
                        .or_else(|| {
                            attached
                                .map(|object| RuntimeValue::Target(TargetRef::Object(object)))
                                .or(match (uses_attached, &ability.source) {
                                    (false, ObjectReference::Live(source)) => {
                                        Some(RuntimeValue::Target(TargetRef::Object(*source)))
                                    }
                                    (false, ObjectReference::LastKnown(last_known)) => {
                                        engine.last_known(*last_known).map(|state| {
                                            RuntimeValue::Target(TargetRef::Object(state.object.id))
                                        })
                                    }
                                    _ => None,
                                })
                        })
                })
            }),
            ValueType::Int => integers.next().map(|value| RuntimeValue::Int(value.get())),
            ValueType::ObjectSet if copy_attachment => {
                // Only the Aura's current or last-known attachment determines
                // the copy. The win check also runs with an empty collection.
                let mut attachment = Vec::new();
                if let Some(object) = attached {
                    let mut reference = ObjectReference::Live(object);
                    engine.resume_information_reference(&mut reference)?;
                    attachment.push(engine.information_reference(&reference)?);
                }
                Some(RuntimeValue::ObjectSet(attachment))
            }
            ValueType::PlayerSet if vote => {
                super::super::finished_vote::input(program, *parameter, captured)
                    .map(RuntimeValue::PlayerSet)
            }
            ValueType::ObjectSet if keeps_members => Some(RuntimeValue::ObjectSet(
                super::super::event_members::input(engine, captured)?,
            )),
            ValueType::ObjectSet => Some(RuntimeValue::ObjectSet(scoped_object_set(
                engine,
                captured
                    .iter()
                    .filter(|_| captured_object_set)
                    .filter_map(|value| {
                        if let TypedValue::Object(reference) = value {
                            Some(reference)
                        } else {
                            None
                        }
                    })
                    .chain(payment_choices.ordered_objects.iter()),
            )?)),
            ValueType::Bool => random_outcome.map(RuntimeValue::Bool),
            _ => None,
        })
        .collect()
}

fn activated_parameters(
    engine: RulesQuery<'_>,
    program: &vizier_rules::Program,
    definition: &AbilityDefinition,
    ability: &StackAbilityState,
    resolution_choices: &StackChoices,
    random_outcome: Option<bool>,
) -> Option<Vec<RuntimeValue>> {
    if super::super::ninjutsu::is_ability(definition) {
        return super::super::ninjutsu::parameters(engine, ability);
    }
    let mut targets = ability.choices.targets().cloned().peekable();
    let mut integers = resolution_choices
        .variables
        .values()
        .chain(ability.captured.iter().filter_map(|value| match value {
            TypedValue::Integer(value) => Some(value),
            _ => None,
        }))
        .chain(ability.choices.variables.values());
    let mut definitions = definition.token_definitions.iter().copied();
    let paid = unread_cost_objects(definition, &ability.choices);
    // A random discard has no chosen object. Its public result binds only
    // the set parameter, never a source or another object parameter.
    let random_result =
        crate::game::random_discard::payment::reads_result(engine.pack.catalog(), definition);
    let object_start = if random_result {
        ability.choices.ordered_objects.len()
    } else {
        paid
    };
    // The granting permanent is the last object that the activation captured.
    // Only the parameter that the program states reads it.
    let granting = vizier_content_magic::granting_object::parameter(program);
    let mut captured_objects = ability
        .captured
        .iter()
        .filter_map(|value| match value {
            TypedValue::Object(object) => Some(object),
            _ => None,
        })
        .collect::<Vec<_>>();
    let grantor = match granting {
        Some(_) => Some(captured_objects.pop()?),
        None => None,
    };
    let mut objects = captured_objects.into_iter().chain(
        ability
            .choices
            .ordered_objects
            .iter()
            .skip(object_start)
            .chain(resolution_choices.ordered_objects.iter()),
    );
    let uses_attached = definition
        .traits
        .contains(&vizier_content_magic::AbilityTrait::UsesAttachedObject);
    let linked_pair = definition
        .link
        .is_some_and(|link| link.role == AbilityLinkRole::Pair);
    let attached = uses_attached
        .then(|| crate::game::query::attached_object_for_reference(engine, &ability.source))
        .flatten();
    let source_object_parameter = source_object_parameter(program, || false);
    let returned_parameter = if definition.targets.is_empty()
        && definition.mode_choice.is_none()
        && ability.choices.target_groups.is_empty()
        && definition.resolution_object_choice.is_none()
        && definition.resolution_objects.is_empty()
        && ability
            .captured
            .iter()
            .all(|value| !matches!(value, TypedValue::Object(_)))
        && granting.is_none()
    {
        returned_cost_parameter(program, &definition.additional_costs)
    } else {
        None
    };
    let returned_object = if returned_parameter.is_some() {
        if !resolution_choices.ordered_objects.is_empty()
            && resolution_choices.ordered_objects != ability.choices.ordered_objects
        {
            return None;
        }
        Some(returned_cost_object(&ability.choices)?)
    } else {
        None
    };
    let mut own = GroupReads::new(program, definition, &ability.choices);
    program
        .parameters
        .iter()
        .map(|parameter| match parameter.value_type {
            ValueType::Player | ValueType::Target
                if !linked_pair
                    && let Some(target) = own.next(*parameter)
                    && has_input(parameter.value_type, target.as_ref()) =>
            {
                targets.next();
                group_input(parameter.value_type, target, ability.controller)
            }
            ValueType::Player if linked_pair => {
                engine.player(ability.controller)?;
                Some(RuntimeValue::Player(ability.controller))
            }
            // A group of players binds no parameter, as for a spell. The
            // parameter then names the controller (rule 109.5).
            ValueType::Player => {
                let group =
                    !super::super::trigger_parameter_role::is_validated_target(program, *parameter)
                        && super::super::resolve::reads_player_group(program, definition);
                let player = if !group && matches!(targets.peek(), Some(TargetRef::Player(_))) {
                    let Some(TargetRef::Player(player)) = targets.next() else {
                        unreachable!("peeked player target");
                    };
                    player
                } else {
                    ability.controller
                };
                engine.player(player)?;
                Some(RuntimeValue::Player(player))
            }
            ValueType::Target if source_object_parameter == Some(*parameter) => {
                let source = match &ability.source {
                    ObjectReference::Live(source) => *source,
                    ObjectReference::LastKnown(id) => engine.last_known(*id)?.object.id,
                };
                Some(RuntimeValue::Target(TargetRef::Object(source)))
            }
            ValueType::Target => targets.next().map(RuntimeValue::Target).or_else(|| {
                if uses_attached {
                    return attached.map(|object| RuntimeValue::Target(TargetRef::Object(object)));
                }
                match &ability.source {
                    ObjectReference::Live(source) => {
                        Some(RuntimeValue::Target(TargetRef::Object(*source)))
                    }
                    ObjectReference::LastKnown(last_known) => engine
                        .last_known(*last_known)
                        .map(|state| RuntimeValue::Target(TargetRef::Object(state.object.id))),
                }
            }),
            ValueType::Object => {
                let object = if granting == Some(*parameter) {
                    grantor?.clone()
                } else if source_object_parameter == Some(*parameter) {
                    ability.source.clone()
                } else if returned_parameter == Some(*parameter) {
                    returned_object?.clone()
                } else {
                    objects
                        .next()
                        .cloned()
                        .unwrap_or_else(|| ability.source.clone())
                };
                Some(RuntimeValue::Object(engine.information_reference(&object)?))
            }
            ValueType::ObjectSet if random_result => {
                let cards = &ability.choices.ordered_objects;
                if cards.len() > 1
                    || !resolution_choices.ordered_objects.is_empty()
                    || !cards.iter().all(|card| {
                        crate::game::random_discard::payment::public_card(
                            engine,
                            ability.owner,
                            card,
                        )
                    })
                {
                    return None;
                }
                Some(RuntimeValue::ObjectSet(cards.clone()))
            }
            ValueType::ObjectSet => {
                let mut announced = std::borrow::Cow::Borrowed(&ability.choices);
                if paid > 0 {
                    let unread = paid.min(announced.ordered_objects.len());
                    announced.to_mut().ordered_objects.drain(..unread);
                }
                Some(RuntimeValue::ObjectSet(meld_inputs::objects(
                    engine,
                    program,
                    &announced,
                    resolution_choices,
                )?))
            }
            // See `triggered_parameters`: actions receive the definition that
            // is actually resolving, and continuous effects find their owner
            // from the catalog link group when they are committed.
            ValueType::Ability => Some(RuntimeValue::Ability(definition.id)),
            ValueType::Definition => definitions.next().map(RuntimeValue::TokenDefinition),
            ValueType::Int => integers.next().map(|value| RuntimeValue::Int(value.get())),
            ValueType::Bool => random_outcome.map(RuntimeValue::Bool),
            _ => None,
        })
        .collect()
}

/// One explicitly marked source and one other object form an unambiguous
/// input for a mandatory return-one cost. The source marker also prevents a
/// source-only program from accidentally reading its payment as its source.
fn returned_cost_parameter(
    program: &vizier_rules::Program,
    costs: &[vizier_content_magic::AdditionalCostDefinition],
) -> Option<vizier_rules::Register> {
    use vizier_content_magic::{AdditionalCostDefinition as Cost, NumberExpr};
    if !matches!(
        costs,
        [Cost::ReturnPermanentsToHand {
            count: NumberExpr::Constant(1),
            ..
        }]
    ) {
        return None;
    }
    let source = super::super::program_source_parameter::explicit_source_parameter(program)?;
    if source.value_type != ValueType::Object {
        return None;
    }
    if program
        .parameters
        .iter()
        .any(|parameter| parameter.value_type == ValueType::ObjectSet)
    {
        return None;
    }
    let objects: Vec<_> = program
        .parameters
        .iter()
        .copied()
        .filter(|parameter| parameter.value_type == ValueType::Object)
        .collect();
    match objects.as_slice() {
        [first, second] if *first == source && *second != source => Some(*second),
        [first, second] if *second == source && *first != source => Some(*first),
        _ => None,
    }
}

/// Only the snapshot locked by the completed zone-change cost is eligible.
fn returned_cost_object(choices: &StackChoices) -> Option<&ObjectReference> {
    match choices.ordered_objects.as_slice() {
        [reference @ ObjectReference::LastKnown(_)] => Some(reference),
        _ => None,
    }
}

/// Leading selections that pay a counted cost no effect can name. They must
/// not fill an object parameter, which may mean the ability's source.
fn unread_cost_objects(definition: &AbilityDefinition, choices: &StackChoices) -> usize {
    use vizier_content_magic::AdditionalCostDefinition as Cost;
    let costs = definition.additional_costs.as_slice();
    let unread = if let [
        Cost::ExileCardsFromYourGraveyard {
            count,
            card_types,
            exclude_source,
        },
    ] = costs
    {
        *count > 1 || !card_types.is_empty() || *exclude_source
    } else {
        matches!(costs, [Cost::ReturnPermanentsToHand { .. }])
            || costs.len() > 1 && costs.iter().all(|cost| *cost == Cost::DiscardChosenCard)
    };
    if unread {
        crate::game::additional_cost::additional_cost_object_choice_count(costs, choices, 0)
            .unwrap_or(0)
    } else {
        0
    }
}

/// Finds the object parameter bound to the resolving ability's source.
/// Other object parameters may consume observed, paid, or chosen objects.
fn source_object_parameter(
    program: &vizier_rules::Program,
    registered: impl Fn() -> bool,
) -> Option<vizier_rules::Register> {
    if let Some(source) = super::super::program_source_parameter::explicit_source_parameter(program)
    {
        return Some(source);
    }
    if let Some(source) =
        vizier_content_magic::random_missing_counter_placement::source_parameter(program)
    {
        return Some(source);
    }
    if let Some(source) = vizier_content_magic::duplicate_departed_counters_source(program) {
        return Some(source);
    }
    if let Some(source) = vizier_content_magic::attachment_return_program::source_parameter(program)
    {
        return Some(source);
    }
    if let Some(source) =
        vizier_content_magic::attached_controller_return::source_parameter(program)
    {
        return Some(source);
    }
    if let Some((source, _)) =
        vizier_content_magic::attached_shared_type_return::parameters(program)
    {
        return Some(source);
    }
    if let Some((source, _)) = vizier_content_magic::attachment_counter_token::parameters(program) {
        return Some(source);
    }
    if let Some(source) = program
        .operations
        .iter()
        .find_map(|operation| match operation {
            vizier_rules::Operation::Query {
                kind: vizier_rules::QueryKind::ImmediateSuccessor,
                inputs,
                ..
            } if !registered() => inputs.first().copied(),
            vizier_rules::Operation::Query {
                kind: vizier_rules::QueryKind::AttachedObject,
                inputs,
                ..
            } => inputs.first().copied(),
            _ => None,
        })
    {
        return Some(source);
    }
    if let Some(source) = program
        .operations
        .iter()
        .find_map(|operation| match operation {
            vizier_rules::Operation::ApplyAction {
                kind: vizier_rules::ActionKind::ReturnCraftedSource,
                inputs,
                ..
            } => inputs.first().copied(),
            _ => None,
        })
    {
        return Some(source);
    }
    if let Some(parameter) = crate::game::meld::source_parameter(program) {
        return Some(parameter);
    }
    program
        .captures
        .iter()
        .any(|capture| {
            capture.tag == 0
                && capture.kind == vizier_rules::CaptureKind::SourceAtCreation
                && capture.value_type == ValueType::Object
        })
        .then(|| {
            program
                .operations
                .iter()
                .find_map(|operation| match operation {
                    vizier_rules::Operation::Capture {
                        capture_tag: 0,
                        value,
                    } if value.value_type == ValueType::Object => Some(*value),
                    _ => None,
                })
        })
        .flatten()
}

/// The conditional captured-set payloads read these operands from the
/// delayed ability itself, independently of the captured created objects.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ConditionalExileBinding {
    Controller,
    Source,
}

fn conditional_exile_binding(
    program: &vizier_rules::Program,
    parameter: vizier_rules::Register,
) -> Option<ConditionalExileBinding> {
    let ring = vizier_content_magic::is_captured_set_exile_unless_source_ring_bearer(program);
    let blessed = vizier_content_magic::is_captured_set_exile_unless_blessed(program);
    if (ring || blessed) && program.parameters.get(1) == Some(&parameter) {
        Some(ConditionalExileBinding::Controller)
    } else if ring && program.parameters.get(2) == Some(&parameter) {
        Some(ConditionalExileBinding::Source)
    } else {
        None
    }
}

fn scoped_object_set<'a>(
    query: RulesQuery<'_>,
    objects: impl Iterator<Item = &'a ObjectReference>,
) -> Option<Vec<ObjectReference>> {
    objects
        .map(|reference| query.reference_object(reference).map(|_| reference.clone()))
        .collect()
}

#[cfg(test)]
#[path = "conditional_exile_binding_tests.rs"]
mod conditional_exile_binding_tests;

#[cfg(test)]
mod returned_cost_binding_tests {
    use super::{returned_cost_object, returned_cost_parameter};
    use crate::state::{LastKnownId, ObjectReference, StackChoices};
    use vizier_content_magic::{AdditionalCostDefinition, NumberExpr, TargetPredicate};
    use vizier_rules::{Operation, Program, ProgramKind, Register, ValueType};

    fn program() -> (Program, Register, Register) {
        let source = Register::new(0, ValueType::Object);
        let returned = Register::new(1, ValueType::Object);
        let marker = vizier_content_magic::token_copy_program::EXPLICIT_SOURCE;
        (
            Program {
                version: vizier_rules::IR_VERSION,
                continuation_version: vizier_rules::CONTINUATION_VERSION,
                kind: ProgramKind::TriggerResolution,
                parameters: vec![source, returned],
                captures: vec![marker],
                required_capabilities: std::collections::BTreeSet::new(),
                operations: vec![
                    Operation::Capture {
                        capture_tag: marker.tag,
                        value: source,
                    },
                    Operation::Return,
                ],
            },
            source,
            returned,
        )
    }

    fn return_cost(count: i64) -> AdditionalCostDefinition {
        AdditionalCostDefinition::ReturnPermanentsToHand {
            predicate: TargetPredicate::Any,
            count: NumberExpr::Constant(count),
        }
    }

    #[test]
    fn returned_cost_is_the_single_non_source_object_in_either_order() {
        let (mut program, source, returned) = program();
        let costs = [return_cost(1)];
        assert_eq!(returned_cost_parameter(&program, &costs), Some(returned));
        program.parameters = vec![returned, source];
        assert_eq!(returned_cost_parameter(&program, &costs), Some(returned));
    }

    #[test]
    fn returned_cost_requires_exactly_one_departed_identity() {
        let departed = ObjectReference::LastKnown(LastKnownId::from_index(7));
        let mut choices = StackChoices {
            ordered_objects: vec![departed.clone()],
            ..StackChoices::default()
        };
        assert_eq!(returned_cost_object(&choices), Some(&departed));
        choices.ordered_objects.push(departed);
        assert_eq!(returned_cost_object(&choices), None);
        choices.ordered_objects = vec![ObjectReference::Live(vizier_core::ObjectId::from_parts(
            1, 1,
        ))];
        assert_eq!(returned_cost_object(&choices), None);
        choices.ordered_objects.clear();
        assert_eq!(returned_cost_object(&choices), None);
    }

    #[test]
    fn ambiguous_or_other_costs_do_not_claim_an_object_parameter() {
        let (mut program, source, returned) = program();
        assert_eq!(returned_cost_parameter(&program, &[return_cost(2)]), None);
        assert_eq!(returned_cost_parameter(&program, &[]), None);
        program.parameters = vec![source];
        assert_eq!(returned_cost_parameter(&program, &[return_cost(1)]), None);
        program.parameters = vec![source, returned, Register::new(2, ValueType::Object)];
        assert_eq!(returned_cost_parameter(&program, &[return_cost(1)]), None);
        program.parameters = vec![source, returned];
        program.captures.clear();
        assert_eq!(returned_cost_parameter(&program, &[return_cost(1)]), None);
    }
}
