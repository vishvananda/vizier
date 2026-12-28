use vizier_core::{ObjectId, PlayerId};
use vizier_rules::ActionKind;

use super::command::{BoundaryPlan, faulted, rejected};
use super::query::RulesQuery;
use super::{
    CommandRejection, EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome,
    PendingObjectChoiceDecision,
};
use crate::state::{
    Duration, EffectId, EffectKind, EffectState, MagicEventKind, ObjectReference, RuleQueryEffect,
    RuleQueryKind, RuleTag, RulesSource, StackChoices, TargetRef, TypedValue, ZoneKind,
};

#[path = "controlled_land_play.rs"]
pub(super) mod land;
#[path = "controlled_play_mana.rs"]
pub(super) mod mana;
#[path = "controlled_cast_retry.rs"]
pub(super) mod retry;

pub(super) const CONTROLLED_SPELL_RESOLUTION_AUTHORITY: RuleTag = RuleTag(51);

pub(super) fn gives_player_control(effect: &EffectState, player: PlayerId) -> bool {
    effect.controller == Some(player)
        && matches!(
            effect.kind,
            EffectKind::Query(RuleQueryEffect {
                query: CONTROLLED_SPELL_RESOLUTION_AUTHORITY,
                ..
            })
        )
}

#[derive(Clone, Copy)]
pub(super) struct InstructionContext {
    pub instruction_source: ObjectId,
    pub controller: PlayerId,
    pub player: PlayerId,
    pub program: vizier_content_magic::ProgramId,
}

pub(super) struct PreparedCast {
    pub source: RulesSource,
    pub priority_holder: PlayerId,
    pub plan: BoundaryPlan,
    pub state_based: bool,
    pub resume_discover: Option<(ObjectId, crate::state::ProgramEvaluation)>,
}

pub(super) fn prepare_cast(
    engine: &MagicEngine,
    object: ObjectId,
    casting_player: PlayerId,
    context: Option<InstructionContext>,
    mut source_plan: super::payment::ManaSourcePaymentPlan,
) -> Result<PreparedCast, EngineFault> {
    let mut after = Vec::new();
    let mut payment_prefix = source_plan.take_payment_prefix();
    let mut before = source_plan.mutations;
    let (source, priority_holder, state_based) = if let Some(context) = context {
        let successor = successor(object).ok_or(EngineFault::EffectIdentity)?;
        let mut ids = engine
            .state
            .effects()
            .next_ids_with_limit(1, super::MAXIMUM_LIVE_ARENA_ENTRIES)
            .map_err(|_| EngineFault::EffectIdentity)?;
        let owner = engine
            .owner(context.instruction_source)
            .ok_or(EngineFault::SpellOwner)?;
        source_plan
            .zone_change_batches
            .push(vec![super::adventure_layout::resolved_spell_move(
                engine,
                context.instruction_source,
                owner,
            )?]);
        let start = super::resolve::start_resolving(engine, context.instruction_source);
        if payment_prefix.is_empty() {
            before.insert(0, start);
        } else {
            payment_prefix.insert(0, super::command::InitialMutation::Events(vec![start]));
        }
        let knowledge_source =
            RulesSource::Object(ObjectReference::Live(context.instruction_source));
        if let Some(event) = super::knowledge::inspected_hand_mutation(
            engine,
            &knowledge_source,
            context.controller,
            context.player,
        )? {
            before.push(event);
        }
        after.push(super::resolve::stop_resolving(
            engine,
            context.instruction_source,
        ));
        after.push(resolution_control_event(
            engine.rules_query(),
            ids.remove(0),
            context,
            successor,
            context.program,
        ));
        (
            RulesSource::Object(ObjectReference::Live(context.instruction_source)),
            engine.priority_starter(),
            true,
        )
    } else {
        // The cast is part of the resolution of a madness or miracle trigger.
        // No player had priority, so the active player receives it next
        // (rules 117.3b, 608.2g).
        let resolving = super::madness::cast_source(engine, object, casting_player).is_some()
            || super::miracle::cast_source(engine, object, casting_player).is_some();
        (
            RulesSource::Object(ObjectReference::Live(object)),
            if resolving {
                engine.priority_starter()
            } else {
                casting_player
            },
            false,
        )
    };
    if super::resolution_evaluation::draw_cast::cast_context(engine, object, casting_player)
        .is_none()
    {
        after.push(engine.reset_priority_mutation(priority_holder));
    }
    Ok(PreparedCast {
        source,
        priority_holder,
        state_based,
        resume_discover: None,
        plan: BoundaryPlan {
            lifelink: None,
            reveal_grants: Vec::new(),
            payment_prefix,
            before,
            before_zone_change_batches: Vec::new(),
            middle: Vec::new(),
            middle_zone_change_batches: Vec::new(),
            post_middle: Vec::new(),
            conditional_zone_moves: Vec::new(),
            library_edits: Vec::new(),
            ordered_draws: Vec::new(),
            draws: Vec::new(),
            random_discards: Vec::new(),
            zone_change_batches: source_plan.zone_change_batches,
            post_zone_change_library_edits: Vec::new(),
            after,
            mana_activations: source_plan.mana_activations,
        },
    })
}

pub(super) fn resolve_spell(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    instruction_source: ObjectId,
    spell: &crate::state::SpellState,
    player: PlayerId,
) -> MagicOutcome {
    let candidates = engine
        .objects_in(engine.location(ZoneKind::Hand, Some(player)))
        .to_vec();
    if candidates.is_empty() {
        return finish_without_cast(engine, meta, instruction_source, spell.controller, player);
    }
    let in_flight = match super::in_flight::InFlightAction::for_spell_resolution_object_choice(
        &engine.state,
        meta,
        instruction_source,
        player,
        candidates.clone(),
    ) {
        Ok(value) => value,
        Err(error) => return faulted(error),
    };
    let pending = PendingObjectChoiceDecision {
        id: in_flight.decision,
        player,
        authority: spell.controller,
        source: instruction_source,
        expected_revision: in_flight.decision_revision,
        candidates,
    };
    engine.in_flight = Some(in_flight);
    MagicOutcome::SuspendedObjectChoice(pending)
}

pub(super) fn current_candidates<'a>(
    engine: impl Into<RulesQuery<'a>>,
    instruction_source: ObjectId,
) -> Option<Vec<ObjectId>> {
    current_choice(engine, instruction_source).map(|(_, _, candidates)| candidates)
}

pub(super) fn current_choice<'a>(
    engine: impl Into<RulesQuery<'a>>,
    instruction_source: ObjectId,
) -> Option<(PlayerId, PlayerId, Vec<ObjectId>)> {
    let engine = engine.into();
    let context = instruction_context_for_source(engine, instruction_source)?;
    Some((
        context.player,
        context.controller,
        engine
            .objects_in(engine.location(ZoneKind::Hand, Some(context.player)))
            .to_vec(),
    ))
}

pub(super) fn decision_player<'a>(
    engine: impl Into<RulesQuery<'a>>,
    instruction_source: ObjectId,
) -> Option<PlayerId> {
    Some(instruction_context_for_source(engine.into(), instruction_source)?.player)
}

pub(super) fn finish_choice(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    instruction_source: ObjectId,
    selected: Option<ObjectId>,
) -> MagicOutcome {
    let Some(context) = instruction_context_for_source(engine.rules_query(), instruction_source)
    else {
        return faulted(EngineFault::InvalidInFlightCursor);
    };
    let Some(object) = selected else {
        return rejected(CommandRejection::IllegalObjectDecision);
    };
    if !engine.object_in_player_region(object, ZoneKind::Hand, context.player) {
        return rejected(CommandRejection::IllegalObjectDecision);
    }
    let Some(definition) = engine.card_definition(object) else {
        return finish_without_cast(
            engine,
            meta,
            context.instruction_source,
            context.controller,
            context.player,
        );
    };
    if engine.pack.is_land(definition) {
        return land::choose(engine, meta, context, object, definition);
    }
    if !engine.card_casting_restrictions_allow(context.player, definition, None)
        || !engine
            .original_expansion_action_allowed(definition)
            .unwrap_or(false)
    {
        return finish_without_cast(
            engine,
            meta,
            context.instruction_source,
            context.controller,
            context.player,
        );
    }
    let split = engine.pack.split_halves(definition).is_some();
    let payable = if split {
        !engine.split_cast_modes(object, context.player).is_empty()
    } else {
        cast_has_completion(engine, object, context.player)
    };
    if !payable {
        return finish_without_cast(
            engine,
            meta,
            context.instruction_source,
            context.controller,
            context.player,
        );
    }
    if split {
        return engine.suspend_for_split_half(meta, object);
    }
    let subject = super::in_flight::InFlightSubject::Cast(object);
    let modal = engine
        .spell_ability(object)
        .and_then(|ability| ability.mode_choice.as_ref())
        .is_some();
    if engine.subject_has_variable_cost(subject) {
        return if modal {
            engine.suspend_for_modes(meta, object)
        } else {
            engine.suspend_for_variables(meta, object)
        };
    }
    if modal {
        return engine.suspend_for_modes(meta, object);
    }
    let target_groups = engine.legal_target_groups_for_subject(subject);
    if target_groups.is_empty() {
        return if engine.subject_cost_is_free(context.player, subject, &StackChoices::default())
            && !engine.subject_requires_cost_choice(subject)
        {
            engine.finish_cast(meta, object, &StackChoices::default())
        } else {
            engine.suspend_for_payment(meta, object, &StackChoices::default())
        };
    }
    engine.suspend_for_target(meta, subject, &target_groups)
}

pub(super) fn cast_has_completion(
    engine: &MagicEngine,
    object: ObjectId,
    player: PlayerId,
) -> bool {
    let subject = super::in_flight::InFlightSubject::Cast(object);
    let modal = engine
        .spell_ability(object)
        .and_then(|ability| ability.mode_choice.as_ref())
        .is_some();
    let targets_available = if modal {
        engine.modal_ability_has_completion(subject)
    } else {
        super::actions::target_groups_have_completion(
            &engine.legal_target_groups_for_subject(subject),
        )
    };
    targets_available
        && if engine.subject_has_variable_cost(subject) {
            engine
                .payable_x_range(player, object)
                .is_ok_and(|range| range.is_some())
        } else {
            let default = StackChoices::default();
            let choices = engine
                .in_flight
                .as_ref()
                .filter(|cursor| cursor.subject == subject)
                .map_or(&default, |cursor| &cursor.cast_choices);
            engine.additional_costs_have_completion(player, subject, choices)
                && engine.subject_can_pay(player, subject, choices)
        }
}

pub(super) fn instruction_context(
    engine: &MagicEngine,
    chosen: ObjectId,
) -> Option<InstructionContext> {
    let instruction_source = engine.stack_objects().last().copied()?;
    let context = instruction_context_for_source(engine.rules_query(), instruction_source)?;
    engine
        .object_in_player_region(chosen, ZoneKind::Hand, context.player)
        .then_some(context)
}

pub(super) fn is_instructed_cast(
    engine: &MagicEngine,
    subject: super::in_flight::InFlightSubject,
) -> bool {
    matches!(subject, super::in_flight::InFlightSubject::Cast(object)
        | super::in_flight::InFlightSubject::CastBack(object)
        if instruction_context(engine, object).is_some())
}

pub(super) fn cast_authority(
    engine: &MagicEngine,
    subject: super::in_flight::InFlightSubject,
    player: PlayerId,
) -> Option<PlayerId> {
    let (super::in_flight::InFlightSubject::Cast(object)
    | super::in_flight::InFlightSubject::CastBack(object)) = subject
    else {
        return None;
    };
    let context = instruction_context(engine, object)?;
    (context.player == player).then_some(context.controller)
}

pub(super) fn mana_source_allowed(
    engine: &MagicEngine,
    subject: super::in_flight::InFlightSubject,
    source: ObjectId,
) -> bool {
    !is_instructed_cast(engine, subject)
        || engine
            .object_has_permanent_type(source, vizier_content_magic::PermanentType::Land)
            .unwrap_or(false)
}

pub(super) fn special_mana_sources(
    engine: &MagicEngine,
    in_flight: &super::in_flight::InFlightAction,
) -> Vec<EffectId> {
    if in_flight.address != engine.state.active_flow_address()
        || is_instructed_cast(engine, in_flight.subject)
    {
        Vec::new()
    } else {
        super::life_paid_mana::payment_sources(
            engine,
            in_flight.decision_player,
            &in_flight.activated_special_mana,
        )
    }
}

#[inline]
pub(super) fn decision_authority(engine: &MagicEngine, subject: PlayerId) -> Option<PlayerId> {
    if engine.in_flight.is_none() && engine.active_flow().stack.live_resolving().is_none() {
        return None;
    }
    decision_authority_slow(engine, subject)
}

#[cold]
#[inline(never)]
fn decision_authority_slow(engine: &MagicEngine, subject: PlayerId) -> Option<PlayerId> {
    let query = engine.rules_query();
    let in_flight = engine
        .in_flight
        .as_ref()
        .filter(|pending| pending.address == query.address());
    if let Some(in_flight) = in_flight
        && in_flight.decision_player == subject
    {
        match in_flight.subject {
            super::in_flight::InFlightSubject::ResolutionSpell(instruction_source) => {
                if let Some(context) = instruction_context_for_source(query, instruction_source)
                    && context.player == subject
                {
                    return Some(context.controller);
                }
            }
            super::in_flight::InFlightSubject::Cast(chosen)
            | super::in_flight::InFlightSubject::CastBack(chosen)
            | super::in_flight::InFlightSubject::PlayLand(chosen) => {
                if let Some(context) = instruction_context(engine, chosen)
                    && context.player == subject
                {
                    return Some(context.controller);
                }
            }
            super::in_flight::InFlightSubject::TurnUntap(_) => {
                return Some(engine.untap_authority(subject));
            }
            super::in_flight::InFlightSubject::ActivatedAbility(_)
            | super::in_flight::InFlightSubject::ResolutionAbility(_)
            | super::in_flight::InFlightSubject::SpecialAction(_)
            | super::in_flight::InFlightSubject::CombatDamage
            | super::in_flight::InFlightSubject::CombatDamageAssignment
            | super::in_flight::InFlightSubject::CombatDeclaration
            | super::in_flight::InFlightSubject::ReturnEntry(_)
            | super::in_flight::InFlightSubject::TurnBoundary
            | super::in_flight::InFlightSubject::TriggerPlacement(_)
            | super::in_flight::InFlightSubject::OpeningHand => {}
        }
    }
    let resolving = match in_flight.map(|in_flight| in_flight.subject) {
        Some(super::in_flight::InFlightSubject::ResolutionSpell(object)) => Some(object),
        _ => engine.active_flow().stack.live_resolving(),
    }?;
    resolving_spell_authority(query, subject, resolving)
}

pub(super) fn resolving_spell_authority<'a>(
    engine: impl Into<RulesQuery<'a>>,
    subject: PlayerId,
    spell: ObjectId,
) -> Option<PlayerId> {
    let engine = engine.into();
    engine.player(subject)?;
    engine.stack_spell(spell)?;
    engine.effects().find_map(|(_, effect)| {
        let (reference, controller) = authority_effect(engine, effect, subject)?;
        engine
            .object_reference_matches(reference, spell)
            .then_some(controller)
    })
}

fn authority_effect<'a>(
    engine: RulesQuery<'_>,
    effect: &'a EffectState,
    subject: PlayerId,
) -> Option<(&'a ObjectReference, PlayerId)> {
    if !matches!(
        effect.kind,
        EffectKind::Query(RuleQueryEffect {
            kind: RuleQueryKind::Permission,
            query: CONTROLLED_SPELL_RESOLUTION_AUTHORITY,
            ..
        })
    ) || effect
        .flow
        .is_some_and(|flow| flow != engine.address().flow)
        || !engine.duration_active(&effect.duration)
        || effect.captured.first() != Some(&TypedValue::Player(subject))
    {
        return None;
    }
    let Duration::WhileSource(reference) = &effect.duration else {
        return None;
    };
    Some((reference, effect.controller?))
}

impl MagicEngine {
    /// The live instruction that authorizes this exact restored spell cast.
    #[doc(hidden)]
    #[must_use]
    pub fn controlled_spell_cast_instruction_source(&self, card: ObjectId) -> Option<ObjectId> {
        use super::in_flight::{InFlightStage, InFlightSubject};
        let cursor = self.in_flight.as_ref()?;
        if cursor.subject != InFlightSubject::Cast(card)
            || !matches!(
                cursor.stage,
                InFlightStage::Modes { .. }
                    | InFlightStage::Variables { .. }
                    | InFlightStage::Targets { .. }
                    | InFlightStage::Payment(_)
            )
            || self.pack.is_land(self.card_definition(card)?)
        {
            return None;
        }
        let context = instruction_context(self, card)?;
        (context.player == cursor.decision_player).then_some(context.instruction_source)
    }

    /// The resolving object whose evaluated program offered this card, while
    /// its player announces it.
    #[must_use]
    pub fn evaluated_cast_instruction_source(&self, card: ObjectId) -> Option<ObjectId> {
        let cursor = self.in_flight.as_ref()?;
        if cursor.subject != super::in_flight::InFlightSubject::Cast(card) {
            return None;
        }
        super::resolution_evaluation::draw_cast::cast_context(self, card, cursor.decision_player)
    }

    /// Control effects waiting for a live spell to resolve, oldest first.
    #[must_use]
    pub fn pending_spell_resolution_controllers(&self, subject: PlayerId) -> Option<Vec<PlayerId>> {
        let query = self.rules_query();
        query.player(subject)?;
        let mut controllers = query
            .effects()
            .filter_map(|(id, effect)| {
                let (reference, controller) = authority_effect(query, effect, subject)?;
                let ObjectReference::Live(spell) = *reference else {
                    return None;
                };
                query.stack_spell(spell)?;
                Some((effect.created_at, id, controller))
            })
            .collect::<Vec<_>>();
        controllers.sort_unstable();
        Some(
            controllers
                .into_iter()
                .map(|(_, _, controller)| controller)
                .collect(),
        )
    }
}

pub(super) fn resolution_control_event(
    engine: RulesQuery<'_>,
    id: EffectId,
    context: InstructionContext,
    chosen_spell: ObjectId,
    program: vizier_content_magic::ProgramId,
) -> MagicEventKind {
    MagicEventKind::EffectCreated(Box::new(EffectState {
        id,
        game: engine.address().game,
        flow: Some(engine.active_flow_id()),
        source: RulesSource::Rule(CONTROLLED_SPELL_RESOLUTION_AUTHORITY),
        controller: Some(context.controller),
        created_at: engine.next_timestamp(),
        duration: Duration::WhileSource(ObjectReference::Live(chosen_spell)),
        program,
        kind: EffectKind::Query(RuleQueryEffect {
            kind: RuleQueryKind::Permission,
            query: CONTROLLED_SPELL_RESOLUTION_AUTHORITY,
            predicate: None,
            priority: 0,
        }),
        captured: vec![TypedValue::Player(context.player)],
    }))
}

pub(super) fn successor(object: ObjectId) -> Option<ObjectId> {
    object
        .generation
        .checked_add(1)
        .map(|generation| ObjectId::from_parts(object.slot, generation))
}

fn instruction_context_for_source(
    engine: RulesQuery<'_>,
    instruction_source: ObjectId,
) -> Option<InstructionContext> {
    let spell = engine.stack_spell(instruction_source)?;
    let ability = engine.spell_ability(instruction_source)?;
    if !super::ordered_zones::definition_has_action(
        engine.pack,
        ability,
        ActionKind::ControlPlayerToPlayChosenHandCard,
    ) {
        return None;
    }
    let player = spell
        .choices
        .target_groups
        .iter()
        .flat_map(|group| &group.targets)
        .find_map(|target| match target {
            TargetRef::Player(player) => Some(*player),
            TargetRef::Object(_) | TargetRef::Team(_) => None,
        })?;
    engine.player(player)?;
    Some(InstructionContext {
        instruction_source,
        controller: spell.controller,
        player,
        program: spell.program,
    })
}

fn finish_without_cast(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    instruction_source: ObjectId,
    controller: PlayerId,
    player: PlayerId,
) -> MagicOutcome {
    finish_with_play(
        engine,
        meta,
        instruction_source,
        controller,
        player,
        Vec::new(),
    )
}

fn finish_with_play(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    instruction_source: ObjectId,
    controller: PlayerId,
    player: PlayerId,
    events: Vec<MagicEventKind>,
) -> MagicOutcome {
    let mutations = match opening_events(engine, instruction_source, controller, player) {
        Ok(mutations) => mutations,
        Err(error) => return faulted(error),
    };
    engine.finish_instant_with_middle(
        meta,
        instruction_source,
        super::resolve::InstantResolutionEffects {
            mutations,
            ..super::resolve::InstantResolutionEffects::default()
        },
        events,
    )
}

/// What happens first when the resolution of an instruction finishes.
fn opening_events(
    engine: &MagicEngine,
    instruction_source: ObjectId,
    controller: PlayerId,
    player: PlayerId,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let source = RulesSource::Object(ObjectReference::Live(instruction_source));
    let mut events = vec![super::resolve::start_resolving(engine, instruction_source)];
    events.extend(super::knowledge::inspected_hand_mutation(
        engine.rules_query(),
        &source,
        controller,
        player,
    )?);
    Ok(events)
}
