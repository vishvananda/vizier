use std::borrow::Cow;

use super::query::RulesQuery;

#[path = "schedule_arrivals.rs"]
pub(in crate::game) mod arrivals;
#[path = "schedule_exile_receipt.rs"]
pub(super) mod exile_receipt;
#[path = "schedule_predecessor.rs"]
pub(in crate::game) mod predecessor;
#[path = "schedule_registered_turn.rs"]
pub(in crate::game) mod registered_turn;
#[path = "schedule_step_links.rs"]
pub(in crate::game) mod step_links;
#[path = "schedule_turn_gate.rs"]
pub(super) mod turn_gate;
use vizier_content_magic::{AbilityDefId, DefinitionCatalog, ProgramId};
use vizier_core::{CheckedI64, EventSeq, PlayerId};
use vizier_rules::{DurationPlayer, ScheduleBoundaryKind, ScheduleStep, ValueType};

use super::EngineFault;
use super::boundary::{BoundaryEdge, BoundaryTransition};
use super::evaluator::{ProgramCapture, ProgramCaptureValue};
use crate::state::{
    DelayedTriggerEffect, EffectId, EffectKind, EffectState, MagicEventKind, ObjectReference,
    ObjectRole, PhaseKind, RuleTag, RulesSource, ScheduledPart, SourceSnapshotPolicy, StepKind,
    TargetRef, TypedValue,
};

impl super::MagicEngine {
    /// Inspect waiting triggers, including temporary land-tap mana triggers
    /// stored as rule queries for immediate mana production.
    #[doc(hidden)]
    pub fn audit_delayed_trigger_effects(&self) -> impl Iterator<Item = &EffectState> + '_ {
        self.state.active_effects().filter_map(|(_, effect)| {
            let delayed = matches!(effect.kind, EffectKind::DelayedTrigger(_));
            let temporary_land_tap_bonus = matches!(
                (&effect.kind, &effect.duration, effect.captured.as_slice()),
                (
                    EffectKind::Query(rule),
                    crate::state::Duration::UntilEndOfTurn(_),
                    [TypedValue::Integer(land_type), TypedValue::Integer(_), TypedValue::Integer(amount)],
                ) if rule.kind == crate::state::RuleQueryKind::Permission
                    && rule.query == super::mana_activation_triggers::MANA_PRODUCTION_MODIFICATION
                    && land_type.get() > 0
                    && amount.get() > 0
            );
            (delayed || temporary_land_tap_bonus).then_some(effect)
        })
    }
}

#[derive(Debug, Clone)]
pub(super) struct DelayedTriggerSpec {
    pub source: ObjectReference,
    pub controller: PlayerId,
    pub program: ProgramId,
    pub ability: AbilityDefId,
    pub event_kind: RuleTag,
    pub captured: Vec<TypedValue>,
    pub cancellation_cost: Option<CheckedI64>,
    pub duration: crate::state::Duration,
}

pub(super) fn effect_event<'a>(
    engine: impl Into<RulesQuery<'a>>,
    id: EffectId,
    spec: DelayedTriggerSpec,
) -> MagicEventKind {
    let engine = engine.into();
    MagicEventKind::EffectCreated(Box::new(EffectState {
        id,
        game: engine.address().game,
        flow: Some(engine.active_flow_id()),
        source: RulesSource::Object(spec.source),
        controller: Some(spec.controller),
        created_at: engine.next_timestamp(),
        duration: spec.duration,
        program: spec.program,
        kind: EffectKind::DelayedTrigger(DelayedTriggerEffect {
            event_kind: spec.event_kind,
            ability: spec.ability,
            predicate: None,
            source_policy: SourceSnapshotPolicy::LastKnownAtTrigger,
            cancellation_cost: spec.cancellation_cost,
        }),
        captured: spec.captured,
    }))
}

pub(super) const UNTIL_END_OF_COMBAT_SCHEDULE: RuleTag = RuleTag(35);
pub(super) const NEXT_END_STEP_SCHEDULE: RuleTag = RuleTag(603_007);
const NEXT_DRAW_STEP_SCHEDULE: RuleTag = RuleTag(603_008);
pub(super) const CATALOG_EVENT_SCHEDULE: RuleTag = RuleTag(603_009);
pub(super) const CATALOG_SPELL_CAST_SCHEDULE: RuleTag = RuleTag(603_015);
const NEXT_ANY_DRAW_STEP_SCHEDULE: RuleTag = RuleTag(603_010);
const NEXT_CONTROLLER_END_OF_COMBAT_SCHEDULE: RuleTag = RuleTag(603_011);
const NEXT_CONTROLLER_END_STEP_SCHEDULE: RuleTag = RuleTag(603_012);
const NEXT_CONTROLLER_UPKEEP_SCHEDULE: RuleTag = RuleTag(603_013);
const NEXT_ANY_UPKEEP_SCHEDULE: RuleTag = RuleTag(603_014);
pub(super) const ATTACKER_UNBLOCKED_TRIGGER: RuleTag = RuleTag(603_016);
const THIS_TURN_END_OF_COMBAT_SCHEDULE: RuleTag = RuleTag(603_017);
const CONTROLLER_THIS_TURN_END_OF_COMBAT_SCHEDULE: RuleTag = RuleTag(603_018);
pub(super) const CATALOG_DAMAGE_SCHEDULE: RuleTag = RuleTag(603_026);
pub(super) const CATALOG_COMBAT_BLOCK_SCHEDULE: RuleTag = RuleTag(603_019);
const NEXT_CAPTURED_CONTROLLER_UPKEEP_SCHEDULE: RuleTag = RuleTag(603_020);
const NEXT_CAPTURED_CONTROLLER_END_OF_COMBAT_SCHEDULE: RuleTag = RuleTag(603_021);
const THIS_TURN_CAPTURED_CONTROLLER_END_OF_COMBAT_SCHEDULE: RuleTag = RuleTag(603_022);
const NEXT_CAPTURED_CONTROLLER_END_STEP_SCHEDULE: RuleTag = RuleTag(603_023);
const NEXT_CAPTURED_CONTROLLER_DRAW_STEP_SCHEDULE: RuleTag = RuleTag(603_024);
pub(super) const CATALOG_CONTROLLER_CHANGE_SCHEDULE: RuleTag = RuleTag(603_030);
const THIS_TURN_MAIN_PHASE_SCHEDULE: RuleTag = RuleTag(603_112);
const CONTROLLER_THIS_TURN_MAIN_PHASE_SCHEDULE: RuleTag = RuleTag(603_113);
/// A use of a play permission by the card that the registration names.
pub(super) const GRANT_USE_SCHEDULE: RuleTag = RuleTag(603_092);
pub(super) use crate::state::{CREATED_NEXT_SCHEDULE, CREATED_WATCH_SCHEDULE};

/// The registration kind of a created trigger, named by its link role.
pub(super) fn created_watch_kind(
    definition: &vizier_content_magic::AbilityDefinition,
) -> Option<RuleTag> {
    let role = definition.link?.role;
    if role == vizier_content_magic::CREATED_WATCH_LINK_ROLE
        || role == vizier_content_magic::SECOND_CREATED_WATCH_LINK_ROLE
    {
        Some(CREATED_WATCH_SCHEDULE)
    } else if role == vizier_content_magic::CREATED_NEXT_LINK_ROLE
        || role == vizier_content_magic::SECOND_CREATED_NEXT_LINK_ROLE
    {
        Some(CREATED_NEXT_SCHEDULE)
    } else {
        None
    }
}

/// The one-shot cast permission becomes an ability on that spell. Keeping the
/// ordinary ability-layer grant also makes characteristic queries see it while
/// it is on the stack; the locked incarnation cannot grant it to a successor.
pub(super) fn consume_next_spell_grant(
    before: &EffectState,
    spell: ObjectReference,
    ability: AbilityDefId,
) -> MagicEventKind {
    use crate::state::{AffectedSetPolicy, ContinuousEffect, ContinuousLayer, LayerPart};
    let mut after = before.clone();
    after.kind = EffectKind::Continuous(ContinuousEffect {
        affected: AffectedSetPolicy::Locked(vec![spell.clone()]),
        duration_conditions: Vec::new(),
        parts: vec![LayerPart {
            layer: ContinuousLayer::Ability,
            operation: super::command::GRANTED_ABILITY_EFFECT,
            capture_range: 0..2,
            timestamp: before.created_at,
            depends_on: Vec::new(),
            reads: Vec::new(),
            writes: Vec::new(),
        }],
    });
    after.captured = vec![
        TypedValue::Object(spell),
        TypedValue::AbilityDefinition(ability),
    ];
    MagicEventKind::EffectChanged {
        effect: before.id,
        before: Box::new(before.clone()),
        after: Box::new(after),
    }
}

/// Registered schedule readers whose captures can be retained by cost roots.
pub(super) fn registered_event_kind(kind: RuleTag) -> bool {
    registration(kind).is_some()
        || matches!(
            kind,
            turn_gate::THAT_TURN_WAITS
                | turn_gate::NEXT_TURN_WAITS
                | turn_gate::PLAYER_TURN_WAITS
                | CATALOG_EVENT_SCHEDULE
                | CATALOG_CONTROLLER_CHANGE_SCHEDULE
                | CATALOG_SPELL_CAST_SCHEDULE
                | CATALOG_DAMAGE_SCHEDULE
                | CATALOG_COMBAT_BLOCK_SCHEDULE
                | ATTACKER_UNBLOCKED_TRIGGER
                | CREATED_WATCH_SCHEDULE
                | CREATED_NEXT_SCHEDULE
        )
}

pub(super) fn attacker_unblocked_event<'a>(
    engine: impl Into<RulesQuery<'a>>,
    id: EffectId,
    source: ObjectReference,
    controller: PlayerId,
    program: ProgramId,
    ability: AbilityDefId,
) -> MagicEventKind {
    let engine = engine.into();
    let duration = super::effect_creation::effect_duration(
        engine,
        vizier_rules::DurationKind::UntilEndOfCombat,
        &source,
        controller,
    );
    effect_event(
        engine,
        id,
        DelayedTriggerSpec {
            source,
            controller,
            program,
            ability,
            event_kind: ATTACKER_UNBLOCKED_TRIGGER,
            captured: Vec::new(),
            cancellation_cost: None,
            duration,
        },
    )
}

/// Arms each of a resolved spell's combat-observing abilities for this combat.
pub(super) fn arm_resolved_spell_combat_triggers(
    engine: &super::MagicEngine,
    spell_object: vizier_core::ObjectId,
    spell: &crate::state::SpellState,
    abilities: Vec<AbilityDefId>,
    plan: &mut super::resolve::SpellResolutionPlan,
) -> Result<(), EngineFault> {
    for ability in abilities {
        let id = plan.effect_ids.next().ok_or(EngineFault::EffectIdentity)?;
        plan.mutations.push(attacker_unblocked_event(
            engine.rules_query(),
            id,
            ObjectReference::Live(spell_object),
            spell.controller,
            spell.program,
            ability,
        ));
    }
    Ok(())
}

/// A resolving spell's own triggered abilities that observe later combat
/// events. An instant leaves the stack as it resolves, so it can only see
/// those events through a delayed trigger its resolution arms.
pub(super) fn resolved_spell_combat_trigger_abilities<'a>(
    engine: impl Into<RulesQuery<'a>>,
    spell_object: vizier_core::ObjectId,
) -> Vec<AbilityDefId> {
    let engine = engine.into();
    engine
        .card_definition(spell_object)
        .map(|definition| {
            engine
                .pack
                .abilities(definition)
                .into_iter()
                .filter(|ability| is_resolved_spell_combat_trigger(ability))
                .map(|ability| ability.id)
                .collect()
        })
        .unwrap_or_default()
}

pub(super) fn is_resolved_spell_combat_trigger(
    ability: &vizier_content_magic::AbilityDefinition,
) -> bool {
    use vizier_content_magic::{AbilityKind, AbilityTrait, TriggerEventKind, TriggerSubject};
    ability.kind == AbilityKind::Triggered
        && ability.traits.contains(&AbilityTrait::TriggeredAbility)
        && ability.programs.resolution.is_some()
        && ability.trigger.as_ref().is_some_and(|trigger| {
            trigger.event == TriggerEventKind::AttackerUnblocked
                && trigger.subject == TriggerSubject::CombatAttacker
        })
}

pub(super) struct ScheduledProgramContext {
    pub source: ObjectReference,
    pub controller: PlayerId,
    pub provenance_program: ProgramId,
}

pub(super) fn program_event<'a>(
    engine: impl Into<RulesQuery<'a>>,
    id: EffectId,
    context: ScheduledProgramContext,
    payload: impl Into<Payload>,
    boundary: ScheduleBoundaryKind,
    captures: &[ProgramCapture],
) -> Result<MagicEventKind, EngineFault> {
    let engine = engine.into();
    program_event_with_cancellation(
        engine,
        id,
        context,
        payload.into(),
        boundary,
        captures,
        None,
    )
}

pub(super) fn program_for_object_controller_event<'a>(
    engine: impl Into<RulesQuery<'a>>,
    id: EffectId,
    context: ScheduledProgramContext,
    ability: AbilityDefId,
    boundary: ScheduleBoundaryKind,
    object: &ObjectReference,
    captures: &[ProgramCapture],
) -> Result<MagicEventKind, EngineFault> {
    let engine = engine.into();
    let linked = linked_program(engine, ability)?;
    let captures = creator_captures(engine, ability, linked, captures);
    let mut typed_captures = typed_captures(&captures)?;
    // A blocked creature may leave combat or the battlefield before this
    // trigger resolves. Its last-known controller is still the player whose
    // next turn the schedule must observe.
    let controller = match object {
        ObjectReference::Live(object) => engine.controller(*object),
        ObjectReference::LastKnown(id) => engine
            .last_known(*id)
            .and_then(|state| state.characteristics.controller),
    }
    .ok_or(EngineFault::InvalidResolutionEffect)?;
    typed_captures.push(TypedValue::Player(controller));
    let duration = schedule_duration(engine, boundary, &context);
    Ok(effect_event(
        engine,
        id,
        DelayedTriggerSpec {
            source: context.source,
            controller: context.controller,
            program: context.provenance_program,
            ability: linked,
            event_kind: object_controller_schedule_event_kind(boundary),
            captured: typed_captures,
            cancellation_cost: None,
            duration,
        },
    ))
}

pub(super) struct ScheduleCancellation {
    pub(super) payer: PlayerId,
    pub(super) cost: u32,
}

pub(super) fn cancellable_program_event<'a>(
    engine: impl Into<RulesQuery<'a>>,
    id: EffectId,
    context: ScheduledProgramContext,
    ability: AbilityDefId,
    boundary: ScheduleBoundaryKind,
    cancellation: ScheduleCancellation,
    captures: &[ProgramCapture],
) -> Result<MagicEventKind, EngineFault> {
    let engine = engine.into();
    program_event_with_cancellation(
        engine,
        id,
        context,
        ability.into(),
        boundary,
        captures,
        Some(cancellation),
    )
}

fn program_event_with_cancellation(
    engine: RulesQuery<'_>,
    id: EffectId,
    context: ScheduledProgramContext,
    payload: Payload,
    boundary: ScheduleBoundaryKind,
    captures: &[ProgramCapture],
    cancellation: Option<ScheduleCancellation>,
) -> Result<MagicEventKind, EngineFault> {
    let ability = payload.creator;
    let linked = if payload.second {
        let catalog = engine.pack.catalog();
        let child = catalog
            .linked_ability_with_role(ability, vizier_content_magic::DELAYED_FOLLOWUP_LINK_ROLE)
            .and_then(|id| catalog.ability(id))
            .ok_or(EngineFault::AbilityDefinition)?;
        if !captures.is_empty()
            || cancellation.is_some()
            || catalog
                .ability(ability)
                .and_then(|source| source.programs.resolution)
                != Some(context.provenance_program)
            || !step_links::schema(catalog, child).is_some_and(|schema| {
                schema.program == context.provenance_program
                    && schema.boundary == boundary
                    && !schema.player
            })
        {
            return Err(EngineFault::InvalidResolutionEffect);
        }
        child.id
    } else {
        linked_program(engine, ability)?
    };
    let event_kind = schedule_event_kind(boundary);
    let captures = &creator_captures(engine, ability, linked, captures)[..];
    let (turn_player, captures) = named_turn_player(boundary, captures)?;
    let captures = &captures[..];
    // A scheduled set supplies the payload. The player that gates the turn
    // belongs only to the waiting registration.
    let set = captures.iter().find_map(|capture| {
        (capture.tag == vizier_rules::SCHEDULED_SET_CAPTURE).then_some(&capture.value)
    });
    let mut typed_captures = match set {
        Some(ProgramCaptureValue::ObjectSet(objects)) => {
            if cancellation.is_some() {
                return Err(EngineFault::InvalidResolutionEffect);
            }
            arrivals::retained(engine, context.provenance_program, linked, objects)?
        }
        Some(_) => return Err(EngineFault::InvalidResolutionEffect),
        // A body that reads only players takes no object: a set that an
        // earlier instruction bound stays with that instruction (603.7c).
        None if reads_only_players(engine, linked) => typed_captures(&without_sets(captures))?,
        None => typed_captures(captures)?,
    };
    if boundary.step == ScheduleStep::CapturedPlayerNextTurnEnd {
        let [
            ProgramCapture {
                tag: vizier_rules::SCHEDULED_SET_CAPTURE,
                ..
            },
            ProgramCapture {
                tag: vizier_rules::SCHEDULED_TURN_PLAYER_CAPTURE,
                value: ProgramCaptureValue::Target(TargetRef::Player(player)),
            },
        ] = captures
        else {
            return Err(EngineFault::InvalidResolutionEffect);
        };
        typed_captures.push(TypedValue::Player(*player));
    }
    if cancellation.is_none() && reads_no_capture(engine, linked, &typed_captures) {
        typed_captures.clear();
    }
    if registered_turn::is_ability(engine.pack.catalog(), linked) {
        registered_turn::capture_start(engine, &mut typed_captures)?;
    }
    typed_captures.extend(turn_player.map(TypedValue::Player));
    let cancellation_cost = cancellation.map(|cancellation| {
        // The payer can also supply the turn scope and a resolution operand.
        typed_captures.push(TypedValue::Player(cancellation.payer));
        CheckedI64::new(i64::from(cancellation.cost))
    });
    let duration = schedule_duration(engine, boundary, &context);
    Ok(effect_event(
        engine,
        id,
        DelayedTriggerSpec {
            source: context.source,
            controller: context.controller,
            program: context.provenance_program,
            ability: linked,
            event_kind,
            captured: typed_captures,
            cancellation_cost,
            duration,
        },
    ))
}

/// The player whose step this boundary names, apart from the values that the
/// payload reads. The registration keeps the player last.
fn named_turn_player(
    boundary: ScheduleBoundaryKind,
    captures: &[ProgramCapture],
) -> Result<(Option<PlayerId>, Cow<'_, [ProgramCapture]>), EngineFault> {
    if boundary.player != Some(DurationPlayer::PermittedPlayer) {
        return Ok((None, Cow::Borrowed(captures)));
    }
    let tag = vizier_rules::SCHEDULED_TURN_PLAYER_CAPTURE;
    let player = captures
        .iter()
        .find_map(|capture| match &capture.value {
            ProgramCaptureValue::Target(TargetRef::Player(player)) if capture.tag == tag => {
                Some(*player)
            }
            ProgramCaptureValue::Target(_)
            | ProgramCaptureValue::Ability(_)
            | ProgramCaptureValue::Color(_)
            | ProgramCaptureValue::CardName(_)
            | ProgramCaptureValue::CreatureType(_)
            | ProgramCaptureValue::BasicLandType(_)
            | ProgramCaptureValue::Int(_)
            | ProgramCaptureValue::Object(_)
            | ProgramCaptureValue::ObjectSet(_) => None,
        })
        .ok_or(EngineFault::InvalidResolutionEffect)?;
    let rest = captures
        .iter()
        .filter(|capture| capture.tag != tag)
        .cloned()
        .collect();
    Ok((Some(player), Cow::Owned(rest)))
}

/// A registration offers every capture of its creator, such as the objects
/// and numbers that a continuous effect of the same spell locked in. A payload that binds
/// nothing but a player, and admits no such object, keeps none: a delayed
/// ability knows what its creation chose for it (rule 603.7c).
fn reads_no_capture(engine: RulesQuery<'_>, linked: AbilityDefId, captures: &[TypedValue]) -> bool {
    let catalog = engine.pack.catalog();
    !captures.is_empty()
        && captures
            .iter()
            .all(|value| matches!(value, TypedValue::Object(_) | TypedValue::Integer(_)))
        && catalog.ability(linked).is_some_and(|definition| {
            !super::trigger_capture_schema::valid(definition, catalog, captures)
                && super::trigger_capture_schema::valid(definition, catalog, &[])
                && definition
                    .programs
                    .resolution
                    .and_then(|id| catalog.program(id))
                    .is_some_and(|program| {
                        program.parameters.iter().all(|parameter| {
                            parameter.value_type == vizier_rules::ValueType::Player
                        })
                    })
        })
}

fn schedule_duration(
    engine: RulesQuery<'_>,
    boundary: ScheduleBoundaryKind,
    context: &ScheduledProgramContext,
) -> crate::state::Duration {
    if !matches!(
        boundary.step,
        ScheduleStep::ThisTurnEndOfCombat | ScheduleStep::ThisTurnMainPhase
    ) {
        return crate::state::Duration::Permanent;
    }
    super::effect_creation::effect_duration(
        engine,
        vizier_rules::DurationKind::UntilEndOfTurn,
        &context.source,
        context.controller,
    )
}

pub(super) fn triggered_program_event<'a>(
    engine: impl Into<RulesQuery<'a>>,
    id: EffectId,
    context: ScheduledProgramContext,
    payload: impl Into<Payload>,
    subject: &TargetRef,
    duration: vizier_rules::DurationKind,
    captures: &[ProgramCapture],
) -> Result<MagicEventKind, EngineFault> {
    let engine = engine.into();
    let payload: Payload = payload.into();
    let linked = if payload.second {
        second_program(engine, payload.creator)?
    } else {
        armed_program(engine, payload.creator)?
    };
    triggered_definition_event(engine, id, context, linked, subject, duration, captures)
}

pub(super) fn destruction_reward_event<'a>(
    engine: impl Into<RulesQuery<'a>>,
    id: EffectId,
    context: ScheduledProgramContext,
    ability: AbilityDefId,
    combatant: ObjectReference,
    duration: vizier_rules::DurationKind,
) -> Result<MagicEventKind, EngineFault> {
    let engine = engine.into();
    let catalog = engine.pack.catalog();
    let linked = armed_program(engine, ability)?;
    if !catalog.ability(linked).is_some_and(|definition| {
        vizier_content_magic::combat_destruction_followup::is_reward(catalog, definition)
    }) {
        return Err(EngineFault::AbilityDefinition);
    }
    let duration = super::effect_creation::effect_duration(
        engine,
        duration,
        &context.source,
        context.controller,
    );
    Ok(effect_event(
        engine,
        id,
        DelayedTriggerSpec {
            source: context.source,
            controller: context.controller,
            program: context.provenance_program,
            ability: linked,
            event_kind: NEXT_END_STEP_SCHEDULE,
            captured: vec![TypedValue::Object(combatant)],
            cancellation_cost: None,
            duration,
        },
    ))
}

pub(super) fn triggered_definition_event<'a>(
    engine: impl Into<RulesQuery<'a>>,
    id: EffectId,
    context: ScheduledProgramContext,
    linked: AbilityDefId,
    subject: &TargetRef,
    duration: vizier_rules::DurationKind,
    captures: &[ProgramCapture],
) -> Result<MagicEventKind, EngineFault> {
    let engine = engine.into();
    let linked_definition = engine
        .pack
        .catalog()
        .ability(linked)
        .ok_or(EngineFault::AbilityDefinition)?;
    if let Some(event_kind) = created_watch_kind(linked_definition) {
        // The watcher reads no value of its creator's program, so the
        // captures of an earlier effect of the same resolution stay with
        // that effect. A watcher of one object is given that object and
        // records it (rule 603.7c); any other watcher is given a player.
        // A watcher of one player records that player instead.
        let player = captures
            .iter()
            .find_map(super::created_watchers::kept_player);
        let mut watched = match subject {
            crate::state::TargetRef::Object(object) => {
                vec![TypedValue::Object(ObjectReference::Live(*object))]
            }
            crate::state::TargetRef::Player(_) => {
                player.map(TypedValue::Player).into_iter().collect()
            }
            crate::state::TargetRef::Team(_) => return Err(EngineFault::UnsupportedTeamTarget),
        };
        // The number that the creator kept for the body, such as the mana
        // value of a countered spell (rule 603.7c).
        watched.extend(captures.iter().filter_map(|capture| {
            if capture.tag == vizier_rules::SCHEDULED_REFERENCE_CAPTURE
                && let ProgramCaptureValue::Int(value) = &capture.value
            {
                Some(TypedValue::Integer(CheckedI64::new(*value)))
            } else {
                None
            }
        }));
        watched.extend(
            captures
                .iter()
                .find_map(super::created_watchers::kept_permanent)
                .into_iter()
                .flatten(),
        );
        if !linked_definition.trigger.as_ref().is_some_and(|trigger| {
            super::created_watchers::collected(trigger.event, event_kind == CREATED_NEXT_SCHEDULE)
        }) {
            return Err(EngineFault::AbilityDefinition);
        }
        let duration = super::effect_creation::permission_duration(
            engine,
            duration,
            &context.source,
            context.controller,
            player.unwrap_or(context.controller),
        );
        return Ok(effect_event(
            engine,
            id,
            DelayedTriggerSpec {
                source: context.source,
                controller: context.controller,
                program: context.provenance_program,
                ability: linked,
                event_kind,
                captured: watched,
                cancellation_cost: None,
                duration,
            },
        ));
    }
    let source_release = linked_definition.trigger.as_ref().is_some_and(|trigger| {
        trigger.event == vizier_content_magic::TriggerEventKind::ZoneChange
            && trigger.observes(vizier_content_magic::TriggerEventKind::BecomesUntapped)
    });
    let event_kind = match linked_definition
        .trigger
        .as_ref()
        .map(|trigger| trigger.event)
    {
        Some(vizier_content_magic::TriggerEventKind::ZoneChange) => CATALOG_EVENT_SCHEDULE,
        Some(vizier_content_magic::TriggerEventKind::ControllerChanged) => {
            CATALOG_CONTROLLER_CHANGE_SCHEDULE
        }
        Some(vizier_content_magic::TriggerEventKind::SpellCast) => CATALOG_SPELL_CAST_SCHEDULE,
        Some(vizier_content_magic::TriggerEventKind::AttackerUnblocked) => {
            ATTACKER_UNBLOCKED_TRIGGER
        }
        Some(vizier_content_magic::TriggerEventKind::Damage) => CATALOG_DAMAGE_SCHEDULE,
        Some(vizier_content_magic::TriggerEventKind::BecomesBlocking) => {
            CATALOG_COMBAT_BLOCK_SCHEDULE
        }
        Some(vizier_content_magic::TriggerEventKind::StepOrPhase) => {
            let trigger = linked_definition
                .trigger
                .as_ref()
                .ok_or(EngineFault::AbilityDefinition)?;
            if trigger.step == Some(vizier_content_magic::TriggerStep::End)
                && trigger.controller_scope == vizier_content_magic::TriggerControllerScope::Any
            {
                NEXT_END_STEP_SCHEDULE
            } else {
                return Err(EngineFault::AbilityDefinition);
            }
        }
        _ => return Err(EngineFault::AbilityDefinition),
    };
    let mut typed_values = if let [
        ProgramCapture {
            tag: vizier_rules::CREATED_OBJECTS_CAPTURE,
            value: ProgramCaptureValue::ObjectSet(objects),
        },
    ] = captures
    {
        if duration != vizier_rules::DurationKind::Permanent
            || context.source != ObjectReference::Live(super::object_target(subject)?)
            || vizier_content_magic::created_departure::producer(
                engine.pack.catalog(),
                linked_definition,
            ) != Some(context.provenance_program)
        {
            return Err(EngineFault::InvalidResolutionEffect);
        }
        arrivals::created(engine, objects, &context.source)?
    } else {
        typed_captures(captures)?
    };
    // Zone-change and controller-change registrations carry one object as
    // their last capture: the object they watch, or for a registration that
    // watches its own source, the object its payload acts on. A spell-cast or
    // unblocked-attacker registration watches an event instead and captures
    // nothing beyond its program's own values.
    if event_kind != CATALOG_SPELL_CAST_SCHEDULE {
        let subject_is_object = matches!(subject, crate::state::TargetRef::Object(_));
        if event_kind != ATTACKER_UNBLOCKED_TRIGGER || subject_is_object {
            let subject = crate::game::object_target(subject)?;
            typed_values.push(TypedValue::Object(ObjectReference::Live(subject)));
        }
    }
    let controller = context.controller;
    let effect_duration = super::effect_creation::effect_duration(
        engine,
        duration,
        &context.source,
        context.controller,
    );
    Ok(effect_event(
        engine,
        id,
        DelayedTriggerSpec {
            source: context.source,
            controller,
            program: context.provenance_program,
            ability: linked,
            event_kind,
            captured: typed_values,
            cancellation_cost: None,
            duration: if source_release {
                crate::state::Duration::Permanent
            } else {
                effect_duration
            },
        },
    ))
}

/// Whether the program of `ability` reads a number that its creator kept.
pub(super) fn reads_number(catalog: &DefinitionCatalog, ability: AbilityDefId) -> bool {
    catalog
        .ability(ability)
        .and_then(|child| child.programs.resolution)
        .and_then(|program| catalog.program(program))
        .is_some_and(|program| {
            program
                .parameters
                .iter()
                .any(|parameter| parameter.value_type == ValueType::Int)
        })
}

/// Whether the delayed program of `ability` reads an object or a value that
/// its creator kept. An ability without a known program counts as a reader.
pub(super) fn reads_values(catalog: &DefinitionCatalog, ability: AbilityDefId) -> bool {
    catalog
        .ability(ability)
        .and_then(|child| child.programs.resolution)
        .and_then(|program| catalog.program(program))
        .is_none_or(|program| {
            program
                .parameters
                .iter()
                .any(|parameter| match parameter.value_type {
                    ValueType::Player | ValueType::Ability | ValueType::Definition => false,
                    ValueType::Object
                    | ValueType::ObjectSet
                    | ValueType::Target
                    | ValueType::TargetSet
                    | ValueType::Int
                    | ValueType::Bool
                    | ValueType::Region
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
                    | ValueType::VoteDomain
                    | ValueType::EntryValueDomain
                    | ValueType::CapturedRule
                    | ValueType::CombatMembership
                    | ValueType::CardName
                    | ValueType::Color
                    | ValueType::CounterKind
                    | ValueType::BasicLandType => true,
                })
        })
}

/// The captures of the creating ability that the delayed program `linked` can
/// receive. A continuous effect of the creator captures its own inputs. A
/// delayed program that reads no object and no value gets none of them: a
/// captured player would replace "you" (rule 603.7c).
///
/// Work: the captures times the contributions of one ability.
fn creator_captures<'a>(
    engine: RulesQuery<'_>,
    creator: AbilityDefId,
    linked: AbilityDefId,
    captures: &'a [ProgramCapture],
) -> Cow<'a, [ProgramCapture]> {
    let catalog = engine.pack.catalog();
    let reads_values = reads_values(catalog, linked);
    let Some(definition) = catalog.ability(creator).filter(|_| !reads_values) else {
        return Cow::Borrowed(captures);
    };
    let continuous = |tag: u16| {
        definition
            .static_contributions
            .iter()
            .map(|contribution| contribution.program)
            .chain(definition.programs.continuous.iter().copied())
            .filter_map(|program| catalog.program(program))
            .any(|program| program.captures.iter().any(|capture| capture.tag == tag))
    };
    Cow::Owned(
        captures
            .iter()
            .filter(|capture| !continuous(capture.tag))
            .cloned()
            .collect(),
    )
}

fn reads_only_players(engine: RulesQuery<'_>, linked: AbilityDefId) -> bool {
    let catalog = engine.pack.catalog();
    catalog.ability(linked).is_some_and(|definition| {
        super::trigger_capture_schema::valid(definition, catalog, &[])
            && definition
                .programs
                .resolution
                .and_then(|id| catalog.program(id))
                .is_some_and(|program| {
                    program
                        .parameters
                        .iter()
                        .all(|parameter| parameter.value_type == vizier_rules::ValueType::Player)
                })
    })
}

fn without_sets(captures: &[ProgramCapture]) -> Vec<ProgramCapture> {
    captures
        .iter()
        .filter(|capture| !matches!(capture.value, ProgramCaptureValue::ObjectSet(_)))
        .cloned()
        .collect()
}

/// The cards that a library selection bound belong to the instructions of
/// that search, and a chosen source of damage to its prevention effect (rule
/// 609.7). A later instruction of the same program that creates a delayed
/// trigger does not give them to it (rule 603.7c).
fn belongs_to_its_instruction(capture: &ProgramCapture) -> bool {
    matches!(
        capture.tag,
        vizier_rules::SELECTED_OBJECTS_CAPTURE | vizier_rules::CHOSEN_DAMAGE_SOURCE_CAPTURE
    ) && matches!(capture.value, ProgramCaptureValue::ObjectSet(_))
}

fn typed_captures(captures: &[ProgramCapture]) -> Result<Vec<TypedValue>, EngineFault> {
    captures
        .iter()
        .filter(|capture| !belongs_to_its_instruction(capture))
        .map(|capture| match &capture.value {
            ProgramCaptureValue::Ability(value) => Ok(TypedValue::AbilityDefinition(*value)),
            ProgramCaptureValue::Color(value) => Ok(TypedValue::Color(*value)),
            ProgramCaptureValue::CardName(value) => Ok(TypedValue::CardName(*value)),
            ProgramCaptureValue::CreatureType(value) => Ok(TypedValue::CreatureType(*value)),
            ProgramCaptureValue::BasicLandType(value) => Ok(TypedValue::BasicLandType(*value)),
            ProgramCaptureValue::Int(value) => Ok(TypedValue::Integer(CheckedI64::new(*value))),
            ProgramCaptureValue::Object(value) => Ok(TypedValue::Object(value.clone())),
            ProgramCaptureValue::ObjectSet(_) => Err(EngineFault::InvalidResolutionEffect),
            ProgramCaptureValue::Target(TargetRef::Object(value)) => {
                Ok(TypedValue::Object(ObjectReference::Live(*value)))
            }
            ProgramCaptureValue::Target(TargetRef::Player(value)) => Ok(TypedValue::Player(*value)),
            ProgramCaptureValue::Target(TargetRef::Team(_)) => {
                Err(EngineFault::UnsupportedTeamTarget)
            }
        })
        .collect()
}

pub(super) const fn schedule_event_kind(boundary: ScheduleBoundaryKind) -> RuleTag {
    match (boundary.step, boundary.player) {
        (ScheduleStep::Upkeep, Some(DurationPlayer::EffectController)) => {
            NEXT_CONTROLLER_UPKEEP_SCHEDULE
        }
        (ScheduleStep::Upkeep, None) => NEXT_ANY_UPKEEP_SCHEDULE,
        (ScheduleStep::EndOfCombat, None) => UNTIL_END_OF_COMBAT_SCHEDULE,
        (ScheduleStep::ThisTurnEndOfCombat, None) => THIS_TURN_END_OF_COMBAT_SCHEDULE,
        (ScheduleStep::ThisTurnEndOfCombat, Some(DurationPlayer::EffectController)) => {
            CONTROLLER_THIS_TURN_END_OF_COMBAT_SCHEDULE
        }
        (ScheduleStep::End, None) => NEXT_END_STEP_SCHEDULE,
        (ScheduleStep::Draw, Some(DurationPlayer::EffectController)) => NEXT_DRAW_STEP_SCHEDULE,
        (ScheduleStep::Draw, None) => NEXT_ANY_DRAW_STEP_SCHEDULE,
        (ScheduleStep::Cleanup, None) => RuleTag(603_027),
        (ScheduleStep::Cleanup, Some(DurationPlayer::EffectController)) => RuleTag(603_028),
        (ScheduleStep::EndOfCombat, Some(DurationPlayer::EffectController)) => {
            NEXT_CONTROLLER_END_OF_COMBAT_SCHEDULE
        }
        (ScheduleStep::End, Some(DurationPlayer::EffectController)) => {
            NEXT_CONTROLLER_END_STEP_SCHEDULE
        }
        (ScheduleStep::ThatTurnEnd, None) => turn_gate::THAT_TURN_WAITS,
        (ScheduleStep::CapturedPlayerNextTurnEnd, None) => turn_gate::PLAYER_TURN_WAITS,
        (ScheduleStep::NextTurnEnd, Some(DurationPlayer::EffectController)) => {
            turn_gate::NEXT_TURN_WAITS
        }
        (ScheduleStep::ThisTurnMainPhase, None) => THIS_TURN_MAIN_PHASE_SCHEDULE,
        (ScheduleStep::ThisTurnMainPhase, Some(DurationPlayer::EffectController)) => {
            CONTROLLER_THIS_TURN_MAIN_PHASE_SCHEDULE
        }
        (ScheduleStep::Upkeep | ScheduleStep::End, Some(DurationPlayer::PermittedPlayer)) => {
            object_controller_schedule_event_kind(boundary)
        }
        // No such schedule decodes: its tag is zero.
        (
            ScheduleStep::EndOfCombat
            | ScheduleStep::ThisTurnEndOfCombat
            | ScheduleStep::Draw
            | ScheduleStep::Cleanup
            | ScheduleStep::ThatTurnEnd
            | ScheduleStep::NextTurnEnd
            | ScheduleStep::CapturedPlayerNextTurnEnd
            | ScheduleStep::ThisTurnMainPhase,
            Some(DurationPlayer::PermittedPlayer),
        )
        | (
            ScheduleStep::CapturedPlayerNextTurnEnd | ScheduleStep::ThatTurnEnd,
            Some(DurationPlayer::EffectController),
        )
        | (ScheduleStep::NextTurnEnd, None) => RuleTag(0),
    }
}

/// The kind of a schedule for the step of one player that it keeps last.
const fn object_controller_schedule_event_kind(boundary: ScheduleBoundaryKind) -> RuleTag {
    match boundary.step {
        ScheduleStep::Upkeep => NEXT_CAPTURED_CONTROLLER_UPKEEP_SCHEDULE,
        ScheduleStep::EndOfCombat => NEXT_CAPTURED_CONTROLLER_END_OF_COMBAT_SCHEDULE,
        ScheduleStep::ThisTurnEndOfCombat => THIS_TURN_CAPTURED_CONTROLLER_END_OF_COMBAT_SCHEDULE,
        ScheduleStep::End => NEXT_CAPTURED_CONTROLLER_END_STEP_SCHEDULE,
        ScheduleStep::Draw => NEXT_CAPTURED_CONTROLLER_DRAW_STEP_SCHEDULE,
        ScheduleStep::Cleanup => RuleTag(603_029),
        // A captured controller has no later turn to wait for, and no
        // printed schedule of its main phase.
        ScheduleStep::ThatTurnEnd
        | ScheduleStep::NextTurnEnd
        | ScheduleStep::CapturedPlayerNextTurnEnd
        | ScheduleStep::ThisTurnMainPhase => RuleTag(0),
    }
}

fn linked_program<'a>(
    engine: impl Into<RulesQuery<'a>>,
    ability: AbilityDefId,
) -> Result<AbilityDefId, EngineFault> {
    let engine = engine.into();
    engine
        .pack
        .catalog()
        .linked_ability_pair(ability)
        .ok_or(EngineFault::AbilityDefinition)
}

/// The payload that a creating action names: the ability that resolves, and
/// whether it arms the second of its two payloads.
#[derive(Clone, Copy)]
pub(super) struct Payload {
    pub(super) creator: AbilityDefId,
    pub(super) second: bool,
}

impl From<AbilityDefId> for Payload {
    fn from(creator: AbilityDefId) -> Self {
        Self {
            creator,
            second: false,
        }
    }
}

/// Resolves the ability a delayed-trigger action arms.
///
/// A printed ability arms its group's paired payload. A payload that is itself
/// that pair arms the group's delayed follow-up instead, which is how a
/// scheduled action hands work to a later trigger.
pub(super) fn armed_program<'a>(
    engine: impl Into<RulesQuery<'a>>,
    ability: AbilityDefId,
) -> Result<AbilityDefId, EngineFault> {
    let engine = engine.into();
    let catalog = engine.pack.catalog();
    catalog
        .linked_ability_pair(ability)
        .or_else(|| {
            [
                vizier_content_magic::DELAYED_FOLLOWUP_LINK_ROLE,
                vizier_content_magic::CREATED_WATCH_LINK_ROLE,
                vizier_content_magic::CREATED_NEXT_LINK_ROLE,
            ]
            .into_iter()
            .find_map(|role| catalog.linked_ability_with_role(ability, role))
        })
        .ok_or(EngineFault::AbilityDefinition)
}

/// The second watcher of an ability that creates two (rule 603.7).
fn second_program<'a>(
    engine: impl Into<RulesQuery<'a>>,
    ability: AbilityDefId,
) -> Result<AbilityDefId, EngineFault> {
    let engine = engine.into();
    let catalog = engine.pack.catalog();
    [
        vizier_content_magic::SECOND_CREATED_WATCH_LINK_ROLE,
        vizier_content_magic::SECOND_CREATED_NEXT_LINK_ROLE,
    ]
    .into_iter()
    .find_map(|role| catalog.linked_ability_with_role(ability, role))
    .ok_or(EngineFault::AbilityDefinition)
}

pub(super) fn returned_object_watcher(
    catalog: &vizier_content_magic::DefinitionCatalog,
    definition: &vizier_content_magic::AbilityDefinition,
    program: &vizier_rules::Program,
) -> Option<AbilityDefId> {
    use vizier_content_magic::{
        AbilityKind, AbilityLinkRole, AbilityZone, TriggerEventKind, TriggerSubject,
    };

    if definition.link?.role != AbilityLinkRole::Pair
        || !super::trigger_capture_schema::delayed_observer::scheduled_return_and_watch(program)
    {
        return None;
    }
    let followup = catalog
        .linked_ability_with_role(
            definition.id,
            vizier_content_magic::DELAYED_FOLLOWUP_LINK_ROLE,
        )
        .and_then(|id| catalog.ability(id))?;
    let trigger = followup.trigger.as_ref()?;
    (followup.owner == definition.owner
        && followup.kind == AbilityKind::Triggered
        && trigger.event == TriggerEventKind::ControllerChanged
        && trigger.subject == TriggerSubject::Source
        && trigger.step.is_none()
        && trigger.additional_events.is_empty()
        && trigger.captures.is_empty()
        && followup
            .active_zones
            .zones
            .contains(&AbilityZone::Battlefield))
    .then_some(followup.id)
}

pub(super) fn boundary_mutations(
    state: &crate::state::MagicState,
    pack: &crate::CardPack,
    rules: &crate::state::CharacteristicRules,
    transition: &BoundaryTransition,
    caused_by: EventSeq,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let mut plan = plan_boundary(RulesQuery::new(state, pack, rules), transition, caused_by)?;
    // An ability does not trigger while its intervening "if" is false (rule
    // 603.4). No other boundary reads the triggers that are queued here.
    let conditional = plan.observed.iter().any(|observed| {
        let trigger = observed.ability.trigger.as_ref();
        trigger.is_some_and(|trigger| trigger.condition_program.is_some())
    });
    if conditional {
        let queries = super::query_environment::RulesEnvironment::new(pack, rules, None);
        super::trigger_condition::retain_intervening_triggers(state, queries, &mut plan.observed)?;
    }
    let mut mutations = super::triggers::enqueue_triggers(state, plan.observed)?;
    mutations.extend(plan.removals);
    Ok(mutations)
}

pub(super) struct BoundarySchedule {
    pub(super) observed: Vec<super::triggers::ObservedTrigger>,
    pub(super) removals: Vec<MagicEventKind>,
}

pub(super) fn plan_boundary(
    query: RulesQuery<'_>,
    transition: &BoundaryTransition,
    caused_by: EventSeq,
) -> Result<BoundarySchedule, EngineFault> {
    if !query.has_effects() {
        #[cfg(any(test, feature = "runtime-profiling"))]
        crate::state::profile::record_delayed_trigger_scan(0, 0);
        return Ok(BoundarySchedule {
            observed: Vec::new(),
            removals: Vec::new(),
        });
    }
    let mut scheduled = Vec::new();
    #[cfg(any(test, feature = "runtime-profiling"))]
    let mut scanned = 0usize;
    for (id, effect) in query.effects() {
        #[cfg(any(test, feature = "runtime-profiling"))]
        {
            scanned += 1;
        }
        let EffectKind::DelayedTrigger(delayed) = &effect.kind else {
            continue;
        };
        let Some(registration) = boundary_registration(query, effect, delayed) else {
            continue;
        };
        if registration.recurrence != Recurrence::Once
            || effect.flow.is_some_and(|flow| flow != query.address().flow)
            || !registration.matches_effect(transition, effect, delayed)
            || !query.duration_active(&effect.duration)
            || (matches!(
                delayed.event_kind,
                NEXT_CONTROLLER_UPKEEP_SCHEDULE
                    | NEXT_ANY_UPKEEP_SCHEDULE
                    | NEXT_CAPTURED_CONTROLLER_UPKEEP_SCHEDULE
            ) && effect.created_at >= query.active_flow().turn.started_at
                && !transition.occurrences.iter().any(|occurrence| {
                    occurrence.edge == BoundaryEdge::Start
                        && occurrence.part == ScheduledPart::Step(StepKind::Upkeep)
                        && occurrence.turn > query.active_flow().turn.turn
                }))
        {
            continue;
        }
        scheduled.push((registration.order, id, effect, registration));
    }
    scheduled.sort_by_key(|(order, id, _, _)| (*order, *id));
    #[cfg(any(test, feature = "runtime-profiling"))]
    crate::state::profile::record_delayed_trigger_scan(scanned, scheduled.len());

    let mut observed = Vec::with_capacity(scheduled.len());
    let mut removals = Vec::with_capacity(scheduled.len());
    for (_, id, effect, registration) in scheduled {
        let EffectKind::DelayedTrigger(delayed) = &effect.kind else {
            unreachable!("scheduled candidate stopped being a delayed trigger");
        };
        let RulesSource::Object(source) = &effect.source else {
            return Err(EngineFault::UnsupportedTriggerEffect);
        };
        let Some(controller) = effect.controller else {
            return Err(EngineFault::UnsupportedTriggerEffect);
        };
        let Some(mut ability) = query.pack.catalog().ability(delayed.ability).cloned() else {
            return Err(EngineFault::AbilityDefinition);
        };
        let captured = if vizier_content_magic::scheduled_exile_return::is_payload(
            query.pack.catalog(),
            &ability,
        ) {
            exile_receipt::retained(query, &effect.captured)?
        } else {
            registration.captures.read(query, &effect.captured)
        };
        if let Some(program) = registration.resolution.program() {
            ability.programs.resolution = Some(program);
        }
        observed.push(super::triggers::ObservedTrigger {
            address: query.address(),
            ability,
            source: source.clone(),
            controller,
            caused_by,
            captured,
        });
        removals.push(MagicEventKind::EffectRemoved {
            effect: id,
            before: Box::new(effect.clone()),
        });
    }

    super::created_watchers::next_steps(
        query,
        transition,
        caused_by,
        &mut observed,
        &mut removals,
    )?;

    Ok(BoundarySchedule { observed, removals })
}

pub(super) fn collect_boundary_triggers(
    query: RulesQuery<'_>,
    transition: &BoundaryTransition,
    caused_by: EventSeq,
    output: &mut Vec<super::triggers::ObservedTrigger>,
) -> Result<(), EngineFault> {
    if !query.has_effects() {
        return Ok(());
    }
    for (_, effect) in query.effects() {
        let EffectKind::DelayedTrigger(delayed) = &effect.kind else {
            continue;
        };
        let Some(registration) = boundary_registration(query, effect, delayed) else {
            continue;
        };
        if registration.recurrence != Recurrence::Recurring
            || effect.flow.is_some_and(|flow| flow != query.address().flow)
            || !registration.matches_effect(transition, effect, delayed)
            || !query.duration_active(&effect.duration)
            || (matches!(
                delayed.event_kind,
                NEXT_CONTROLLER_UPKEEP_SCHEDULE
                    | NEXT_ANY_UPKEEP_SCHEDULE
                    | NEXT_CAPTURED_CONTROLLER_UPKEEP_SCHEDULE
            ) && effect.created_at >= query.active_flow().turn.started_at
                && !transition.occurrences.iter().any(|occurrence| {
                    occurrence.edge == BoundaryEdge::Start
                        && occurrence.part == ScheduledPart::Step(StepKind::Upkeep)
                        && occurrence.turn > query.active_flow().turn.turn
                }))
        {
            continue;
        }
        let captured = registration.captures.read(query, &effect.captured);
        if captured.is_empty() {
            continue;
        }
        let Some(mut ability) = query.pack.catalog().ability(delayed.ability).cloned() else {
            return Err(EngineFault::AbilityDefinition);
        };
        let RulesSource::Object(source) = &effect.source else {
            return Err(EngineFault::UnsupportedTriggerEffect);
        };
        let Some(controller) = effect.controller else {
            return Err(EngineFault::UnsupportedTriggerEffect);
        };
        if let Some(program) = registration.resolution.program() {
            ability.programs.resolution = Some(program);
        }
        output.push(super::triggers::ObservedTrigger {
            address: query.address(),
            ability,
            source: source.clone(),
            controller,
            caused_by,
            captured,
        });
    }
    Ok(())
}

#[derive(Debug, Clone, Copy)]
struct DelayedTriggerRegistration {
    event_kind: RuleTag,
    boundary: BoundarySelector,
    resolution: DelayedResolution,
    captures: CapturePolicy,
    recurrence: Recurrence,
    controller: ControllerPredicate,
    order: u8,
}

impl DelayedTriggerRegistration {
    #[cfg(test)]
    fn matches_boundary(
        self,
        transition: &BoundaryTransition,
        controller: Option<PlayerId>,
    ) -> bool {
        self.boundary.matches(transition)
            && self
                .controller
                .matches_without_captures(controller, self.boundary.active_player(transition))
    }

    fn matches_effect(
        self,
        transition: &BoundaryTransition,
        effect: &EffectState,
        delayed: &DelayedTriggerEffect,
    ) -> bool {
        let turn_player = if delayed.cancellation_cost.is_some() {
            cancellation_payer(effect)
        } else {
            effect.controller
        };
        self.boundary.matches(transition)
            && self.controller.matches(
                &effect.captured,
                turn_player,
                self.boundary.active_player(transition),
            )
    }
}

pub(super) fn cancellation_payer(effect: &EffectState) -> Option<PlayerId> {
    let Some(TypedValue::Player(payer)) = effect.captured.last() else {
        return None;
    };
    Some(*payer)
}

#[derive(Debug, Clone, Copy)]
enum DelayedResolution {
    Catalog,
}

impl DelayedResolution {
    const fn program(self) -> Option<ProgramId> {
        match self {
            Self::Catalog => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Recurrence {
    Once,
    Recurring,
}

#[derive(Debug, Clone, Copy)]
enum ControllerPredicate {
    Any,
    ActivePlayer,
    TrailingCapturedController,
}

impl ControllerPredicate {
    #[cfg(test)]
    fn matches_without_captures(
        self,
        controller: Option<PlayerId>,
        active_player: Option<PlayerId>,
    ) -> bool {
        match self {
            Self::Any => true,
            Self::ActivePlayer => controller.is_some() && controller == active_player,
            Self::TrailingCapturedController => false,
        }
    }

    fn matches(
        self,
        captured: &[TypedValue],
        controller: Option<PlayerId>,
        active_player: Option<PlayerId>,
    ) -> bool {
        match self {
            Self::Any => true,
            Self::ActivePlayer => controller.is_some() && controller == active_player,
            Self::TrailingCapturedController => {
                let Some(TypedValue::Player(controller)) = captured.last() else {
                    return false;
                };
                Some(*controller) == active_player
            }
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct BoundarySelector {
    edge: BoundaryEdge,
    part: ScheduledPart,
    /// The second part that a main phase can be.
    or: Option<ScheduledPart>,
}

impl BoundarySelector {
    const fn start(part: ScheduledPart) -> Self {
        Self {
            edge: BoundaryEdge::Start,
            part,
            or: None,
        }
    }

    /// The boundary at whose start a schedule of this step fires.
    const fn of(step: ScheduleStep) -> Self {
        let step = match step {
            ScheduleStep::Upkeep => StepKind::Upkeep,
            ScheduleStep::EndOfCombat | ScheduleStep::ThisTurnEndOfCombat => StepKind::EndOfCombat,
            ScheduleStep::End
            | ScheduleStep::ThatTurnEnd
            | ScheduleStep::NextTurnEnd
            | ScheduleStep::CapturedPlayerNextTurnEnd => StepKind::End,
            ScheduleStep::Draw => StepKind::Draw,
            ScheduleStep::Cleanup => StepKind::Cleanup,
            ScheduleStep::ThisTurnMainPhase => {
                return Self {
                    edge: BoundaryEdge::Start,
                    part: ScheduledPart::Phase(PhaseKind::PrecombatMain),
                    or: Some(ScheduledPart::Phase(PhaseKind::PostcombatMain)),
                };
            }
        };
        Self::start(ScheduledPart::Step(step))
    }

    fn matches(self, transition: &BoundaryTransition) -> bool {
        self.occurrence(transition).is_some()
    }

    fn active_player(self, transition: &BoundaryTransition) -> Option<PlayerId> {
        self.occurrence(transition)
            .and_then(|occurrence| occurrence.active_player)
    }

    fn occurrence(
        self,
        transition: &BoundaryTransition,
    ) -> Option<super::boundary::BoundaryOccurrence> {
        transition.occurrences.iter().copied().find(|occurrence| {
            occurrence.edge == self.edge
                && (occurrence.part == self.part || Some(occurrence.part) == self.or)
        })
    }
}

#[derive(Debug, Clone, Copy)]
enum CapturePolicy {
    All,
    AllExceptTrailingController,
    LeadingValueAndLivePermanentObjects,
}

impl CapturePolicy {
    fn read(self, query: RulesQuery<'_>, captured: &[TypedValue]) -> Vec<TypedValue> {
        match self {
            Self::All => captured.to_vec(),
            Self::AllExceptTrailingController => captured
                .split_last()
                .filter(|(value, _)| matches!(value, TypedValue::Player(_)))
                .map_or_else(Vec::new, |(_, values)| values.to_vec()),
            Self::LeadingValueAndLivePermanentObjects => {
                let Some((identity, objects)) = captured.split_first() else {
                    return Vec::new();
                };
                let objects = objects.iter()
                .filter_map(|value| match value {
                    TypedValue::Object(reference @ ObjectReference::Live(object))
                        if query.object(*object).is_some_and(|state| {
                            matches!(&state.role, ObjectRole::Permanent(permanent) if !permanent.phased_out)
                        }) =>
                    {
                        Some(TypedValue::Object(reference.clone()))
                    }
                    _ => None,
                })
                .collect::<Vec<_>>();
                // An upkeep without a live candidate still triggers. Distinguish
                // an explicitly empty list from a truncated object capture.
                if objects.is_empty() {
                    return vec![identity.clone(), TypedValue::Integer(0.into())];
                }
                std::iter::once(identity.clone()).chain(objects).collect()
            }
        }
    }
}

const fn scheduled_registration(boundary: ScheduleBoundaryKind) -> DelayedTriggerRegistration {
    DelayedTriggerRegistration {
        event_kind: schedule_event_kind(boundary),
        boundary: BoundarySelector::of(boundary.step),
        resolution: DelayedResolution::Catalog,
        captures: CapturePolicy::All,
        recurrence: Recurrence::Once,
        controller: match boundary.player {
            None | Some(DurationPlayer::PermittedPlayer) => ControllerPredicate::Any,
            Some(DurationPlayer::EffectController) => ControllerPredicate::ActivePlayer,
        },
        order: 0,
    }
}

const fn captured_controller_schedule_registration(
    boundary: ScheduleBoundaryKind,
) -> DelayedTriggerRegistration {
    DelayedTriggerRegistration {
        event_kind: object_controller_schedule_event_kind(boundary),
        boundary: BoundarySelector::of(boundary.step),
        resolution: DelayedResolution::Catalog,
        captures: CapturePolicy::AllExceptTrailingController,
        recurrence: Recurrence::Once,
        controller: ControllerPredicate::TrailingCapturedController,
        order: 0,
    }
}

const REGISTRATIONS: [DelayedTriggerRegistration; 24] = [
    scheduled_registration(ScheduleBoundaryKind::any(ScheduleStep::ThisTurnMainPhase)),
    scheduled_registration(ScheduleBoundaryKind::controller(
        ScheduleStep::ThisTurnMainPhase,
    )),
    scheduled_registration(ScheduleBoundaryKind::any(ScheduleStep::Cleanup)),
    scheduled_registration(ScheduleBoundaryKind::controller(ScheduleStep::Cleanup)),
    captured_controller_schedule_registration(ScheduleBoundaryKind::any(ScheduleStep::Cleanup)),
    scheduled_registration(ScheduleBoundaryKind::controller(ScheduleStep::Upkeep)),
    scheduled_registration(ScheduleBoundaryKind::any(ScheduleStep::Upkeep)),
    scheduled_registration(ScheduleBoundaryKind::any(ScheduleStep::EndOfCombat)),
    scheduled_registration(ScheduleBoundaryKind::any(ScheduleStep::End)),
    scheduled_registration(ScheduleBoundaryKind::controller(ScheduleStep::Draw)),
    scheduled_registration(ScheduleBoundaryKind::any(ScheduleStep::Draw)),
    scheduled_registration(ScheduleBoundaryKind::controller(ScheduleStep::EndOfCombat)),
    scheduled_registration(ScheduleBoundaryKind::any(ScheduleStep::ThisTurnEndOfCombat)),
    scheduled_registration(ScheduleBoundaryKind::controller(
        ScheduleStep::ThisTurnEndOfCombat,
    )),
    scheduled_registration(ScheduleBoundaryKind::controller(ScheduleStep::End)),
    captured_controller_schedule_registration(ScheduleBoundaryKind::any(ScheduleStep::Upkeep)),
    captured_controller_schedule_registration(ScheduleBoundaryKind::any(ScheduleStep::EndOfCombat)),
    captured_controller_schedule_registration(ScheduleBoundaryKind::any(
        ScheduleStep::ThisTurnEndOfCombat,
    )),
    captured_controller_schedule_registration(ScheduleBoundaryKind::any(ScheduleStep::End)),
    captured_controller_schedule_registration(ScheduleBoundaryKind::any(ScheduleStep::Draw)),
    // A prevention shield's counter rider keeps its own event kind so the
    // shield's progress can find its marker among other end-step triggers.
    DelayedTriggerRegistration {
        event_kind: super::prevention::COUNTER_RIDER_SCHEDULE,
        boundary: BoundarySelector::start(ScheduledPart::Step(StepKind::End)),
        resolution: DelayedResolution::Catalog,
        captures: CapturePolicy::All,
        recurrence: Recurrence::Once,
        controller: ControllerPredicate::Any,
        order: 0,
    },
    DelayedTriggerRegistration {
        event_kind: super::epic::EPIC_SCHEDULE,
        boundary: BoundarySelector::start(ScheduledPart::Step(StepKind::Upkeep)),
        resolution: DelayedResolution::Catalog,
        captures: CapturePolicy::All,
        recurrence: Recurrence::Recurring,
        controller: ControllerPredicate::ActivePlayer,
        order: 0,
    },
    DelayedTriggerRegistration {
        event_kind: super::paradigm::PARADIGM_SCHEDULE,
        boundary: BoundarySelector::start(ScheduledPart::Phase(PhaseKind::PrecombatMain)),
        resolution: DelayedResolution::Catalog,
        captures: CapturePolicy::All,
        recurrence: Recurrence::Recurring,
        controller: ControllerPredicate::ActivePlayer,
        order: 0,
    },
    DelayedTriggerRegistration {
        event_kind: super::marked_land::COUNTER_CLEANUP_UPKEEP,
        boundary: BoundarySelector::start(ScheduledPart::Step(StepKind::Upkeep)),
        resolution: DelayedResolution::Catalog,
        captures: CapturePolicy::LeadingValueAndLivePermanentObjects,
        recurrence: Recurrence::Recurring,
        controller: ControllerPredicate::ActivePlayer,
        order: 0,
    },
];

fn boundary_registration(
    query: RulesQuery<'_>,
    effect: &EffectState,
    delayed: &DelayedTriggerEffect,
) -> Option<DelayedTriggerRegistration> {
    // The spell watcher and prevention rider retain the same stored native
    // tag. Only the rider observes the end step; qualify the watcher by the
    // complete producer that created its capture-free registration.
    if delayed.event_kind == CATALOG_SPELL_CAST_SCHEDULE
        && query
            .pack
            .catalog()
            .program(effect.program)
            .and_then(vizier_content_magic::scheduled_spell_cast_duration)
            .is_some()
    {
        return None;
    }
    registration(delayed.event_kind)
}

fn registration(event_kind: RuleTag) -> Option<DelayedTriggerRegistration> {
    REGISTRATIONS
        .iter()
        .copied()
        .find(|registration| registration.event_kind == event_kind)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use vizier_core::{MatchId, PlayerId};

    use super::*;
    use crate::game::boundary::{BoundaryEdge, BoundaryOccurrence};
    use crate::state::TurnId;

    #[test]
    fn waiting_turn_tags_are_registered_but_unknown_tags_are_not() {
        assert!(registered_event_kind(turn_gate::THAT_TURN_WAITS));
        assert!(registered_event_kind(turn_gate::NEXT_TURN_WAITS));
        assert!(registered_event_kind(turn_gate::PLAYER_TURN_WAITS));
        assert!(!registered_event_kind(RuleTag(999_999)));
    }

    #[test]
    fn delayed_trigger_registrations_have_unique_event_kinds() {
        crate::game::haunt::tests::assert_support();
        crate::game::soulbond::tests::assert_support();
        assert_eq!(
            REGISTRATIONS
                .iter()
                .map(|registration| registration.event_kind)
                .collect::<BTreeSet<_>>()
                .len(),
            REGISTRATIONS.len()
        );
        assert_spell_cast_delayed_registration_keeps_no_zone_subject_capture();
    }

    fn assert_spell_cast_delayed_registration_keeps_no_zone_subject_capture() {
        let cards = r#"{"oracle_id":"00000000-0000-4000-8000-000000000254","name":"Generic Mountain Titan","layout":"normal","mana_cost":"{4}{R}{R}","type_line":"Creature — Giant","oracle_text":"{1}{R}{R}: Until end of turn, whenever you cast a black spell, put a +1/+1 counter on this creature.","power":"3","toughness":"3"}"#;
        let pack = crate::CardPack::from_json_lines(cards).expect("delayed spell-cast pack");
        let definition = pack
            .id_for_oracle("00000000-0000-4000-8000-000000000254")
            .expect("titan definition");
        let engine = crate::MagicEngine::new_with_opening_hands(
            MatchId(*b"spell-delay-test"),
            [7; 32],
            pack,
            [
                (PlayerId(1), vec![definition]),
                (PlayerId(2), vec![definition]),
            ],
            1,
        )
        .expect("delayed spell-cast engine");
        let source =
            engine.objects_in(engine.location(crate::state::ZoneKind::Hand, Some(PlayerId(1))))[0];
        let primary = engine.pack.abilities(definition)[0];
        let event = triggered_program_event(
            engine.rules_query(),
            engine.state.effects().next_ids(1).expect("effect id")[0],
            ScheduledProgramContext {
                source: ObjectReference::Live(source),
                controller: PlayerId(1),
                provenance_program: primary.programs.resolution.expect("activation resolution"),
            },
            primary.id,
            &TargetRef::Object(source),
            vizier_rules::DurationKind::UntilEndOfTurn,
            &[],
        )
        .expect("spell-cast delayed registration");
        let MagicEventKind::EffectCreated(effect) = event else {
            panic!("delayed registration event");
        };
        let EffectKind::DelayedTrigger(trigger) = effect.kind else {
            panic!("delayed trigger effect");
        };
        assert_eq!(trigger.event_kind, CATALOG_SPELL_CAST_SCHEDULE);
        assert!(effect.captured.is_empty());
    }

    #[test]
    fn typed_schedule_boundaries_select_generic_delayed_trigger_registrations() {
        assert_eq!(
            schedule_event_kind(ScheduleBoundaryKind::any(
                vizier_rules::ScheduleStep::EndOfCombat
            )),
            UNTIL_END_OF_COMBAT_SCHEDULE
        );
        assert_eq!(
            schedule_event_kind(ScheduleBoundaryKind::any(vizier_rules::ScheduleStep::End)),
            NEXT_END_STEP_SCHEDULE
        );
        assert_eq!(
            schedule_event_kind(ScheduleBoundaryKind::controller(
                vizier_rules::ScheduleStep::Draw
            )),
            NEXT_DRAW_STEP_SCHEDULE
        );
        for event_kind in [
            UNTIL_END_OF_COMBAT_SCHEDULE,
            NEXT_END_STEP_SCHEDULE,
            NEXT_DRAW_STEP_SCHEDULE,
        ] {
            let registration = registration(event_kind).expect("generic schedule registration");
            assert!(matches!(
                registration.resolution,
                DelayedResolution::Catalog
            ));
            assert_eq!(registration.recurrence, Recurrence::Once);
        }
    }

    #[test]
    fn delayed_trigger_registrations_select_their_typed_step_boundaries() {
        let end_of_combat = transition_starting(StepKind::EndOfCombat);
        let end_step = transition_starting(StepKind::End);
        let draw_step = transition_starting(StepKind::Draw);
        let upkeep_step = transition_starting(StepKind::Upkeep);

        assert_eq!(
            matching_event_kinds(&end_of_combat),
            vec![
                RuleTag(35),
                RuleTag(603_011),
                RuleTag(603_017),
                RuleTag(603_018),
                RuleTag(603_021),
                RuleTag(603_022),
            ]
        );
        assert_eq!(
            matching_event_kinds(&end_step),
            vec![
                RuleTag(603_007),
                RuleTag(603_012),
                RuleTag(603_023),
                RuleTag(603_015),
            ]
        );
        assert_eq!(
            matching_event_kinds(&draw_step),
            vec![RuleTag(603_008), RuleTag(603_010), RuleTag(603_024)]
        );
        assert_eq!(
            matching_event_kinds(&upkeep_step),
            vec![
                RuleTag(603_013),
                RuleTag(603_014),
                RuleTag(603_020),
                super::super::epic::EPIC_SCHEDULE,
                RuleTag(503_122),
            ]
        );
    }

    #[test]
    fn scheduled_steps_and_player_scopes_are_independent() {
        for (boundary, event_kind) in [
            (ScheduleBoundaryKind::any(ScheduleStep::EndOfCombat), 35),
            (ScheduleBoundaryKind::any(ScheduleStep::End), 603_007),
            (
                ScheduleBoundaryKind::controller(ScheduleStep::Draw),
                603_008,
            ),
            (ScheduleBoundaryKind::any(ScheduleStep::Draw), 603_010),
            (
                ScheduleBoundaryKind::controller(ScheduleStep::EndOfCombat),
                603_011,
            ),
            (ScheduleBoundaryKind::controller(ScheduleStep::End), 603_012),
            (ScheduleBoundaryKind::any(ScheduleStep::Upkeep), 603_014),
            (
                ScheduleBoundaryKind::controller(ScheduleStep::Upkeep),
                603_013,
            ),
        ] {
            assert_eq!(schedule_event_kind(boundary), RuleTag(event_kind));
            let registration = registration(RuleTag(event_kind)).unwrap();
            for (step, scheduled) in [
                (StepKind::Draw, ScheduleStep::Draw),
                (StepKind::End, ScheduleStep::End),
                (StepKind::EndOfCombat, ScheduleStep::EndOfCombat),
                (StepKind::Upkeep, ScheduleStep::Upkeep),
            ] {
                for active in [PlayerId(1), PlayerId(2)] {
                    for edge in [BoundaryEdge::Start, BoundaryEdge::End] {
                        let transition = transition_at(edge, ScheduledPart::Step(step), 2, active);
                        assert_eq!(
                            registration.matches_boundary(&transition, Some(PlayerId(2))),
                            edge == BoundaryEdge::Start
                                && scheduled == boundary.step
                                && (boundary.player.is_none() || active == PlayerId(2)),
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn one_scheduled_resolution_selects_every_boundary_shape() {
        let same_resolution = DelayedResolution::Catalog;
        let player = PlayerId(2);
        let boundaries = [
            (
                BoundarySelector {
                    edge: BoundaryEdge::End,
                    part: ScheduledPart::Step(StepKind::Upkeep),
                    or: None,
                },
                transition_at(
                    BoundaryEdge::End,
                    ScheduledPart::Step(StepKind::Upkeep),
                    1,
                    player,
                ),
                ControllerPredicate::Any,
            ),
            (
                BoundarySelector {
                    edge: BoundaryEdge::End,
                    part: ScheduledPart::Phase(crate::state::PhaseKind::Beginning),
                    or: None,
                },
                transition_at(
                    BoundaryEdge::End,
                    ScheduledPart::Phase(crate::state::PhaseKind::Beginning),
                    1,
                    player,
                ),
                ControllerPredicate::Any,
            ),
            (
                BoundarySelector {
                    edge: BoundaryEdge::End,
                    part: ScheduledPart::Phase(crate::state::PhaseKind::Combat),
                    or: None,
                },
                transition_at(
                    BoundaryEdge::End,
                    ScheduledPart::Phase(crate::state::PhaseKind::Combat),
                    1,
                    player,
                ),
                ControllerPredicate::Any,
            ),
            (
                BoundarySelector::start(ScheduledPart::Step(StepKind::End)),
                transition_at(
                    BoundaryEdge::Start,
                    ScheduledPart::Step(StepKind::End),
                    1,
                    player,
                ),
                ControllerPredicate::Any,
            ),
            (
                BoundarySelector::start(ScheduledPart::Step(StepKind::Cleanup)),
                transition_at(
                    BoundaryEdge::Start,
                    ScheduledPart::Step(StepKind::Cleanup),
                    1,
                    player,
                ),
                ControllerPredicate::Any,
            ),
            (
                BoundarySelector::start(ScheduledPart::Step(StepKind::Upkeep)),
                transition_at(
                    BoundaryEdge::Start,
                    ScheduledPart::Step(StepKind::Upkeep),
                    2,
                    player,
                ),
                ControllerPredicate::ActivePlayer,
            ),
        ];

        for (index, (boundary, transition, controller)) in boundaries.into_iter().enumerate() {
            let registration = DelayedTriggerRegistration {
                event_kind: RuleTag(1_000 + u32::try_from(index).expect("bounded test index")),
                boundary,
                resolution: same_resolution,
                captures: CapturePolicy::All,
                recurrence: Recurrence::Once,
                controller,
                order: 0,
            };
            assert!(registration.resolution.program().is_none());
            assert!(registration.matches_boundary(&transition, Some(player)));
        }
    }

    #[test]
    fn player_boundary_waits_for_the_scheduled_controller() {
        let registration = DelayedTriggerRegistration {
            event_kind: RuleTag(1_100),
            boundary: BoundarySelector::start(ScheduledPart::Step(StepKind::Upkeep)),
            resolution: DelayedResolution::Catalog,
            captures: CapturePolicy::All,
            recurrence: Recurrence::Once,
            controller: ControllerPredicate::ActivePlayer,
            order: 0,
        };

        assert!(!registration.matches_boundary(
            &transition_at(
                BoundaryEdge::Start,
                ScheduledPart::Step(StepKind::Upkeep),
                2,
                PlayerId(1),
            ),
            Some(PlayerId(2)),
        ));
        assert!(registration.matches_boundary(
            &transition_at(
                BoundaryEdge::Start,
                ScheduledPart::Step(StepKind::Upkeep),
                3,
                PlayerId(2),
            ),
            Some(PlayerId(2)),
        ));
    }

    fn matching_event_kinds(transition: &BoundaryTransition) -> Vec<RuleTag> {
        REGISTRATIONS
            .iter()
            .filter(|registration| registration.boundary.matches(transition))
            .map(|registration| registration.event_kind)
            .collect()
    }

    fn transition_starting(step: StepKind) -> BoundaryTransition {
        transition_at(
            BoundaryEdge::Start,
            ScheduledPart::Step(step),
            1,
            PlayerId(1),
        )
    }

    fn transition_at(
        edge: BoundaryEdge,
        part: ScheduledPart,
        turn: u64,
        active_player: PlayerId,
    ) -> BoundaryTransition {
        BoundaryTransition {
            occurrences: smallvec::smallvec![BoundaryOccurrence {
                edge,
                part,
                turn: TurnId(turn),
                active_player: Some(active_player),
            }],
        }
    }
}
