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

#[path = "skip_replacement_draw_body.rs"]
mod draw_body;
#[path = "skip_replacement_draw_denial.rs"]
mod draw_denial;
#[path = "skip_replacement_draw_proposals.rs"]
pub(super) mod draw_proposals;
use crate::state::{
    Duration, EffectKind, EffectState, MagicEventKind, ObjectReference, ObjectRole,
    RuleQueryEffect, RuleQueryKind, RuleTag, RulesSource, TypedValue, ZoneKind, duration_active,
};
use draw_denial::{
    DenialAnswer, DenialOffer, DenialProgress, DrawStepContext, EarlierDraws, Queued,
    RevealedDrawDenial,
};

pub(super) const ISLAND_SANCTUARY_ATTACK_RESTRICTION: RuleTag = RuleTag(49);

pub(super) enum DrawReplacementPlan {
    Complete(Box<BoundaryPlan>),
    Choice {
        proposal: RuleReplacementProposal,
        options: Vec<PendingReplacementOption>,
    },
}

#[derive(Clone)]
enum DrawStep {
    Kept(crate::state::DrawInstruction),
    Denied(
        Vec<RevealedDrawDenial>,
        vizier_core::PlayerId,
        Option<ObjectId>,
    ),
    Skipped(ObjectId),
    Dredged(Vec<InitialMutation>),
    LoseLife(vizier_core::PlayerId, u32),
    SourceCounters {
        source: ObjectId,
        counter: i64,
        amount: u32,
    },
    EventBody {
        source: ObjectId,
        program: vizier_content_magic::ProgramId,
        drawing: vizier_core::PlayerId,
        /// The later draws of the instruction, which the body makes after
        /// its text.
        deferred: i64,
    },
}

/// What happens to one draw after its replacements.
enum DrawOutcome {
    Drawn,
    Replaced,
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
    if super::state_based_death_choice::resolving(engine).is_some() {
        return super::resolution_evaluation::destruction::resume_bound(engine, meta, command);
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

/// The player and life of an answer that skips the draw step that is about to
/// begin, so that the step does not happen at all (rules 500.11 and 614.10).
pub(super) fn skipped_draw_step(engine: &MagicEngine) -> Option<(PlayerId, i64)> {
    draw_selections(engine).iter().find_map(|selection| {
        if selection.selected?.kind != ReplacementChoiceKind::SkipDraw {
            return None;
        }
        match engine.pack.static_restriction(selection.applied_program?)? {
            StaticRestriction::OptionalSkipDrawStepGainLife { life } => {
                Some((proposal_player(&selection.proposal), *life))
            }
            _ => None,
        }
    })
}

/// The answers that the players have given for the draws in progress.
fn draw_selections(engine: &MagicEngine) -> &[RuleReplacementSelection] {
    engine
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
        .unwrap_or_default()
}

fn reveal_draw_if_required(
    instruction: &mut crate::state::DrawInstruction,
    draws_are_revealed: bool,
) {
    // "They reveal it instead" shows the card to every player whether or
    // not anyone can pay to deny the draw.
    if draws_are_revealed
        && matches!(
            instruction.observation,
            None | Some(crate::state::DrawObservation::RetainCard)
        )
    {
        instruction.observation = Some(
            crate::state::DrawObservation::RevealAndDiscardUnlessCardTypes {
                allowed_type_mask: u8::MAX,
                discard_nonmatching: false,
            },
        );
    }
}

pub(super) fn plan_draw_replacements(
    engine: &MagicEngine,
    mut plan: BoundaryPlan,
    later: &mut i64,
) -> Result<DrawReplacementPlan, EngineFault> {
    let selections = draw_selections(engine);
    let mut selection_index = 0_usize;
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
    let mut win = Vec::new();
    let mut proposed = draw_proposals::Proposed::default();
    let has_draw_limits = engine.pack.catalog().programs.has_draw_limits();
    let mut drawn_counts = std::collections::BTreeMap::<vizier_core::PlayerId, i64>::new();
    let bodies = engine.pack.has_draw_bodies();
    // The condition of a body can turn true after an earlier draw of the plan,
    // as "while your library has no cards" does.
    let prefix =
        (bodies && engine.pack.guards_static_abilities()).then(|| draw_body::prefix(&plan));
    let mut original_index = 0_u32;
    for instruction in &mut plan.draws {
        if instruction.count <= 0 {
            return Err(EngineFault::DrawCountOverflow);
        }
        // A prohibited draw can't happen or be replaced (rule 614.17c).
        if super::prohibition::player_prohibited(
            engine.rules_query(),
            instruction.player,
            super::prohibition::PlayerAct::Draw,
        )? {
            instruction.count = 0;
            continue;
        }
        reveal_draw_if_required(instruction, draws_are_revealed);
        // Committed life and consumed cards belong to one drawing player.
        if progress_player != Some(instruction.player) {
            progress = DenialProgress::default();
            progress_player = Some(instruction.player);
        }
        let context = DrawStepContext {
            draw_step: draw_step_player == Some(instruction.player),
            turn_draw_step: turn_draw_step_player == Some(instruction.player),
            earlier: EarlierDraws {
                // A step that this plan enters has no earlier draw.
                drew: turn_draw_step_player.is_none()
                    && drew_in_draw_step(engine, instruction.player),
                would_draw: proposed.holds(instruction.player)
                    || draw_proposals::would_draw(engine, &plan.before, instruction.player),
            },
        };
        let mut kept = 0_i64;
        let (draw_limit, mut drawn_so_far) = player_draw_cap(
            engine,
            has_draw_limits,
            &mut drawn_counts,
            instruction.player,
        );
        for done in 1..=instruction.count {
            // The game has ended, so no later draw happens.
            if !win.is_empty() {
                break;
            }
            // Rule 101.2: a "can't draw" limit stops the draw before any
            // replacement or empty-library loss applies.
            if let Some(limit) = draw_limit
                && drawn_so_far >= limit
            {
                continue;
            }
            progress.start_original();
            let planned = draw_steps.len();
            let mut sub = 0_u32;
            while let Some(item) = progress.next_item() {
                let original = match item {
                    Queued::Step(step) => {
                        draw_body::apply(engine, step, &mut draw_steps, &mut win)?;
                        if !win.is_empty() {
                            progress.stop();
                        }
                        continue;
                    }
                    Queued::Draw { original } => original,
                };
                if progress.counts(context) {
                    proposed.note(instruction.player);
                }
                if !draw_steps.is_empty()
                    && let Some(prefix) = &prefix
                {
                    progress.view =
                        Some(Box::new(draw_body::preview(engine, prefix, &draw_steps)?));
                }
                let proposal = RuleReplacementProposal::Draw {
                    player: instruction.player,
                    occurrence: draw_denial::occurrence(bodies, original_index, sub)?,
                };
                // One draw collects an answer from each player the denial is
                // offered to. A payment does not end the offers.
                let outcome = loop {
                    if let Some(selection) = selections
                        .get(selection_index)
                        .filter(|selection| selection.proposal == proposal)
                    {
                        // This rule has already applied. Its source need not remain
                        // a candidate for a later draw in the same request.
                        if !valid_applied_draw(engine, selection) {
                            return Err(EngineFault::InvalidInFlightChoices);
                        }
                        selection_index += 1;
                        let offset = progress.consumed;
                        let offer = progress.offer(engine, instruction.player, context)?;
                        match progress.answer(engine, instruction.player, offer, selection)? {
                            DenialAnswer::Continue => continue,
                            DenialAnswer::Denied(denials) => {
                                let card =
                                    library_card_from_top(engine, instruction.player, offset);
                                draw_steps.push(DrawStep::Denied(
                                    denials,
                                    instruction.player,
                                    card,
                                ));
                                break DrawOutcome::Replaced;
                            }
                            DenialAnswer::Replaced(rule) => {
                                progress.expand(engine, instruction.player, rule)?;
                                break DrawOutcome::Replaced;
                            }
                            DenialAnswer::Kept => break DrawOutcome::Drawn,
                            DenialAnswer::OtherReplacement
                                if is_revealed_draw_denial(engine, selection) =>
                            {
                                return Err(EngineFault::InvalidInFlightChoices);
                            }
                            DenialAnswer::OtherReplacement => {}
                        }
                        if selection.selected.is_none() {
                            break DrawOutcome::Drawn;
                        }
                        if let Some((source, count)) = super::dredge::selected(engine, selection)? {
                            let mutations = super::dredge::mutations(
                                engine.rules_query(),
                                instruction.player,
                                source,
                                count,
                                progress.consumed,
                            )?;
                            progress.dredge(source, count)?;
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
                                && let Some(card) = library_card_from_top(
                                    engine,
                                    instruction.player,
                                    progress.consumed,
                                )
                            {
                                draw_steps.push(DrawStep::Skipped(card));
                            }
                            selected_sources.push(selection);
                        }
                        break DrawOutcome::Replaced;
                    }
                    if context.draw_step && mandatory_draw_skip(engine, instruction.player)? {
                        // A mandatory skip replaces this draw without creating a
                        // choice. Optional skip effects still use the normal
                        // replacement cursor below.
                        break DrawOutcome::Replaced;
                    }
                    let offer = progress.offer(engine, instruction.player, context)?;
                    if let DenialOffer::Replace(rule) = offer {
                        progress.expand(engine, instruction.player, rule)?;
                        break DrawOutcome::Replaced;
                    }
                    let options =
                        draw_options(engine, instruction.player, &offer, context, &progress)?;
                    if options.is_empty() {
                        break DrawOutcome::Drawn;
                    }
                    return Ok(DrawReplacementPlan::Choice { proposal, options });
                };
                match outcome {
                    DrawOutcome::Replaced => {}
                    DrawOutcome::Drawn => {
                        progress.keep();
                        drawn_so_far = drawn_so_far.saturating_add(1);
                        if has_draw_limits {
                            record_drawn_card(engine, &mut drawn_counts, instruction.player);
                        }
                        if original {
                            kept = kept.checked_add(1).ok_or(EngineFault::DrawCountOverflow)?;
                        }
                        if ordered {
                            // "Reveal it" is about the instructed draw, not one
                            // that a body makes (rule 614.11b).
                            let observation = instruction
                                .observation
                                .filter(|_| original || draws_are_revealed);
                            draw_steps.push(DrawStep::Kept(crate::state::DrawInstruction {
                                count: 1,
                                observation,
                                ..*instruction
                            }));
                        }
                    }
                }
                sub += 1;
            }
            original_index = original_index
                .checked_add(1)
                .ok_or(EngineFault::DrawCountOverflow)?;
            // A body in place of the controller's own draw leaves the later
            // draws of the instruction to itself.
            let left = (instruction.count - done, &mut *later);
            if instruction.observation != Some(crate::state::DrawObservation::RetainCard)
                && draw_body::defer(engine, &mut draw_steps[planned..], left)
            {
                break;
            }
        }
        instruction.count = kept;
    }
    if selection_index != selections.len() {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    proposed.record(engine, &mut plan);
    plan.draws.retain(|instruction| instruction.count > 0);
    if ordered {
        plan.draws.clear();
        // A plan can already hold ordered mutations without a draw: the reveals
        // of a cast, and the answer to a miracle reveal.
        let draws = draw_body::ordered(engine, &plan.before, draw_steps)?;
        plan.ordered_draws.extend(draws);
        plan.after.append(&mut win);
    }
    gain_skipped_life(engine, &mut plan, skipped_life_gains)?;
    restrict_skipping_attackers(engine, &selected_sources, &mut plan)?;
    Ok(DrawReplacementPlan::Complete(Box::new(plan)))
}

fn player_draw_cap(
    engine: &MagicEngine,
    has_draw_limits: bool,
    drawn_counts: &mut std::collections::BTreeMap<vizier_core::PlayerId, i64>,
    player: vizier_core::PlayerId,
) -> (Option<i64>, i64) {
    if !has_draw_limits {
        return (None, 0);
    }
    let limit = draw_limit_for(engine, player);
    let drawn = if limit.is_some() {
        *drawn_counts.entry(player).or_insert_with(|| {
            engine
                .player(player)
                .map_or(0, |value| value.turn_usage.cards_drawn.get())
        })
    } else {
        0
    };
    (limit, drawn)
}

fn record_drawn_card(
    engine: &MagicEngine,
    drawn_counts: &mut std::collections::BTreeMap<vizier_core::PlayerId, i64>,
    player: vizier_core::PlayerId,
) {
    let entry = drawn_counts.entry(player).or_insert_with(|| {
        engine
            .player(player)
            .map_or(0, |value| value.turn_usage.cards_drawn.get())
    });
    *entry = entry.saturating_add(1);
}

/// Whether a prohibition or a limit stops the next card that `player` would
/// draw (rules 101.2 and 614.17c).
pub(super) fn cant_draw(engine: &MagicEngine, player: PlayerId) -> Result<bool, EngineFault> {
    if super::prohibition::player_prohibited(
        engine.rules_query(),
        player,
        super::prohibition::PlayerAct::Draw,
    )? {
        return Ok(true);
    }
    if !engine.pack.catalog().programs.has_draw_limits() {
        return Ok(false);
    }
    let drawn = engine
        .player(player)
        .map_or(0, |value| value.turn_usage.cards_drawn.get());
    Ok(draw_limit_for(engine, player).is_some_and(|limit| drawn >= limit))
}

fn draw_limit_for(engine: &MagicEngine, player: vizier_core::PlayerId) -> Option<i64> {
    let battlefield = engine.location(crate::state::ZoneKind::Battlefield, None);
    let mut limit: Option<i64> = None;
    for source in engine.objects_in(battlefield).iter().copied() {
        let Some(object) = engine.state.objects().get(source) else {
            continue;
        };
        if !matches!(&object.role, crate::state::ObjectRole::Permanent(permanent) if !permanent.phased_out)
        {
            continue;
        }
        let Ok(current) = engine.current_characteristics_shared(source) else {
            continue;
        };
        let Some(controller) = current.controller else {
            continue;
        };
        for ability in current
            .abilities
            .iter()
            .filter_map(|id| engine.pack.catalog().ability(*id))
        {
            for program in ability
                .programs
                .continuous
                .iter()
                .filter_map(|id| engine.pack.catalog().program(*id))
            {
                let Ok(StaticRestriction::DrawLimitPerTurn { subject, maximum }) =
                    vizier_content_magic::decode_static_restriction(program)
                else {
                    continue;
                };
                let applies = match subject {
                    vizier_content_magic::StaticPlayerReference::EachPlayer => true,
                    vizier_content_magic::StaticPlayerReference::Opponents => engine
                        .rules_query()
                        .players_are_opponents(controller, player),
                    vizier_content_magic::StaticPlayerReference::SourceController => {
                        controller == player
                    }
                    vizier_content_magic::StaticPlayerReference::ChosenPlayer => false,
                };
                if applies {
                    let cap = i64::from(maximum);
                    limit = Some(limit.map_or(cap, |prior| prior.min(cap)));
                }
            }
        }
    }
    limit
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
            let context = draw_context(engine, *player, turn_draw_step);
            let offer = progress.offer(engine, *player, context).ok()?;
            let options = draw_options(engine, *player, &offer, context, &progress).ok()?;
            (*player, *occurrence, options)
        }
        RuleReplacementProposal::Turn { .. }
        | RuleReplacementProposal::LifeGain { .. }
        | RuleReplacementProposal::TokenCreation { .. }
        | RuleReplacementProposal::CountedEvent { .. }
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
            | RuleReplacementProposal::TokenCreation { .. }
            | RuleReplacementProposal::CountedEvent { .. }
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

/// Whether this is a draw of `player`'s draw step, for a draw that is asked
/// about again.
fn draw_context(engine: &MagicEngine, player: PlayerId, turn_draw_step: bool) -> DrawStepContext {
    let draw_step = engine.active_player() == Some(player)
        && match (
            engine.active_flow().turn.phase,
            engine.active_flow().turn.step,
        ) {
            (crate::state::PhaseKind::Beginning, Some(crate::state::StepKind::Draw)) => true,
            // The boundary that asks is still in the upkeep it leaves.
            (crate::state::PhaseKind::Beginning, Some(crate::state::StepKind::Upkeep)) => {
                turn_draw_step
            }
            _ => false,
        };
    DrawStepContext {
        draw_step,
        turn_draw_step,
        earlier: EarlierDraws {
            drew: drew_in_draw_step(engine, player),
            would_draw: draw_proposals::would_draw(engine, &[], player),
        },
    }
}

/// Whether the state records a draw of `player` in the draw step that is
/// running.
fn drew_in_draw_step(engine: &MagicEngine, player: PlayerId) -> bool {
    engine.active_flow().turn.step == Some(crate::state::StepKind::Draw)
        && engine
            .player(player)
            .is_some_and(|state| state.turn_usage.drew_in_draw_step)
}

fn draw_options(
    engine: &MagicEngine,
    player: PlayerId,
    offer: &DenialOffer,
    context: DrawStepContext,
    progress: &DenialProgress,
) -> Result<Vec<PendingReplacementOption>, EngineFault> {
    if let Some(options) = offer.options()? {
        return Ok(options);
    }
    let mut options = if context.draw_step {
        draw_source_options(engine, player, context.turn_draw_step)?
    } else {
        Vec::new()
    };
    super::dredge::append_options(engine.rules_query(), player, progress.taken(), &mut options)?;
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
    let context = draw_context(engine, *player, pending_turn_draw_step(engine));
    progress.offer(engine, *player, context).ok()?;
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
        let context = draw_context(engine, *player, pending_turn_draw_step(engine));
        let offer = progress.offer(engine, *player, context).ok()?;
        if matches!(offer, DenialOffer::Order(_)) {
            progress.answer(engine, *player, offer, selection).ok()?;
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

/// Where the replay of a request is among the draws that a body can make.
#[derive(Default)]
struct Walk {
    /// The instructed draw whose draws the replay is among.
    original: Option<u32>,
    /// The next draw within it.
    next: u32,
}

impl Walk {
    /// Go to the draw at `occurrence`, through the draws that asked nothing.
    fn begin(
        &mut self,
        engine: &MagicEngine,
        drawing: PlayerId,
        progress: &mut DenialProgress,
        occurrence: u32,
    ) -> Result<(), EngineFault> {
        let (original, sub) = draw_denial::draw_of(engine.pack.has_draw_bodies(), occurrence);
        if self.original != Some(original) {
            progress.start_original();
            self.original = Some(original);
            self.next = 0;
        }
        let context = draw_context(engine, drawing, pending_turn_draw_step(engine));
        while self.next < sub {
            progress.next_draw()?;
            draw_body::read_after_draws(engine, drawing, progress)?;
            self.next += 1;
            if context.draw_step && mandatory_draw_skip(engine, drawing)? {
                continue;
            }
            match progress.offer(engine, drawing, context)? {
                DenialOffer::Replace(rule) => progress.expand(engine, drawing, rule)?,
                DenialOffer::None => progress.keep(),
                DenialOffer::Order(_) | DenialOffer::Payment(_) => {
                    return Err(EngineFault::InvalidInFlightChoices);
                }
            }
        }
        progress.next_draw()?;
        draw_body::read_after_draws(engine, drawing, progress)?;
        self.next = sub + 1;
        Ok(())
    }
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
    let mut walk = Walk::default();
    let mut current = None;
    let mut settled = true;
    // Another player's draws can come between two draws of this player.
    let mut proposed = false;
    for selection in selections {
        let RuleReplacementProposal::Draw { player, occurrence } = selection.proposal else {
            return Err(EngineFault::InvalidInFlightChoices);
        };
        if player != *drawing {
            // Planning starts a fresh top-of-library cursor when the drawing
            // player changes. A prior player's answers cannot offset this
            // player's revealed card or disclose a future library card.
            proposed |= progress.proposed();
            progress = DenialProgress::after(proposed);
            walk = Walk::default();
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
                progress.keep();
            }
            current = Some(occurrence);
            walk.begin(engine, *drawing, &mut progress, occurrence)?;
            settled = false;
        }
        if settled || !valid_applied_draw(engine, selection) {
            return Err(EngineFault::InvalidInFlightChoices);
        }
        let context = draw_context(engine, *drawing, pending_turn_draw_step(engine));
        let offer = progress.offer(engine, *drawing, context)?;
        match progress.answer(engine, *drawing, offer, selection)? {
            DenialAnswer::Continue => {}
            DenialAnswer::Denied(_) => settled = true,
            DenialAnswer::Replaced(rule) => {
                progress.expand(engine, *drawing, rule)?;
                settled = true;
            }
            DenialAnswer::Kept => {
                progress.keep();
                settled = true;
            }
            DenialAnswer::OtherReplacement => {
                if is_revealed_draw_denial(engine, selection) {
                    return Err(EngineFault::InvalidInFlightChoices);
                }
                if selection.selected.is_none() {
                    progress.keep();
                } else if let Some((source, count)) = super::dredge::selected(engine, selection)? {
                    progress.dredge(source, count)?;
                }
                settled = true;
            }
        }
    }
    if current != Some(*open_occurrence) {
        if !settled {
            progress.keep();
        }
        walk.begin(engine, *drawing, &mut progress, *open_occurrence)?;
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

/// The life that each player gains for a draw step that they skipped.
fn gain_skipped_life(
    engine: &MagicEngine,
    plan: &mut BoundaryPlan,
    gains: Vec<(PlayerId, &i64)>,
) -> Result<(), EngineFault> {
    for (player, life) in gains {
        if let Some(event) = super::effect_creation::life_change_mutation(engine, player, *life)? {
            plan.after.push(event);
        }
    }
    Ok(())
}

/// An optional skip that restricts attacks creates its rule once each turn.
fn restrict_skipping_attackers(
    engine: &MagicEngine,
    selected: &[&RuleReplacementSelection],
    plan: &mut BoundaryPlan,
) -> Result<(), EngineFault> {
    let Some(source) = selected
        .iter()
        .find(|selection| is_attack_restriction_skip(engine, selection))
        .copied()
    else {
        return Ok(());
    };
    let player = engine.active_player().ok_or(EngineFault::DrawPlayer)?;
    if attack_restriction_active(engine, player) {
        return Ok(());
    }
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
    Ok(())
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
    Ok(MagicEventKind::EffectCreated(Box::new(EffectState {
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
    })))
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
    let context = draw_context(engine, *player, pending_turn_draw_step(engine));
    let offer = progress.offer(engine, *player, context)?;
    if let Some(program) = selected.source.and_then(|source| offer.program(source)) {
        return Ok(Some(program));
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
                    | ReplacementChoiceKind::LifeGainAsLoss
                    | ReplacementChoiceKind::LifeGainPrevented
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
                    | ReplacementChoiceKind::CountOfTokens => false,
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
                            | StaticRestriction::DrawRule(_)
                            | StaticRestriction::CountRule(_)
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
        .iter()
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
        | RuleReplacementProposal::TokenCreation { player, .. }
        | RuleReplacementProposal::CountedEvent { player, .. }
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
    let context = draw_context(engine, *player, pending_turn_draw_step(engine));
    let offer = progress.offer(engine, *player, context).ok()?;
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
        DenialOffer::Replace(_) | DenialOffer::None => None,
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
    let context = draw_context(engine, *player, pending_turn_draw_step(engine));
    denial_progress(engine, &cursor.rule_replacement_selections, proposal)
        .and_then(|mut progress| progress.offer(engine, *player, context))
        .is_ok_and(|offer| offer.requires_order())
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
