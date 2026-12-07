//! Replace a life gain only once, after its player chooses among applicable sources.

use std::collections::BTreeMap;

use vizier_content_magic::StaticRestriction;
use vizier_core::{ObjectId, PlayerId};

use super::command::{BoundaryPlan, faulted, rejected};
use super::in_flight::{InFlightAction, InFlightStage, InFlightSubject, RuleReplacementProposal};
use super::query::RulesQuery;
use super::{
    CommandRejection, EngineFault, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome,
    PendingReplacementOption, ReplacementChoiceKind,
};
use crate::state::{MagicEventKind, ObjectReference, ObjectRole, RulesSource, ZoneKind};

pub(super) struct PendingOrder {
    pub proposal: RuleReplacementProposal,
    pub options: Vec<PendingReplacementOption>,
}

pub(super) fn plan<'a>(
    query: impl Into<RulesQuery<'a>>,
    plan: BoundaryPlan,
) -> Result<BoundaryPlan, EngineFault> {
    let mut affected = BTreeMap::new();
    plan_with(query.into(), plan, |query, player, _, _| {
        if let std::collections::btree_map::Entry::Vacant(entry) = affected.entry(player) {
            entry.insert(replaces_gain(query, player)?);
        }
        Ok(affected[&player])
    })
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

    let mut candidates = BTreeMap::new();
    let mut order = None;
    let mut retained = cursor
        .into_iter()
        .flat_map(|cursor| &cursor.rule_replacement_selections)
        .peekable();
    let plan = plan_with(
        engine.rules_query(),
        plan_value,
        |query, player, amount, occurrence| {
            if let std::collections::btree_map::Entry::Vacant(entry) = candidates.entry(player) {
                entry.insert(options(query, player)?);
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
                        answer
                            .selected
                            .is_some_and(|selected| selected.source == option.source)
                    })
                {
                    return Err(EngineFault::InvalidInFlightChoices);
                }
            } else if options.len() > 1 && order.is_none() {
                order = Some(PendingOrder {
                    proposal,
                    options: options.clone(),
                });
            }
            Ok(!options.is_empty())
        },
    )?;
    if retained.next().is_some() {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    Ok((plan, order))
}

fn plan_with(
    query: RulesQuery<'_>,
    mut plan: BoundaryPlan,
    mut conversion: impl FnMut(RulesQuery<'_>, PlayerId, i64, u32) -> Result<bool, EngineFault>,
) -> Result<BoundaryPlan, EngineFault> {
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
    for events in [
        &mut plan.before,
        &mut plan.middle,
        &mut plan.post_middle,
        &mut plan.after,
    ] {
        let mut retained = Vec::with_capacity(events.len());
        for event in events.drain(..) {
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
                let replaced = query.player_is_playing(*player)
                    && conversion(query, *player, amount, occurrence)?;
                occurrence = occurrence.checked_add(1).ok_or(EngineFault::LifeOverflow)?;
                if replaced {
                    plan.draws.push(super::draw::DrawInstruction {
                        player: *player,
                        count: amount,
                        observation: None,
                    });
                    continue;
                }
            }
            retained.push(event);
        }
        *events = retained;
    }
    Ok(plan)
}

pub(in crate::game) fn has_order_choice(
    query: RulesQuery<'_>,
    player: PlayerId,
) -> Result<bool, EngineFault> {
    options(query, player).map(|options| options.len() > 1)
}

fn options(
    query: RulesQuery<'_>,
    player: PlayerId,
) -> Result<Vec<PendingReplacementOption>, EngineFault> {
    let mut options = Vec::new();
    for &source in query.objects_in(query.location(ZoneKind::Battlefield, None)) {
        if super::loss::source_has_restriction(
            query,
            source,
            player,
            &StaticRestriction::ReplaceLifeGainWithDraw,
        )? {
            let id = u32::try_from(options.len() + 1)
                .map_err(|_| EngineFault::InvalidInFlightChoices)?;
            options.push(PendingReplacementOption {
                id,
                kind: ReplacementChoiceKind::LifeGainWithDraw,
                source: Some(source),
                effect: None,
            });
        }
    }
    Ok(options)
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
                proposal: RuleReplacementProposal::LifeGain { .. },
                ..
            }
        )
    })
}

pub(super) fn validate(
    engine: &MagicEngine,
    cursor: &InFlightAction,
    proposal: &RuleReplacementProposal,
    offered: &[PendingReplacementOption],
) -> Result<(), EngineFault> {
    let invalid = EngineFault::InvalidInFlightChoices;
    let RuleReplacementProposal::LifeGain {
        player,
        amount,
        occurrence,
    } = proposal
    else {
        return Err(invalid);
    };
    let expected = options(engine.rules_query(), *player)?;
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

pub(super) fn suspend(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    proposal: RuleReplacementProposal,
    options: Vec<PendingReplacementOption>,
) -> MagicOutcome {
    let RuleReplacementProposal::LifeGain { player, .. } = proposal else {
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
    let Some(selected) = options
        .iter()
        .copied()
        .find(|candidate| candidate.id == option)
    else {
        return rejected(CommandRejection::IllegalObjectDecision);
    };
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
    if let Err(error) = cursor.select_replacement(Some(selected), None) {
        return faulted(error);
    }
    let outcome = engine.execute(original_meta, &original_command);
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
