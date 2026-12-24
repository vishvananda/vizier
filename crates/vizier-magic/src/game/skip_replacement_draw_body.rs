//! The steps of a body in place of a draw, and the order of everything that
//! the draws of one plan leave.

use vizier_rules::DrawRuleStep;

use super::draw_denial::{BodyStep, DenialProgress};
use super::{BoundaryPlan, DrawStep, EngineFault, InitialMutation, MagicEngine};
use crate::game::event_body;
use crate::state::{
    CauseRef, EndReason, MagicEventKind, MagicState, ObjectRole, RegionPlacement, RuleTag,
    RulesSource, TargetRef, ZoneChangeRequest, ZoneKind,
};

/// The end reason of a game that a draw rule states a player wins (CR 104.2b).
const DRAW_WIN_RULE: RuleTag = RuleTag(120_006);

/// Plan one step. A win goes to `win`: it ends the game after what the plan
/// already holds.
pub(super) fn apply(
    engine: &MagicEngine,
    step: BodyStep,
    steps: &mut Vec<DrawStep>,
    win: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    let player = |player| match player {
        vizier_rules::DrawRulePlayer::Drawing => step.drawing,
        vizier_rules::DrawRulePlayer::Controller => step.controller,
    };
    match step.step {
        DrawRuleStep::Draw { .. } => return Err(EngineFault::InvalidResolutionEffect),
        DrawRuleStep::LoseLife {
            player: loser,
            amount,
        } => steps.push(DrawStep::LoseLife(player(loser), amount)),
        DrawRuleStep::WinGame => {
            // A player who left the game cannot win it (CR 104.2).
            if engine
                .rules_query()
                .participating_players()
                .contains(&step.controller)
            {
                win.extend(super::super::state_based::directed_win(
                    engine,
                    step.controller,
                    EndReason::Rule(DRAW_WIN_RULE),
                )?);
            }
        }
        DrawRuleStep::SourceCounters { counter, amount } => steps.push(DrawStep::SourceCounters {
            source: step.source,
            counter,
            amount,
        }),
        DrawRuleStep::EventBody => steps.push(DrawStep::EventBody {
            source: step.source,
            program: step.program,
        }),
    }
    Ok(())
}

/// Let a replay read the condition of a body after the cards that the request
/// has already taken from the library.
pub(super) fn read_after_draws(
    engine: &MagicEngine,
    drawing: vizier_core::PlayerId,
    progress: &mut DenialProgress,
) -> Result<(), EngineFault> {
    if progress.consumed == 0
        || !engine.pack.has_draw_bodies()
        || !engine.pack.guards_static_abilities()
    {
        return Ok(());
    }
    let drawn = InitialMutation::Draw(crate::state::DrawInstruction {
        player: drawing,
        count: i64::try_from(progress.consumed).map_err(|_| EngineFault::DrawCountOverflow)?,
        observation: None,
    });
    progress.view = Some(Box::new(
        engine
            .preview_initial_mutations(
                &engine.state,
                RulesSource::Rule(DRAW_WIN_RULE),
                CauseRef::Rule(DRAW_WIN_RULE),
                vec![drawn],
            )?
            .0,
    ));
    Ok(())
}

/// The plan without its draws and without what follows them.
pub(super) fn prefix(plan: &BoundaryPlan) -> BoundaryPlan {
    let mut prefix = plan.clone();
    prefix.draws.clear();
    prefix.after.clear();
    prefix
}

/// The state after the draws that are already planned, where the condition of
/// a rule is read for the next draw of a body.
pub(super) fn preview(
    engine: &MagicEngine,
    prefix: &BoundaryPlan,
    steps: &[DrawStep],
) -> Result<MagicState, EngineFault> {
    let mut plan = prefix.clone();
    let draws = ordered(engine, &plan.before, steps.to_vec())?;
    plan.ordered_draws.extend(draws);
    engine
        .preview_initial_mutations(
            &engine.state,
            RulesSource::Rule(DRAW_WIN_RULE),
            CauseRef::Rule(DRAW_WIN_RULE),
            super::super::command::initial_mutations(plan).mutations,
        )
        .map(|(state, _)| state)
}

/// The mutations of the planned draws, in the order in which they happen.
/// Life changes read the earlier ones of the same plan.
pub(super) fn ordered(
    engine: &MagicEngine,
    before: &[MagicEventKind],
    steps: Vec<DrawStep>,
) -> Result<Vec<InitialMutation>, EngineFault> {
    let mut mutations = Vec::new();
    let mut projected = before.to_vec();
    let mut revealed = std::collections::BTreeSet::new();
    let mut records = Vec::new();
    for step in steps {
        match step {
            DrawStep::EventBody { source, program } => {
                let query = engine.rules_query();
                if let Some(rule) = event_body::rule_of(query, source, program)? {
                    event_body::record(query, &mut records, vec![rule], &[])?;
                }
            }
            DrawStep::Dredged(dredged) => mutations.extend(dredged),
            DrawStep::Kept(instruction) => {
                mutations.push(InitialMutation::Draw(instruction));
            }
            DrawStep::Skipped(card) => {
                if revealed.insert(card) {
                    mutations.push(InitialMutation::Reveal(card));
                }
            }
            DrawStep::Denied(denial, owner, card) => {
                if let Some(card) = card
                    && revealed.insert(card)
                {
                    mutations.push(InitialMutation::Reveal(card));
                }
                let payment = super::super::additional_cost::life_payment_mutation(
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
                mutations.push(InitialMutation::Events(vec![payment]));
                if let Some(card) = card {
                    mutations.push(InitialMutation::ZoneChanges(vec![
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
            DrawStep::LoseLife(player, amount) => {
                let planned = projected.len();
                super::super::trigger_effect::push_life_change(
                    engine,
                    &mut projected,
                    player,
                    -i64::from(amount),
                )?;
                mutations.push(InitialMutation::Events(projected[planned..].to_vec()));
            }
            DrawStep::SourceCounters {
                source,
                counter,
                amount,
            } => {
                let planned = projected.len();
                super::super::source_counter::change_target(
                    engine,
                    &TargetRef::Object(source),
                    counter,
                    i64::from(amount),
                    &mut projected,
                )?;
                mutations.push(InitialMutation::Events(projected[planned..].to_vec()));
            }
        }
    }
    if !records.is_empty() {
        mutations.push(InitialMutation::Events(records));
    }
    Ok(mutations)
}

#[cfg(test)]
#[path = "skip_replacement_draw_body_tests.rs"]
mod tests;
