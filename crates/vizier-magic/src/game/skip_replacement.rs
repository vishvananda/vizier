use std::collections::BTreeSet;

use vizier_content_magic::StaticRestriction;
use vizier_core::{ObjectId, PlayerId};

use super::command::InitialMutation;
use super::command::{BoundaryPlan, faulted, rejected};
use super::draw_replacement_rules::{self as draw_rules, DrawRuleKind};
use super::in_flight::{
    InFlightAction, InFlightStage, InFlightSubject, ObjectGroupSelection, RuleReplacementProposal,
    RuleReplacementSelection,
};
use super::{
    CommandRejection, EngineFault, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome,
    PendingReplacementDecision, PendingReplacementOption, ReplacementChoiceKind,
};

#[path = "skip_replacement_draw_denial.rs"]
mod draw_denial;
use crate::state::{
    Duration, EffectKind, EffectState, MagicEventKind, ObjectReference, ObjectRole,
    RegionPlacement, RuleQueryEffect, RuleQueryKind, RuleTag, RulesSource, TypedValue,
    ZoneChangeRequest, ZoneKind, duration_active,
};
use draw_denial::{DenialAnswer, DenialOffer, DenialProgress, RevealedDrawDenial};

pub(super) const ISLAND_SANCTUARY_ATTACK_RESTRICTION: RuleTag = RuleTag(49);

pub(super) enum DrawReplacementPlan {
    Complete(Box<BoundaryPlan>),
    Choice {
        proposal: RuleReplacementProposal,
        options: Vec<PendingReplacementOption>,
    },
}

enum DrawStep {
    Kept(crate::state::DrawInstruction),
    Denied(RevealedDrawDenial, vizier_core::PlayerId, Option<ObjectId>),
    Skipped(ObjectId),
    Dredged(Vec<InitialMutation>),
}

/// What a turn boundary has been told so far: the skips chosen, in order,
/// and the cleanup discard.
///
/// Both live on the decision cursor, and planning the boundary needs both.
/// The cleanup discard used to be read from the installed cursor while the
/// skips were passed in, so a resume that had taken its cursor out to answer
/// it planned a cleanup nobody had chosen yet, and faulted: an optional or
/// limited untap answered after a cleanup discard. Passing the cursor's
/// answers together makes a detached cursor plan the same turn as an
/// installed one.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct TurnAnswers<'a> {
    pub(super) replacements: &'a [RuleReplacementSelection],
    pub(super) cleanup: &'a [ObjectGroupSelection],
}

impl<'a> TurnAnswers<'a> {
    /// What `cursor` has been told, or nothing when no decision is open.
    pub(super) fn of(cursor: Option<&'a InFlightAction>) -> Self {
        cursor.map_or_else(Self::default, |cursor| Self {
            replacements: &cursor.rule_replacement_selections,
            cleanup: &cursor.object_group_selections,
        })
    }
}

pub(super) fn begin_turn(engine: &mut MagicEngine, meta: MagicCommandMeta) -> MagicOutcome {
    let answers = TurnAnswers {
        replacements: &[],
        ..TurnAnswers::of(engine.in_flight.as_ref())
    };
    match turn_progress(engine, answers) {
        Ok(TurnReplacementProgress::Complete {
            skipped_sources,
            advance,
        }) => engine.finish_turn_replacements(meta, &skipped_sources, advance),
        Ok(TurnReplacementProgress::Choice { proposal, options }) => {
            let player = proposal_player(&proposal);
            suspend_initial(engine, meta, proposal, options, player)
        }
        Err(error) => faulted(error),
    }
}

pub(super) fn resume(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    command: MagicCommand,
) -> MagicOutcome {
    if engine.in_flight.as_ref().is_some_and(|cursor| {
        matches!(
            cursor.stage,
            InFlightStage::ReplacementChoice {
                proposal: RuleReplacementProposal::Destruction { .. },
                ..
            }
        )
    }) {
        if engine
            .in_flight
            .as_ref()
            .is_some_and(|cursor| cursor.subject == InFlightSubject::TurnBoundary)
        {
            return super::state_based_protection::resume(engine, meta, command);
        }
        return super::resolution_evaluation::destruction::resume_bound(engine, meta, command);
    }
    if super::state_based_death_choice::pending(engine).is_some() {
        return super::state_based_death_choice::resume(engine, meta, command);
    }
    if super::life_replacement::pending(engine).is_some() {
        return super::life_replacement::resume(engine, meta, command);
    }
    if engine.in_flight.as_ref().is_some_and(|in_flight| {
        matches!(
            in_flight.stage,
            InFlightStage::ReplacementChoice {
                proposal: RuleReplacementProposal::Draw { .. },
                ..
            }
        )
    }) {
        return resume_draw(engine, meta, command);
    }
    resume_turn(engine, meta, command)
}

fn resume_turn(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    command: MagicCommand,
) -> MagicOutcome {
    let MagicCommand::ChooseReplacement {
        decision_id,
        decision_revision,
        option: option_id,
    } = command
    else {
        return faulted(EngineFault::DecisionRouting);
    };
    let (key, _) = match engine.stored_resume(meta, &command) {
        Ok(found) => found,
        Err(outcome) => return *outcome,
    };
    if let Err(code) = engine.validate_meta(meta) {
        return rejected(code);
    }
    let Some(in_flight) = engine.in_flight.as_ref() else {
        return rejected(CommandRejection::NoPendingDecision);
    };
    let InFlightStage::ReplacementChoice { proposal, options } = &in_flight.stage else {
        return rejected(CommandRejection::IllegalObjectDecision);
    };
    let current = turn_progress(engine, TurnAnswers::of(Some(in_flight)));
    let current_matches = matches!(
        &current,
        Ok(TurnReplacementProgress::Choice {
            proposal: expected,
            options: expected_options,
        }) if expected == proposal && expected_options == options
    );
    let selected = if option_id == 0 {
        None
    } else {
        options
            .iter()
            .copied()
            .find(|option| option.id == option_id)
    };
    if !in_flight.matches_resume_meta(meta)
        || in_flight.decision_player != meta.player
        || in_flight.decision != decision_id
        || in_flight.decision_revision != decision_revision
        || in_flight.validate_fence_in(engine).is_err()
        || !current_matches
        || option_id != 0 && selected.is_none()
    {
        return rejected(CommandRejection::IllegalObjectDecision);
    }
    let mut cursor = engine.in_flight.take().expect("validated replacement");
    if let Err(error) = cursor.select_replacement(selected, None) {
        engine.in_flight = Some(cursor);
        return faulted(error);
    }
    engine.in_flight = Some(cursor);
    let outcome = {
        match turn_progress(engine, TurnAnswers::of(engine.in_flight.as_ref())) {
            Ok(TurnReplacementProgress::Complete {
                skipped_sources,
                advance,
            }) => engine.finish_turn_replacements(meta, &skipped_sources, advance),
            Ok(TurnReplacementProgress::Choice { proposal, options }) => {
                let continue_result = engine
                    .in_flight
                    .as_mut()
                    .expect("replacement cursor")
                    .continue_replacement_choice(
                        proposal_player(&proposal),
                        proposal,
                        options.clone(),
                    );
                if let Err(error) = continue_result {
                    faulted(error)
                } else {
                    pending(
                        engine,
                        engine.in_flight.as_ref().expect("replacement cursor"),
                        options,
                    )
                }
            }
            Err(error) => faulted(error),
        }
    };
    engine.record_resumed_outcome(key, meta, command, outcome)
}

fn resume_draw(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    command: MagicCommand,
) -> MagicOutcome {
    let MagicCommand::ChooseReplacement {
        decision_id,
        decision_revision,
        option: option_id,
    } = command
    else {
        return faulted(EngineFault::DecisionRouting);
    };
    let (key, stored) = match engine.stored_resume(meta, &command) {
        Ok(found) => found,
        Err(outcome) => return *outcome,
    };
    let stored = stored.clone();
    if let Err(code) = engine.validate_meta(meta) {
        return rejected(code);
    }
    let Some(in_flight) = engine.in_flight.as_ref() else {
        return rejected(CommandRejection::NoPendingDecision);
    };
    let InFlightStage::ReplacementChoice { options, .. } = &in_flight.stage else {
        return rejected(CommandRejection::IllegalObjectDecision);
    };
    let selected = if option_id == 0 {
        None
    } else {
        options
            .iter()
            .copied()
            .find(|option| option.id == option_id)
    };
    if !in_flight.matches_resume_meta(meta)
        || in_flight.decision_player != meta.player
        || in_flight.decision != decision_id
        || in_flight.decision_revision != decision_revision
        || engine.validate_in_flight().is_err()
        || option_id != 0 && selected.is_none()
    {
        return rejected(CommandRejection::IllegalObjectDecision);
    }
    if option_id == 0 && draw_replacement_order_required(engine) {
        return rejected(CommandRejection::IllegalObjectDecision);
    }
    let applied_program = match selected_draw_program(engine, selected) {
        Ok(value) => value,
        Err(error) => return faulted(error),
    };
    let mut in_flight = engine.in_flight.take().expect("validated draw replacement");
    if let Err(error) = in_flight.select_replacement(selected, applied_program) {
        engine.in_flight = Some(in_flight);
        return faulted(error);
    }
    engine.in_flight = Some(in_flight);
    let outcome = super::resolution_evaluation::resume_draw(engine, stored.meta)
        .unwrap_or_else(|| engine.execute(stored.meta, &stored.command));
    engine.record_resumed_outcome(key, meta, command, outcome)
}

pub(super) fn plan_draw_replacements(
    engine: &MagicEngine,
    mut plan: BoundaryPlan,
) -> Result<DrawReplacementPlan, EngineFault> {
    let selections = engine
        .in_flight
        .as_ref()
        .and_then(|in_flight| match &in_flight.stage {
            InFlightStage::ReplacementChoice {
                proposal: RuleReplacementProposal::Draw { .. },
                ..
            } => Some(in_flight.rule_replacement_selections.as_slice()),
            _ if in_flight
                .evaluation
                .as_ref()
                .is_some_and(|value| value.pending_draw().is_some()) =>
            {
                Some(in_flight.rule_replacement_selections.as_slice())
            }
            _ => None,
        })
        .unwrap_or_default();
    let mut selection_index = 0_usize;
    let mut occurrence = 0_u32;
    let mut selected_sources = Vec::new();
    let mut skipped_life_gains = Vec::new();
    let mut draw_steps = Vec::new();
    let turn_draw_step_player = planned_turn_draw_step_player(&plan);
    let draw_step_player = planned_draw_step_player(engine, &plan);
    let draws_are_revealed = match plan.draws.first() {
        Some(instruction) => has_reveal_replacement(engine, instruction.player)?,
        None => false,
    };
    let ordered = draws_are_revealed || super::dredge::in_pack(engine);
    let mut progress = DenialProgress::default();
    let mut progress_player = None;
    for instruction in &mut plan.draws {
        if instruction.count <= 0 {
            return Err(EngineFault::DrawCountOverflow);
        }
        // "They reveal it instead" shows the card to every player whether or
        // not anyone can pay to deny the draw.
        if draws_are_revealed && instruction.observation.is_none() {
            instruction.observation = Some(
                crate::state::DrawObservation::RevealAndDiscardUnlessCardTypes {
                    allowed_type_mask: u8::MAX,
                    discard_nonmatching: false,
                },
            );
        }
        // Committed life and consumed cards belong to one drawing player.
        if progress_player != Some(instruction.player) {
            progress = DenialProgress::default();
            progress_player = Some(instruction.player);
        }
        let mut kept = 0_i64;
        for _ in 0..instruction.count {
            let proposal = RuleReplacementProposal::Draw {
                player: instruction.player,
                occurrence,
            };
            progress.begin_draw();
            // One draw collects an answer from each player the denial is
            // offered to until someone pays or every one of them declines.
            let drawn = loop {
                if let Some(selection) = selections
                    .get(selection_index)
                    .filter(|selection| selection.proposal == proposal)
                {
                    // This rule has already applied. Its source need not remain a
                    // candidate for a later draw in the same request.
                    if !valid_applied_draw(engine, selection) {
                        return Err(EngineFault::InvalidInFlightChoices);
                    }
                    selection_index += 1;
                    let offset = progress.consumed;
                    let offer = progress.offer(engine, instruction.player)?;
                    match progress.answer(offer, selection)? {
                        DenialAnswer::Continue => continue,
                        DenialAnswer::Denied(denial) => {
                            let card = library_card_from_top(engine, instruction.player, offset);
                            draw_steps.push(DrawStep::Denied(denial, instruction.player, card));
                            break false;
                        }
                        DenialAnswer::OtherReplacement
                            if is_revealed_draw_denial(engine, selection) =>
                        {
                            return Err(EngineFault::InvalidInFlightChoices);
                        }
                        DenialAnswer::OtherReplacement => {}
                    }
                    if selection.selected.is_none() {
                        break true;
                    }
                    if let Some(count) = super::dredge::selected_count(engine, selection) {
                        let source = selection
                            .selected
                            .and_then(|option| option.source)
                            .ok_or(EngineFault::InvalidInFlightSource)?;
                        let mutations = super::dredge::mutations(
                            engine.rules_query(),
                            instruction.player,
                            source,
                            count,
                        )?;
                        progress.consumed +=
                            usize::try_from(count).map_err(|_| EngineFault::DrawCountOverflow)?;
                        draw_steps.push(DrawStep::Dredged(mutations));
                    } else {
                        if let Some(StaticRestriction::OptionalSkipDrawStepGainLife { life }) =
                            selection
                                .applied_program
                                .and_then(|program| engine.pack.static_restriction(program))
                        {
                            skipped_life_gains.push((instruction.player, life));
                        }
                        if progress.revealed()
                            && let Some(card) =
                                library_card_from_top(engine, instruction.player, progress.consumed)
                        {
                            draw_steps.push(DrawStep::Skipped(card));
                        }
                        selected_sources.push(selection);
                    }
                    break false;
                }
                let draw_step = draw_step_player == Some(instruction.player);
                if draw_step && mandatory_draw_skip(engine, instruction.player)? {
                    // A mandatory skip replaces this draw without creating a
                    // choice. Optional skip effects still use the normal
                    // replacement cursor below.
                    break false;
                }
                let options = draw_options(
                    engine,
                    instruction.player,
                    &mut progress,
                    draw_step,
                    turn_draw_step_player == Some(instruction.player),
                )?;
                if options.is_empty() {
                    break true;
                }
                return Ok(DrawReplacementPlan::Choice { proposal, options });
            };
            if drawn {
                kept = kept.checked_add(1).ok_or(EngineFault::DrawCountOverflow)?;
                progress.consumed += 1;
                if ordered {
                    draw_steps.push(DrawStep::Kept(crate::state::DrawInstruction {
                        count: 1,
                        ..*instruction
                    }));
                }
            }
            occurrence = occurrence
                .checked_add(1)
                .ok_or(EngineFault::DrawCountOverflow)?;
        }
        instruction.count = kept;
    }
    if selection_index != selections.len() {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    plan.draws.retain(|instruction| instruction.count > 0);
    if ordered {
        install_ordered_revealed_draws(engine, &mut plan, draw_steps)?;
    }
    for (player, life) in skipped_life_gains {
        if let Some(event) = super::effect_creation::life_change_mutation(engine, player, *life)? {
            plan.after.push(event);
        }
    }
    if let Some(source) = selected_sources
        .iter()
        .find(|selection| is_attack_restriction_skip(engine, selection))
        .copied()
        && !attack_restriction_active(
            engine,
            engine.active_player().ok_or(EngineFault::DrawPlayer)?,
        )
    {
        let effect = engine
            .state
            .effects()
            .next_id_after_events(
                plan.before
                    .iter()
                    .chain(&plan.middle)
                    .chain(&plan.post_middle)
                    .chain(&plan.after),
                super::MAXIMUM_LIVE_ARENA_ENTRIES,
            )
            .map_err(|_| EngineFault::EffectIdentity)?;
        plan.after
            .push(attack_restriction_event(engine, source, effect)?);
    }
    Ok(DrawReplacementPlan::Complete(Box::new(plan)))
}

fn install_ordered_revealed_draws(
    engine: &MagicEngine,
    plan: &mut BoundaryPlan,
    steps: Vec<DrawStep>,
) -> Result<(), EngineFault> {
    plan.draws.clear();
    let mut projected = plan.before.clone();
    let mut revealed = BTreeSet::new();
    for step in steps {
        match step {
            DrawStep::Dredged(mutations) => plan.ordered_draws.extend(mutations),
            DrawStep::Kept(instruction) => {
                plan.ordered_draws.push(InitialMutation::Draw(instruction));
            }
            DrawStep::Skipped(card) => {
                if revealed.insert(card) {
                    plan.ordered_draws.push(InitialMutation::Reveal(card));
                }
            }
            DrawStep::Denied(denial, owner, card) => {
                if let Some(card) = card
                    && revealed.insert(card)
                {
                    plan.ordered_draws.push(InitialMutation::Reveal(card));
                }
                let payment = super::additional_cost::life_payment_mutation(
                    engine
                        .player(denial.payer)
                        .ok_or(EngineFault::DrawPlayer)?
                        .life,
                    engine.state.active_game_id(),
                    denial.payer,
                    &projected,
                    u32::try_from(denial.life).map_err(|_| EngineFault::DrawPlayer)?,
                )
                .ok_or(EngineFault::DrawPlayer)?;
                projected.push(payment.clone());
                plan.ordered_draws
                    .push(InitialMutation::Events(vec![payment]));
                if let Some(card) = card {
                    plan.ordered_draws.push(InitialMutation::ZoneChanges(vec![
                        ZoneChangeRequest::move_to(
                            card,
                            engine.state.active_game_id(),
                            engine.location(ZoneKind::Graveyard, Some(owner)),
                            RegionPlacement::Top,
                            ObjectRole::ZoneCard,
                        ),
                    ]));
                }
            }
        }
    }
    Ok(())
}

pub(super) fn suspend_draw_choice(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    proposal: RuleReplacementProposal,
    options: Vec<PendingReplacementOption>,
) -> MagicOutcome {
    let selections = engine
        .in_flight
        .as_ref()
        .map(|in_flight| in_flight.rule_replacement_selections.clone())
        .unwrap_or_default();
    let player = draw_choice_player(engine, &proposal, &options, &selections);
    if let Some(in_flight) = engine.in_flight.as_mut() {
        if let Err(error) = in_flight.continue_replacement_choice(player, proposal, options.clone())
        {
            return faulted(error);
        }
        return pending(
            engine,
            engine.in_flight.as_ref().expect("draw cursor"),
            options,
        );
    }
    suspend_initial(engine, meta, proposal, options, player)
}

pub(super) fn clear_completed_draw_cursor(engine: &mut MagicEngine) -> Option<InFlightAction> {
    if engine.in_flight.as_ref().is_some_and(|in_flight| {
        matches!(
            in_flight.stage,
            InFlightStage::ReplacementChoice {
                proposal: RuleReplacementProposal::Draw { .. },
                ..
            }
        )
    }) {
        engine.in_flight.take()
    } else {
        None
    }
}

pub(super) fn current_draw_choice(
    engine: &MagicEngine,
    proposal: &RuleReplacementProposal,
    selections: &[RuleReplacementSelection],
) -> Option<(RuleReplacementProposal, Vec<PendingReplacementOption>)> {
    current_draw_choice_with_turn_boundary(
        engine,
        proposal,
        selections,
        pending_turn_draw_step(engine),
    )
}

fn current_draw_choice_with_turn_boundary(
    engine: &MagicEngine,
    proposal: &RuleReplacementProposal,
    selections: &[RuleReplacementSelection],
    turn_draw_step: bool,
) -> Option<(RuleReplacementProposal, Vec<PendingReplacementOption>)> {
    let (draw_player, occurrence, options) = match proposal {
        RuleReplacementProposal::Draw { player, occurrence } => {
            let mut progress = denial_progress(engine, selections, proposal).ok()?;
            let draw_step = engine.active_player() == Some(*player)
                && matches!(
                    (
                        engine.active_flow().turn.phase,
                        engine.active_flow().turn.step
                    ),
                    (
                        crate::state::PhaseKind::Beginning,
                        Some(crate::state::StepKind::Upkeep | crate::state::StepKind::Draw)
                    )
                );
            let options =
                draw_options(engine, *player, &mut progress, draw_step, turn_draw_step).ok()?;
            (*player, *occurrence, options)
        }
        RuleReplacementProposal::Turn { .. }
        | RuleReplacementProposal::LifeGain { .. }
        | RuleReplacementProposal::DeathZoneMove { .. }
        | RuleReplacementProposal::Destruction { .. } => {
            return None;
        }
    };
    let selections_valid = selections.iter().all(|selection| {
        let valid = match selection.proposal {
            RuleReplacementProposal::Draw {
                player: candidate_player,
                occurrence: selected_occurrence,
            } => candidate_player == draw_player && selected_occurrence <= occurrence,
            RuleReplacementProposal::Turn { .. }
            | RuleReplacementProposal::LifeGain { .. }
            | RuleReplacementProposal::DeathZoneMove { .. }
            | RuleReplacementProposal::Destruction { .. } => false,
        };
        valid && valid_applied_draw(engine, selection)
    });
    if options.is_empty() || !selections_valid {
        return None;
    }
    Some((proposal.clone(), options))
}

pub(super) fn attacker_allowed(
    engine: &MagicEngine,
    attacker: ObjectId,
    defender: vizier_core::PlayerId,
) -> bool {
    !attack_restriction_active(engine, defender)
        || engine.object_has_keyword(attacker, "Flying")
        || engine.object_has_keyword(attacker, "Islandwalk")
}

fn draw_source_options(
    engine: &MagicEngine,
    player: vizier_core::PlayerId,
    turn_draw_step: bool,
) -> Result<Vec<PendingReplacementOption>, EngineFault> {
    let mut sources = draw_rules::live(engine.rules_query(), player)?
        .into_iter()
        .filter(|rule| {
            rule.kind == DrawRuleKind::OptionalSkipWithAttackRestriction
                || (turn_draw_step
                    && matches!(rule.kind, DrawRuleKind::OptionalTurnDrawWithLifeGain(_)))
        })
        .map(|restriction| restriction.source)
        .collect::<Vec<_>>();
    sources.sort_unstable();
    sources.dedup();
    sources
        .into_iter()
        .enumerate()
        .map(|(index, source)| {
            Ok(PendingReplacementOption {
                id: u32::try_from(index)
                    .ok()
                    .and_then(|index| index.checked_add(1))
                    .ok_or(EngineFault::InvalidInFlightChoices)?,
                kind: ReplacementChoiceKind::SkipDraw,
                source: Some(source),
                effect: None,
            })
        })
        .collect()
}

fn draw_options(
    engine: &MagicEngine,
    player: PlayerId,
    progress: &mut DenialProgress,
    draw_step: bool,
    turn_draw_step: bool,
) -> Result<Vec<PendingReplacementOption>, EngineFault> {
    if let Some(options) = progress.offer(engine, player)?.options()? {
        return Ok(options);
    }
    let mut options = if draw_step {
        draw_source_options(engine, player, turn_draw_step)?
    } else {
        Vec::new()
    };
    super::dredge::append_options(engine.rules_query(), player, &mut options)?;
    Ok(options)
}

pub(super) fn mandatory_draw_skip(
    engine: &MagicEngine,
    player: vizier_core::PlayerId,
) -> Result<bool, EngineFault> {
    Ok(draw_rules::live(engine.rules_query(), player)?
        .iter()
        .any(|rule| rule.kind == DrawRuleKind::SkipDrawStep))
}

/// The card in the current revealed draw, including when the payer declined
/// and the drawing player now chooses another replacement.
///
/// Once the first reveal replacement applies, an unavailable or declined
/// payment does not conceal the card while the draw request remains open.
pub(super) fn pending_revealed_draw(engine: &MagicEngine) -> Option<ObjectId> {
    let in_flight = engine.in_flight.as_ref()?;
    let super::in_flight::InFlightStage::ReplacementChoice { proposal, .. } = &in_flight.stage
    else {
        return None;
    };
    let RuleReplacementProposal::Draw { player, .. } = proposal else {
        return None;
    };
    let mut progress =
        denial_progress(engine, &in_flight.rule_replacement_selections, proposal).ok()?;
    progress.offer(engine, *player).ok()?;
    progress
        .revealed()
        .then(|| library_card_from_top(engine, *player, progress.consumed))
        .flatten()
}

/// Every distinct library card already publicly revealed in this uncommitted
/// draw request. The current card is last unless an earlier skipped draw
/// revealed that same still-top card. Nothing persists after the request.
pub(super) fn pending_revealed_draws(engine: &MagicEngine) -> Option<Vec<ObjectId>> {
    let in_flight = engine.in_flight.as_ref()?;
    let super::in_flight::InFlightStage::ReplacementChoice { proposal, .. } = &in_flight.stage
    else {
        return None;
    };
    let RuleReplacementProposal::Draw { player, .. } = proposal else {
        return None;
    };
    has_reveal_replacement(engine, *player)
        .ok()?
        .then_some(())?;
    let current = pending_revealed_draw(engine);
    let mut cards = Vec::new();
    let mut previous = None;
    for (index, selection) in in_flight.rule_replacement_selections.iter().enumerate() {
        let RuleReplacementProposal::Draw { player, .. } = &selection.proposal else {
            return None;
        };
        if previous == Some(&selection.proposal) {
            continue;
        }
        previous = Some(&selection.proposal);
        let mut progress = denial_progress(
            engine,
            &in_flight.rule_replacement_selections[..index],
            &selection.proposal,
        )
        .ok()?;
        let offer = progress.offer(engine, *player).ok()?;
        if matches!(offer, DenialOffer::Order(_)) {
            progress.answer(offer, selection).ok()?;
        }
        if progress.revealed()
            && let Some(card) = library_card_from_top(engine, *player, progress.consumed)
            && !cards.contains(&card)
        {
            cards.push(card);
        }
    }
    if let Some(current) = current
        && !cards.contains(&current)
    {
        cards.push(current);
    }
    Some(cards)
}

/// The card `consumed` cards below the top of `player`'s library.
fn library_card_from_top(
    engine: &MagicEngine,
    player: vizier_core::PlayerId,
    consumed: usize,
) -> Option<ObjectId> {
    engine
        .objects_in(engine.location(ZoneKind::Library, Some(player)))
        .iter()
        .rev()
        .nth(consumed)
        .copied()
}

/// Whether a live replacement can reveal this player's draw.
fn has_reveal_replacement(engine: &MagicEngine, player: PlayerId) -> Result<bool, EngineFault> {
    Ok(draw_rules::live(engine.rules_query(), player)?
        .into_iter()
        .any(|rule| matches!(rule.kind, DrawRuleKind::RevealWithLifePayment(_))))
}

/// Replays the recorded answers for `open`'s drawing player: every answer to
/// an earlier draw, then the declines already given to `open` itself.
fn denial_progress(
    engine: &MagicEngine,
    selections: &[RuleReplacementSelection],
    open: &RuleReplacementProposal,
) -> Result<DenialProgress, EngineFault> {
    let RuleReplacementProposal::Draw {
        player: drawing,
        occurrence: open_occurrence,
    } = open
    else {
        return Ok(DenialProgress::default());
    };
    let mut progress = DenialProgress::default();
    let mut current = None;
    let mut settled = true;
    for selection in selections {
        let RuleReplacementProposal::Draw { player, occurrence } = selection.proposal else {
            return Err(EngineFault::InvalidInFlightChoices);
        };
        if player != *drawing {
            // Planning starts a fresh top-of-library cursor when the drawing
            // player changes. A prior player's answers cannot offset this
            // player's revealed card or disclose a future library card.
            progress = DenialProgress::default();
            current = None;
            settled = true;
            continue;
        }
        if occurrence > *open_occurrence || current.is_some_and(|prior| prior > occurrence) {
            return Err(EngineFault::InvalidInFlightChoices);
        }
        if current != Some(occurrence) {
            if !settled {
                // Every player declined the previous draw, so it was drawn.
                progress.consumed += 1;
            }
            current = Some(occurrence);
            progress.begin_draw();
            settled = false;
        }
        if settled || !valid_applied_draw(engine, selection) {
            return Err(EngineFault::InvalidInFlightChoices);
        }
        let offer = progress.offer(engine, *drawing)?;
        match progress.answer(offer, selection)? {
            DenialAnswer::Continue => {}
            DenialAnswer::Denied(_) => settled = true,
            DenialAnswer::OtherReplacement => {
                if is_revealed_draw_denial(engine, selection) {
                    return Err(EngineFault::InvalidInFlightChoices);
                }
                progress.consumed += if selection.selected.is_none() {
                    1
                } else {
                    super::dredge::selected_count(engine, selection).unwrap_or(0) as usize
                };
                settled = true;
            }
        }
    }
    if current != Some(*open_occurrence) {
        if !settled {
            progress.consumed += 1;
        }
        progress.begin_draw();
    } else if settled {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    Ok(progress)
}

fn planned_draw_step_player(
    engine: &MagicEngine,
    plan: &BoundaryPlan,
) -> Option<vizier_core::PlayerId> {
    planned_turn_draw_step_player(plan).or_else(|| {
        (engine.active_flow().turn.phase == crate::state::PhaseKind::Beginning
            && engine.active_flow().turn.step == Some(crate::state::StepKind::Draw))
        .then(|| engine.active_player())
        .flatten()
    })
}

fn planned_turn_draw_step_player(plan: &BoundaryPlan) -> Option<vizier_core::PlayerId> {
    plan.before
        .iter()
        .chain(&plan.middle)
        .filter_map(|event| match event {
            MagicEventKind::TurnChanged { after, .. }
                if after.phase == crate::state::PhaseKind::Beginning
                    && after.step == Some(crate::state::StepKind::Draw) =>
            {
                after.player.active()
            }
            _ => None,
        })
        .next_back()
}

fn pending_turn_draw_step(engine: &MagicEngine) -> bool {
    engine
        .in_flight
        .as_ref()
        .is_some_and(|in_flight| in_flight.subject == InFlightSubject::TurnBoundary)
}

fn attack_restriction_event(
    engine: &MagicEngine,
    selection: &RuleReplacementSelection,
    effect: crate::state::EffectId,
) -> Result<MagicEventKind, EngineFault> {
    let RuleReplacementProposal::Draw { player, .. } = selection.proposal else {
        return Err(EngineFault::InvalidInFlightChoices);
    };
    let program = selection
        .applied_program
        .ok_or(EngineFault::InvalidInFlightChoices)?;
    let source = selection
        .selected
        .and_then(|option| option.source)
        .ok_or(EngineFault::InvalidInFlightSource)?;
    let mut source = ObjectReference::Live(source);
    engine
        .rules_query()
        .resume_information_reference(&mut source)
        .ok_or(EngineFault::InvalidInFlightSource)?;
    Ok(MagicEventKind::EffectCreated(EffectState {
        id: effect,
        game: engine.state.active_game_id(),
        flow: Some(engine.active_flow_id()),
        source: RulesSource::Object(source),
        controller: Some(player),
        created_at: engine.state.next_timestamp,
        duration: Duration::UntilNextTurn {
            game: engine.state.active_game_id(),
            flow: engine.active_flow_id(),
            player,
            created_during: engine.active_flow().turn.turn,
        },
        program,
        kind: EffectKind::Query(RuleQueryEffect {
            kind: RuleQueryKind::Restriction,
            query: ISLAND_SANCTUARY_ATTACK_RESTRICTION,
            predicate: None,
            priority: 0,
        }),
        captured: vec![TypedValue::Player(player)],
    }))
}

fn selected_draw_program(
    engine: &MagicEngine,
    selected: Option<PendingReplacementOption>,
) -> Result<Option<vizier_content_magic::ProgramId>, EngineFault> {
    let Some(selected) = selected else {
        return Ok(None);
    };
    if let Some(program) = super::dredge::selected_program(engine, selected)? {
        return Ok(Some(program));
    }
    let cursor = engine
        .in_flight
        .as_ref()
        .ok_or(EngineFault::InvalidInFlightChoices)?;
    let InFlightStage::ReplacementChoice {
        proposal: proposal @ RuleReplacementProposal::Draw { player, .. },
        ..
    } = &cursor.stage
    else {
        return Err(EngineFault::InvalidInFlightChoices);
    };
    let mut progress = denial_progress(engine, &cursor.rule_replacement_selections, proposal)?;
    let offer = progress.offer(engine, *player)?;
    if !matches!(offer, DenialOffer::None) {
        return selected
            .source
            .and_then(|source| offer.program(source))
            .map(Some)
            .ok_or(EngineFault::InvalidInFlightSource);
    }
    draw_rules::live(engine.rules_query(), *player)?
        .into_iter()
        .find(|rule| {
            Some(rule.source) == selected.source
                && match selected.kind {
                    ReplacementChoiceKind::SkipDraw => {
                        matches!(
                            rule.kind,
                            DrawRuleKind::OptionalSkipWithAttackRestriction
                                | DrawRuleKind::OptionalTurnDrawWithLifeGain(_)
                        )
                    }
                    ReplacementChoiceKind::SkipTurn
                    | ReplacementChoiceKind::LifeGainWithDraw
                    | ReplacementChoiceKind::DeathExile
                    | ReplacementChoiceKind::DeathReturnToHand
                    | ReplacementChoiceKind::Regeneration
                    | ReplacementChoiceKind::UmbraArmor
                    | ReplacementChoiceKind::AuraIndestructible
                    | ReplacementChoiceKind::DestructionRemoveDamage => false,
                }
        })
        .map(|rule| Some(rule.program))
        .ok_or(EngineFault::InvalidInFlightSource)
}

fn valid_applied_draw(engine: &MagicEngine, selection: &RuleReplacementSelection) -> bool {
    selection.is_valid()
        && matches!(selection.proposal, RuleReplacementProposal::Draw { .. })
        && selection.applied_program.is_none_or(|program| {
            matches!(
                (
                    engine.pack.static_restriction(program),
                    selection.selected.map(|option| option.kind),
                ),
                (
                    Some(
                        StaticRestriction::Dredge { .. }
                            | StaticRestriction::OptionalSkipDrawDuringDrawStep
                            | StaticRestriction::RevealedDrawDeniableForLife { .. }
                    ),
                    Some(ReplacementChoiceKind::SkipDraw),
                )
            ) || matches!(
                (
                    engine.pack.static_restriction(program),
                    selection.selected.map(|option| option.kind),
                ),
                (
                    Some(StaticRestriction::OptionalSkipDrawStepGainLife { .. }),
                    Some(ReplacementChoiceKind::SkipDraw),
                ) if pending_turn_draw_step(engine)
            )
        })
}

fn is_attack_restriction_skip(engine: &MagicEngine, selection: &RuleReplacementSelection) -> bool {
    matches!(
        selection
            .applied_program
            .and_then(|program| engine.pack.static_restriction(program)),
        Some(StaticRestriction::OptionalSkipDrawDuringDrawStep)
    )
}

pub(super) fn is_revealed_draw_denial(
    engine: &MagicEngine,
    selection: &RuleReplacementSelection,
) -> bool {
    matches!(
        selection
            .applied_program
            .and_then(|program| engine.pack.static_restriction(program)),
        Some(StaticRestriction::RevealedDrawDeniableForLife { .. })
    )
}

fn attack_restriction_active(engine: &MagicEngine, player: vizier_core::PlayerId) -> bool {
    engine.state.active_effects().any(|(_, effect)| {
        duration_active(&engine.state, &effect.duration)
            && matches!(
                effect.kind,
                EffectKind::Query(RuleQueryEffect {
                    kind: RuleQueryKind::Restriction,
                    query: ISLAND_SANCTUARY_ATTACK_RESTRICTION,
                    ..
                })
            )
            && effect.captured.first() == Some(&TypedValue::Player(player))
    })
}

pub(super) fn current_turn_choice(
    engine: &MagicEngine,
    answers: TurnAnswers<'_>,
) -> Option<(RuleReplacementProposal, Vec<PendingReplacementOption>)> {
    match turn_progress(engine, answers).ok()? {
        TurnReplacementProgress::Choice { proposal, options } => Some((proposal, options)),
        TurnReplacementProgress::Complete { .. } => None,
    }
}

pub(super) fn suspend_initial(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    proposal: RuleReplacementProposal,
    options: Vec<PendingReplacementOption>,
    player: vizier_core::PlayerId,
) -> MagicOutcome {
    let in_flight = match engine.in_flight.take() {
        Some(mut value) => {
            if let Err(error) = value.continue_replacement_choice(player, proposal, options.clone())
            {
                engine.in_flight = Some(value);
                return faulted(error);
            }
            value
        }
        None => match InFlightAction::for_replacement_choice(
            &engine.state,
            meta,
            player,
            InFlightSubject::TurnBoundary,
            proposal,
            options.clone(),
        ) {
            Ok(value) => value,
            Err(error) => return faulted(error),
        },
    };
    let outcome = pending(engine, &in_flight, options);
    engine.in_flight = Some(in_flight);
    outcome
}

fn pending(
    engine: &MagicEngine,
    in_flight: &InFlightAction,
    options: Vec<PendingReplacementOption>,
) -> MagicOutcome {
    MagicOutcome::SuspendedReplacement(PendingReplacementDecision {
        id: in_flight.decision,
        player: in_flight.decision_player,
        authority: engine
            .decision_authority(in_flight.decision_player)
            .expect("validated replacement player"),
        expected_revision: in_flight.decision_revision,
        options,
    })
}

fn turn_progress(
    engine: &MagicEngine,
    answers: TurnAnswers<'_>,
) -> Result<TurnReplacementProgress, EngineFault> {
    let selections = answers.replacements;
    let mut skipped_sources = Vec::new();
    for (index, selection) in selections.iter().enumerate() {
        let expected = turn_choice(engine, &skipped_sources, answers.cleanup)?;
        let Some((proposal, options)) = expected.choice else {
            return Err(EngineFault::InvalidInFlightChoices);
        };
        if selection.proposal != proposal {
            return Err(EngineFault::InvalidInFlightChoices);
        }
        let Some(selected) = selection.selected else {
            return if index + 1 == selections.len() {
                Ok(TurnReplacementProgress::Complete {
                    skipped_sources,
                    advance: expected.advance,
                })
            } else {
                Err(EngineFault::InvalidInFlightChoices)
            };
        };
        if !options.contains(&selected) {
            return Err(EngineFault::InvalidInFlightChoices);
        }
        skipped_sources.push(selected.source.ok_or(EngineFault::InvalidInFlightSource)?);
    }
    let expected = turn_choice(engine, &skipped_sources, answers.cleanup)?;
    match expected.choice {
        Some((proposal, options)) => Ok(TurnReplacementProgress::Choice { proposal, options }),
        None => Ok(TurnReplacementProgress::Complete {
            skipped_sources,
            advance: expected.advance,
        }),
    }
}

struct EvaluatedTurnChoice {
    choice: Option<(RuleReplacementProposal, Vec<PendingReplacementOption>)>,
    advance: super::turn_preparation::PreparedTurnAdvance,
}

fn turn_choice(
    engine: &MagicEngine,
    skipped_sources: &[ObjectId],
    cleanup: &[ObjectGroupSelection],
) -> Result<EvaluatedTurnChoice, EngineFault> {
    let prospective = engine.prospective_turn(skipped_sources.len())?;
    let advance = engine.prepare_turn_advance(skipped_sources, cleanup)?;
    let query = super::turn_queries::UntapQuery::new(engine, advance.query_state.as_deref()).rules;
    let mut sources = query
        .live_static_restrictions()?
        .into_iter()
        .filter(|restriction| {
            restriction.restriction == StaticRestriction::OptionalSkipTurnWhileTapped
                && query.controller(restriction.source) == Some(prospective.player)
                && !skipped_sources.contains(&restriction.source)
                && query.object(restriction.source).is_some_and(|object| {
                    matches!(&object.role, ObjectRole::Permanent(permanent) if permanent.tapped)
                })
        })
        .map(|restriction| restriction.source)
        .collect::<Vec<_>>();
    sources.sort_unstable();
    sources.dedup();
    if sources.is_empty() {
        return Ok(EvaluatedTurnChoice {
            choice: None,
            advance,
        });
    }
    let options = sources
        .into_iter()
        .enumerate()
        .map(|(index, source)| {
            Ok(PendingReplacementOption {
                id: u32::try_from(index)
                    .ok()
                    .and_then(|index| index.checked_add(1))
                    .ok_or(EngineFault::InvalidInFlightChoices)?,
                kind: ReplacementChoiceKind::SkipTurn,
                source: Some(source),
                effect: None,
            })
        })
        .collect::<Result<Vec<_>, EngineFault>>()?;
    Ok(EvaluatedTurnChoice {
        choice: Some((
            RuleReplacementProposal::Turn {
                player: prospective.player,
                extra_turn: prospective.extra_turn,
                occurrence: prospective.occurrence,
                source: prospective.source,
            },
            options,
        )),
        advance,
    })
}

pub(super) fn completed_turn_advance(
    engine: &MagicEngine,
    answers: TurnAnswers<'_>,
) -> Result<(Vec<ObjectId>, super::turn_preparation::PreparedTurnAdvance), EngineFault> {
    match turn_progress(engine, answers)? {
        TurnReplacementProgress::Complete {
            skipped_sources,
            advance,
        } => Ok((skipped_sources, advance)),
        TurnReplacementProgress::Choice { .. } => Err(EngineFault::InvalidInFlightChoices),
    }
}

const fn proposal_player(proposal: &RuleReplacementProposal) -> vizier_core::PlayerId {
    match proposal {
        RuleReplacementProposal::Draw { player, .. }
        | RuleReplacementProposal::Turn { player, .. }
        | RuleReplacementProposal::LifeGain { player, .. }
        | RuleReplacementProposal::DeathZoneMove { player, .. }
        | RuleReplacementProposal::Destruction { player, .. } => *player,
    }
}

pub(super) fn draw_choice_player(
    engine: &MagicEngine,
    proposal: &RuleReplacementProposal,
    options: &[PendingReplacementOption],
    selections: &[RuleReplacementSelection],
) -> vizier_core::PlayerId {
    public_draw_replacement_chooser(engine, proposal, options, selections)
        .unwrap_or_else(|| proposal_player(proposal))
}

/// Prove the chooser of this public source selection or revealed-card payment.
pub(super) fn public_draw_replacement_chooser(
    engine: &MagicEngine,
    proposal: &RuleReplacementProposal,
    options: &[PendingReplacementOption],
    selections: &[RuleReplacementSelection],
) -> Option<vizier_core::PlayerId> {
    let RuleReplacementProposal::Draw { player, .. } = proposal else {
        return None;
    };
    let mut progress = denial_progress(engine, selections, proposal).ok()?;
    let offer = progress.offer(engine, *player).ok()?;
    let expected = offer.options().ok()??;
    if expected.len() != options.len()
        || !expected.iter().all(|item| {
            options
                .iter()
                .any(|option| option.kind == item.kind && option.source == item.source)
        })
    {
        return None;
    }
    match offer {
        DenialOffer::Order(_) => Some(*player),
        DenialOffer::Payment(denial) => Some(denial.payer),
        DenialOffer::None => None,
    }
}

pub(super) fn draw_replacement_order_required(engine: &MagicEngine) -> bool {
    let Some(cursor) = engine.in_flight.as_ref() else {
        return false;
    };
    let InFlightStage::ReplacementChoice {
        proposal: proposal @ RuleReplacementProposal::Draw { player, .. },
        ..
    } = &cursor.stage
    else {
        return false;
    };
    denial_progress(engine, &cursor.rule_replacement_selections, proposal)
        .and_then(|mut progress| progress.offer(engine, *player))
        .is_ok_and(|offer| matches!(offer, DenialOffer::Order(_)))
}

enum TurnReplacementProgress {
    Complete {
        skipped_sources: Vec<ObjectId>,
        advance: super::turn_preparation::PreparedTurnAdvance,
    },
    Choice {
        proposal: RuleReplacementProposal,
        options: Vec<PendingReplacementOption>,
    },
}
