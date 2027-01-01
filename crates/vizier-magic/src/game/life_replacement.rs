//! Replace a life gain only once, after its player chooses among applicable sources.

use std::collections::BTreeMap;

use vizier_content_magic::StaticRestriction;
use vizier_core::{ObjectId, PlayerId};

use super::command::{BoundaryPlan, faulted, rejected};
use super::commander_redirect::Interrupted;
use super::in_flight::{
    InFlightAction, InFlightStage, InFlightSubject, ObjectGroupSelection, RuleReplacementProposal,
};
use super::query::RulesQuery;
use super::{
    CommandRejection, EngineFault, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome,
    ObjectGroupChoiceKind, PendingReplacementOption, ReplacementChoiceKind,
};
use crate::state::{
    MagicEventKind, ObjectReference, ObjectRole, PlayerParticipation, RulesSource, ZoneKind,
};

pub(super) struct PendingOrder {
    pub proposal: RuleReplacementProposal,
    pub options: Vec<PendingReplacementOption>,
}

/// What a life gain becomes when a rule replaces it (rule 614.1a).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum GainOutcome {
    /// Draw that many cards.
    Draw,
    /// Lose that much life.
    Lose,
    /// Gain no life.
    Nothing,
}

const fn outcome_of(kind: ReplacementChoiceKind) -> Option<GainOutcome> {
    match kind {
        ReplacementChoiceKind::LifeGainWithDraw => Some(GainOutcome::Draw),
        ReplacementChoiceKind::LifeGainAsLoss => Some(GainOutcome::Lose),
        ReplacementChoiceKind::LifeGainPrevented => Some(GainOutcome::Nothing),
        ReplacementChoiceKind::SkipDraw
        | ReplacementChoiceKind::SkipTurn
        | ReplacementChoiceKind::DeathExile
        | ReplacementChoiceKind::DeathReturnToHand
        | ReplacementChoiceKind::DeathToLibrary
        | ReplacementChoiceKind::Regeneration
        | ReplacementChoiceKind::UmbraArmor
        | ReplacementChoiceKind::AuraIndestructible
        | ReplacementChoiceKind::DestructionRemoveDamage
        | ReplacementChoiceKind::ShieldCounter
        | ReplacementChoiceKind::CountMultiplied
        | ReplacementChoiceKind::CountIncreased
        | ReplacementChoiceKind::CountHalved
        | ReplacementChoiceKind::CopyAttachedTokens
        | ReplacementChoiceKind::MayCopyCreatureTokens
        | ReplacementChoiceKind::TokenCopyCreature
        | ReplacementChoiceKind::CountOfTokens => None,
    }
}

pub(super) fn plan<'a>(
    query: impl Into<RulesQuery<'a>>,
    plan: BoundaryPlan,
) -> Result<BoundaryPlan, EngineFault> {
    let query = query.into();
    let mut affected = BTreeMap::new();
    let cause =
        super::counter_actor::resolving_controller(query).or_else(|| starting(query, &plan));
    plan_with(query, plan, |query, player, _, _| {
        if let std::collections::btree_map::Entry::Vacant(entry) = affected.entry(player) {
            let outcome = if replaces_gain(query, player)? {
                Some(GainOutcome::Draw)
            } else {
                first_outcome(query, player, cause)?
            };
            entry.insert(outcome);
        }
        Ok(affected[&player])
    })
}

/// The controller of the spell or ability that this plan starts to resolve.
/// A preview of the first instruction is made before the state says that the
/// object resolves. Work: one pass over the events before the instruction.
fn starting(query: RulesQuery<'_>, plan: &BoundaryPlan) -> Option<PlayerId> {
    let object = plan.before.iter().find_map(|event| {
        if let MagicEventKind::StackResolvingChanged { after, .. } = event {
            *after
        } else {
            None
        }
    })?;
    query.controller(object)
}

pub(super) fn replaces_gain(query: RulesQuery<'_>, player: PlayerId) -> Result<bool, EngineFault> {
    super::loss::has_restriction(query, player, &StaticRestriction::ReplaceLifeGainWithDraw)
}

pub(super) fn plan_command(
    engine: &MagicEngine,
    source: &RulesSource,
    plan_value: BoundaryPlan,
) -> Result<(BoundaryPlan, Option<PendingOrder>), EngineFault> {
    let cursor = pending(engine);
    if (engine.in_flight.is_some() && cursor.is_none())
        || !matches!(source, RulesSource::Object(ObjectReference::Live(object))
            if pending_stack_object(engine) == Some(*object))
    {
        return Ok((plan(engine, plan_value)?, None));
    }

    let cause = pending_cause(engine);
    let mut candidates = BTreeMap::new();
    let mut order = None;
    // The order of count rules has its own answers in the same history.
    let mut retained = cursor
        .into_iter()
        .flat_map(|cursor| &cursor.rule_replacement_selections)
        .filter(|answer| matches!(answer.proposal, RuleReplacementProposal::LifeGain { .. }))
        .peekable();
    let plan = plan_with(
        engine.rules_query(),
        plan_value,
        |query, player, amount, occurrence| {
            if let std::collections::btree_map::Entry::Vacant(entry) = candidates.entry(player) {
                entry.insert(options(query, player, cause)?);
            }
            let options = &candidates[&player];
            let proposal = RuleReplacementProposal::LifeGain {
                player,
                amount,
                occurrence,
            };
            if retained
                .peek()
                .is_some_and(|answer| answer.proposal == proposal)
            {
                let answer = retained.next().expect("peeked life replacement answer");
                if !answer.is_valid()
                    || !options.iter().any(|option| {
                        answer.selected.is_some_and(|selected| {
                            selected.source == option.source && selected.kind == option.kind
                        })
                    })
                {
                    return Err(EngineFault::InvalidInFlightChoices);
                }
                return Ok(answer
                    .selected
                    .and_then(|selected| outcome_of(selected.kind)));
            } else if options.len() > 1 && order.is_none() {
                order = Some(PendingOrder {
                    proposal,
                    options: options.clone(),
                });
            }
            // A plan that waits for the order is discarded.
            Ok(options.first().and_then(|option| outcome_of(option.kind)))
        },
    )?;
    if retained.next().is_some() {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    Ok((plan, order))
}

/// A player draws in place of a lifelink gain: their own rule says so and no
/// rule of another player replaces the gain (rules 614.1a and 702.15b). The
/// gain from the damage is then left out (`damage_life_gain`).
pub(super) fn draws_instead(query: RulesQuery<'_>, player: PlayerId) -> Result<bool, EngineFault> {
    Ok(replaces_gain(query, player)?
        && super::life_gain_prohibition::gain_allowed(query, player)?
        && others_outcome(query, player)?.is_none())
}

/// The draws that replace these lifelink gains, one instruction for each
/// source. The gain itself is staged with the damage.
pub(super) fn lifelink_draws(
    query: RulesQuery<'_>,
    planned: &[super::damage_life_gain::PlannedLifelink],
) -> Result<Vec<super::draw::DrawInstruction>, EngineFault> {
    let mut draws = Vec::new();
    for &(player, amount) in planned.iter().flat_map(|damage| &damage.gains) {
        if draws_instead(query, player)? {
            draws.push(super::draw::DrawInstruction {
                player,
                count: amount.get(),
                observation: None,
            });
        }
    }
    Ok(draws)
}

fn plan_lifelink_draws(query: RulesQuery<'_>, plan: &mut BoundaryPlan) -> Result<(), EngineFault> {
    if plan.lifelink.is_some() {
        return Ok(());
    }
    let events = [&plan.before, &plan.middle, &plan.post_middle, &plan.after];
    let planned = super::damage_life_gain::planned(query, events.into_iter().flatten())?;
    let draws = lifelink_draws(query, &planned)?;
    plan.lifelink = Some(planned);
    if plan.ordered_draws.is_empty() {
        plan.draws.extend(draws);
    } else {
        plan.ordered_draws.extend(
            draws
                .into_iter()
                .map(crate::state::ResolutionMutation::Draw),
        );
    }
    Ok(())
}

fn plan_with(
    query: RulesQuery<'_>,
    mut plan: BoundaryPlan,
    mut conversion: impl FnMut(
        RulesQuery<'_>,
        PlayerId,
        i64,
        u32,
    ) -> Result<Option<GainOutcome>, EngineFault>,
) -> Result<BoundaryPlan, EngineFault> {
    plan_lifelink_draws(query, &mut plan)?;
    let game = query.address().game;
    if ![&plan.before, &plan.middle, &plan.post_middle, &plan.after]
        .into_iter()
        .flatten()
        .any(|event| {
            matches!(event, MagicEventKind::LifeChanged { game: event_game, before, after, .. }
            if *event_game == game && after != before)
        })
    {
        return Ok(plan);
    }
    let mut occurrence = 0_u32;
    // How far a replaced gain moves the later totals of its player.
    let mut shifts = BTreeMap::<PlayerId, i64>::new();
    for events in [
        &mut plan.before,
        &mut plan.middle,
        &mut plan.post_middle,
        &mut plan.after,
    ] {
        let mut retained = Vec::with_capacity(events.len());
        for mut event in events.drain(..) {
            if let MagicEventKind::LifeChanged {
                game: event_game,
                player,
                before,
                after,
            } = &mut event
                && *event_game == game
                && let Some(&shift) = shifts.get(player)
            {
                *before = shifted(*before, shift)?;
                *after = shifted(*after, shift)?;
            }
            if !super::life_gain_prohibition::allowed(query, &event)? {
                continue;
            }
            if let MagicEventKind::LifeChanged {
                game: event_game,
                player,
                before,
                after,
            } = &event
                && *event_game == game
                && after > before
            {
                let amount = after
                    .get()
                    .checked_sub(before.get())
                    .ok_or(EngineFault::LifeOverflow)?;
                let outcome = if query.player_is_playing(*player) {
                    conversion(query, *player, amount, occurrence)?
                } else {
                    None
                };
                occurrence = occurrence.checked_add(1).ok_or(EngineFault::LifeOverflow)?;
                if let Some(outcome) = outcome {
                    // The total that the player keeps in place of the gain.
                    let kept = match outcome {
                        GainOutcome::Draw => {
                            plan.draws.push(super::draw::DrawInstruction {
                                player: *player,
                                count: amount,
                                observation: None,
                            });
                            *before
                        }
                        GainOutcome::Nothing => *before,
                        GainOutcome::Lose => {
                            super::life_gain_prohibition::change(query, *player, *before, -amount)?
                                .unwrap_or(*before)
                        }
                    };
                    let shift = shifts.entry(*player).or_insert(0);
                    *shift = kept
                        .get()
                        .checked_sub(after.get())
                        .and_then(|change| shift.checked_add(change))
                        .ok_or(EngineFault::LifeOverflow)?;
                    if kept != *before {
                        retained.push(MagicEventKind::LifeChanged {
                            game,
                            player: *player,
                            before: *before,
                            after: kept,
                        });
                    }
                    continue;
                }
            }
            retained.push(event);
        }
        *events = retained;
    }
    Ok(plan)
}

fn shifted(
    total: vizier_core::CheckedI64,
    shift: i64,
) -> Result<vizier_core::CheckedI64, EngineFault> {
    total
        .get()
        .checked_add(shift)
        .map(Into::into)
        .ok_or(EngineFault::LifeOverflow)
}

/// What the rule of one permanent makes of a life gain of `player`, where the
/// permanent has another controller or speaks of each player. `cause` is the
/// controller of the spell or ability whose instruction gives the life; it
/// is empty for lifelink.
fn source_outcome(
    query: RulesQuery<'_>,
    source: ObjectId,
    player: PlayerId,
    cause: Option<PlayerId>,
) -> Result<Option<GainOutcome>, EngineFault> {
    if !query.pack.replaces_others_life_gain() {
        return Ok(None);
    }
    let Some(object) = query.object(source) else {
        return Ok(None);
    };
    let ObjectRole::Permanent(permanent) = &object.role else {
        return Ok(None);
    };
    if permanent.phased_out {
        return Ok(None);
    }
    let characteristics = query
        .current_characteristics_shared(source)
        .map_err(|_| EngineFault::Characteristics)?;
    let Some(controller) = characteristics.controller else {
        return Ok(None);
    };
    let opponent = query.players_are_opponents(controller, player);
    Ok(characteristics
        .abilities
        .iter()
        .filter_map(|ability| query.pack.catalog().ability(*ability))
        .flat_map(|ability| query.pack.ability_static_restrictions(ability))
        .find_map(|(_, restriction)| {
            if let StaticRestriction::ReplaceLifeGain {
                each_player,
                loses,
                own_effect,
            } = restriction
                && (*each_player || opponent)
                && (!*own_effect || cause == Some(player))
            {
                Some(if *loses {
                    GainOutcome::Lose
                } else {
                    GainOutcome::Nothing
                })
            } else {
                None
            }
        }))
}

/// The first rule of another player's permanent that replaces a lifelink
/// gain.
pub(super) fn others_outcome(
    query: RulesQuery<'_>,
    player: PlayerId,
) -> Result<Option<GainOutcome>, EngineFault> {
    first_outcome(query, player, None)
}

fn first_outcome(
    query: RulesQuery<'_>,
    player: PlayerId,
    cause: Option<PlayerId>,
) -> Result<Option<GainOutcome>, EngineFault> {
    if !query.pack.replaces_others_life_gain() {
        return Ok(None);
    }
    for &source in query.battlefield_ability_sources(query.location(ZoneKind::Battlefield, None)) {
        if let Some(outcome) = source_outcome(query, source, player, cause)? {
            return Ok(Some(outcome));
        }
    }
    Ok(None)
}

pub(in crate::game) fn has_order_choice(
    query: RulesQuery<'_>,
    player: PlayerId,
) -> Result<bool, EngineFault> {
    let cause = super::counter_actor::resolving_controller(query);
    options(query, player, cause).map(|options| options.len() > 1)
}

fn options(
    query: RulesQuery<'_>,
    player: PlayerId,
    cause: Option<PlayerId>,
) -> Result<Vec<PendingReplacementOption>, EngineFault> {
    let mut options = Vec::new();
    for &source in query.battlefield_ability_sources(query.location(ZoneKind::Battlefield, None)) {
        let kind = if super::loss::source_has_restriction(
            query,
            source,
            player,
            &StaticRestriction::ReplaceLifeGainWithDraw,
        )? {
            ReplacementChoiceKind::LifeGainWithDraw
        } else {
            match source_outcome(query, source, player, cause)? {
                Some(GainOutcome::Lose) => ReplacementChoiceKind::LifeGainAsLoss,
                Some(GainOutcome::Nothing) => ReplacementChoiceKind::LifeGainPrevented,
                Some(GainOutcome::Draw) | None => continue,
            }
        };
        let id =
            u32::try_from(options.len() + 1).map_err(|_| EngineFault::InvalidInFlightChoices)?;
        options.push(PendingReplacementOption {
            id,
            kind,
            source: Some(source),
            effect: None,
        });
    }
    Ok(options)
}

/// The controller of the spell or ability whose instructions a plan of the
/// pending stack object holds.
fn pending_cause(engine: &MagicEngine) -> Option<PlayerId> {
    pending_stack_object(engine).and_then(|object| engine.rules_query().controller(object))
}

pub(in crate::game) fn pending_stack_object(engine: &MagicEngine) -> Option<ObjectId> {
    let object = *engine.stack_objects().last()?;
    let role = &engine.rules_query().object(object)?.role;
    matches!(role, ObjectRole::Spell(_) | ObjectRole::StackAbility(_)).then_some(object)
}

pub(in crate::game) fn pending(engine: &MagicEngine) -> Option<&InFlightAction> {
    engine.in_flight.as_ref().filter(|cursor| {
        matches!(
            cursor.stage,
            InFlightStage::ReplacementChoice {
                proposal: RuleReplacementProposal::LifeGain { .. }
                    | RuleReplacementProposal::CountedEvent { .. }
                    | RuleReplacementProposal::TokenCreation { .. },
                ..
            }
        )
    })
}

/// The payment that the plan of the waiting order question moves.
pub(in crate::game) fn paid(engine: &MagicEngine) -> Option<ObjectGroupSelection> {
    pending(engine)?
        .object_group_selections
        .iter()
        .find(|selection| selection.choice.kind == ObjectGroupChoiceKind::CostPayment)
        .cloned()
}

/// The resolving object whose order question a departure interrupts, with the
/// command that resolves it and its answered payment. Nothing of the plan is
/// committed.
pub(super) fn interrupted(engine: &MagicEngine) -> Option<Interrupted> {
    let cursor = pending(engine)?;
    if cursor.subject != InFlightSubject::TurnBoundary {
        return None;
    }
    Some(Interrupted {
        meta: cursor.meta,
        object: pending_stack_object(engine)?,
        paid: paid(engine),
    })
}

pub(super) fn validate(
    engine: &MagicEngine,
    cursor: &InFlightAction,
    proposal: &RuleReplacementProposal,
    offered: &[PendingReplacementOption],
) -> Result<(), EngineFault> {
    let invalid = EngineFault::InvalidInFlightChoices;
    if let RuleReplacementProposal::TokenCreation {
        player, occurrence, ..
    } = proposal
    {
        return super::counted_replacement::validate_creation(
            engine,
            cursor,
            *player,
            *occurrence,
            offered,
        );
    }
    if let RuleReplacementProposal::CountedEvent { player, occurrence } = proposal {
        return super::counted_replacement::validate(engine, cursor, *player, *occurrence, offered);
    }
    let RuleReplacementProposal::LifeGain {
        player,
        amount,
        occurrence,
    } = proposal
    else {
        return Err(invalid);
    };
    let cause = pending_cause(engine);
    let expected = options(engine.rules_query(), *player, cause)?;
    if cursor.subject != InFlightSubject::TurnBoundary
        || cursor.evaluation.is_some()
        || pending_stack_object(engine).is_none()
        || *amount <= 0
        || cursor.decision_player != *player
        || offered.len() < 2
        || offered.len() != expected.len()
        || !expected.iter().all(|option| {
            offered
                .iter()
                .filter(|candidate| {
                    candidate.source == option.source && candidate.kind == option.kind
                })
                .count()
                == 1
        })
        || offered
            .iter()
            .enumerate()
            .any(|(index, option)| usize::try_from(option.id).ok() != Some(index + 1))
    {
        return Err(invalid);
    }
    let mut previous = None;
    for answer in &cursor.rule_replacement_selections {
        if matches!(
            answer.proposal,
            RuleReplacementProposal::CountedEvent { .. }
                | RuleReplacementProposal::TokenCreation { .. }
        ) {
            continue;
        }
        let RuleReplacementProposal::LifeGain {
            occurrence: index, ..
        } = answer.proposal
        else {
            return Err(invalid);
        };
        if !answer.is_valid() || index >= *occurrence || previous.is_some_and(|last| index <= last)
        {
            return Err(invalid);
        }
        previous = Some(index);
    }
    Ok(())
}

/// The ability on top of the stack that its controller answered before the
/// order question: it was accepted or its payment was chosen. Nothing of the
/// answer is committed, so the same resolution is planned again with that
/// answer (rule 608.2c).
pub(in crate::game) fn answered_again(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    paid: Option<ObjectGroupSelection>,
) -> Option<MagicOutcome> {
    if let Some(paid) = paid {
        return Some(super::resolution_object_payment::pay_again(
            engine, meta, object, paid,
        ));
    }
    let ability = match &engine.rules_query().object(object)?.role {
        ObjectRole::StackAbility(ability) => ability.as_ref().clone(),
        ObjectRole::Spell(_)
        | ObjectRole::ZoneCard
        | ObjectRole::Permanent(_)
        | ObjectRole::Emblem { .. }
        | ObjectRole::InherentAbility(_) => return None,
    };
    super::optional_resolution::choice(engine, object, &ability)?;
    Some(engine.resolve_stack_ability_optional_outcome(meta, object, true, None))
}

pub(super) fn suspend(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    proposal: RuleReplacementProposal,
    options: Vec<PendingReplacementOption>,
) -> MagicOutcome {
    let (RuleReplacementProposal::LifeGain { player, .. }
    | RuleReplacementProposal::CountedEvent { player, .. }
    | RuleReplacementProposal::TokenCreation { player, .. }) = proposal
    else {
        return faulted(EngineFault::DecisionRouting);
    };
    super::skip_replacement::suspend_initial(engine, meta, proposal, options, player)
}

pub(super) fn resume(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    command: MagicCommand,
) -> MagicOutcome {
    let MagicCommand::ChooseReplacement {
        decision_id,
        decision_revision,
        option,
    } = command
    else {
        return faulted(EngineFault::DecisionRouting);
    };
    let (key, stored) = match engine.stored_resume(meta, &command) {
        Ok(found) => found,
        Err(outcome) => return *outcome,
    };
    let (original_meta, original_command) = (stored.meta, stored.command.clone());
    if let Err(code) = engine.validate_meta(meta) {
        return rejected(code);
    }
    let Some(cursor) = pending(engine) else {
        return rejected(CommandRejection::NoPendingDecision);
    };
    let InFlightStage::ReplacementChoice { options, .. } = &cursor.stage else {
        return faulted(EngineFault::DecisionRouting);
    };
    let selected = options
        .iter()
        .copied()
        .find(|candidate| candidate.id == option);
    if selected.is_none()
        && !(option == 0
            && !options.is_empty()
            && options
                .iter()
                .all(|candidate| candidate.kind.optional_token_copy()))
    {
        return rejected(CommandRejection::IllegalObjectDecision);
    }
    if !cursor.matches_resume_meta(meta)
        || cursor.decision_player != meta.player
        || cursor.decision != decision_id
        || cursor.decision_revision != decision_revision
        || engine.validate_in_flight().is_err()
    {
        return rejected(CommandRejection::IllegalObjectDecision);
    }
    let before = engine.in_flight.clone();
    let cursor = engine
        .in_flight
        .as_mut()
        .expect("checked replacement stage");
    if let Err(error) = cursor.select_replacement(selected, None) {
        return faulted(error);
    }
    // The player whose pass began the resolution can have left the game since.
    let gone = engine
        .player(original_meta.player)
        .is_none_or(|player| !matches!(player.participation, PlayerParticipation::Playing));
    let object = pending_stack_object(engine);
    let paid = paid(engine);
    let accepted = if engine
        .in_flight
        .as_ref()
        .is_some_and(super::resolution_evaluation::token_order::active)
    {
        Some(super::resolution_evaluation::token_order::resume(
            engine,
            original_meta,
        ))
    } else {
        object.and_then(|object| answered_again(engine, original_meta, object, paid))
    };
    let outcome = match (accepted, object) {
        (Some(outcome), _) => outcome,
        (None, Some(object)) if gone => engine.resolve_top(original_meta, object),
        (None, Some(_) | None) => engine.execute(original_meta, &original_command),
    };
    if matches!(
        outcome,
        MagicOutcome::Rejected(_) | MagicOutcome::Faulted(_)
    ) {
        engine.in_flight = before;
    }
    engine.record_resumed_outcome(key, meta, command, outcome)
}

pub(super) fn clear_completed_cursor(engine: &mut MagicEngine) -> Option<InFlightAction> {
    pending(engine)?;
    engine.in_flight.take()
}
