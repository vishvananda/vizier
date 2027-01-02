//! Actions that win the game, exchange control, or change the turn schedule.

use vizier_core::{ObjectId, PlayerId};

use super::core_action_plan::{CoreActionSink, CoreActionSource};
use super::effect_creation::ContinuousEffectContext;
use super::evaluator::CoreActionEffect;
use super::query::RulesQuery;
use super::{EngineFault, MagicEngine};
use crate::state::{EndReason, ObjectReference, ObjectRole, RuleTag};

/// The end reason of a game that an effect states a player wins (CR 104.2b).
const STATED_WIN_RULE: RuleTag = RuleTag(120_006);

pub(super) fn plan(
    engine: &MagicEngine,
    source: &CoreActionSource<'_>,
    action: &CoreActionEffect,
    sink: &mut CoreActionSink<'_>,
) -> Result<(), EngineFault> {
    let query = engine.rules_query();
    if let CoreActionEffect::WinGame { player } = action {
        return win(engine, *player, sink);
    }
    if let CoreActionEffect::GrantExtraTurn { player } = action {
        let at = query.next_timestamp();
        super::turn::push_extra_turn(sink.turn_after, source.source.clone(), *player, at);
        return Ok(());
    }
    if let CoreActionEffect::GrantExtraTurnAfterNext { player } = action {
        let from = source.source.clone();
        let at = query.next_timestamp();
        super::turn::push_turn_after_next(sink.turn_after, from, *player, at);
        return Ok(());
    }
    if let CoreActionEffect::ControlPlayer {
        controller,
        player,
        span,
    } = action
    {
        let from = source.source.clone();
        super::turn::push_player_control(sink.turn_after, *controller, *player, *span, from);
        return Ok(());
    }
    if matches!(action, CoreActionEffect::EndTheTurn) {
        return super::turn_end::plan(engine, source, sink);
    }
    if matches!(action, CoreActionEffect::EndCombatPhase) {
        return super::turn_end::plan_combat(engine, source, sink);
    }
    if let CoreActionEffect::ExchangeControl { objects } = action {
        return exchange_control(query, source, objects, sink);
    }
    if let CoreActionEffect::PassControl { objects, players } = action {
        return pass_control(query, source, objects.iter().zip(players), sink);
    }
    if let CoreActionEffect::SkipTurnPart {
        player,
        part,
        count,
    } = action
    {
        if query.participating_players().contains(player) {
            super::turn::phases::add_skips(sink.turn_after, *player, *part, *count)?;
        }
        return Ok(());
    }
    if let CoreActionEffect::AddTurnPhases { phases, count } = action {
        // Steps that "you get" are not added to another player's turn
        // (rule 500.10a).
        if *phases == vizier_rules::AddedPhaseSet::Upkeep
            && sink.turn_after.player != crate::state::TurnPlayer::Active(source.controller)
        {
            return Ok(());
        }
        return super::turn::phases::add_phases(
            sink.turn_after,
            (*phases, *count),
            &source.source,
            query.next_timestamp(),
        );
    }
    Err(EngineFault::InvalidResolutionEffect)
}

fn win(
    engine: &MagicEngine,
    player: PlayerId,
    sink: &mut CoreActionSink<'_>,
) -> Result<(), EngineFault> {
    // A player who left the game cannot win it (CR 104.2).
    if !engine
        .rules_query()
        .participating_players()
        .contains(&player)
    {
        return Ok(());
    }
    let after = sink
        .after
        .as_deref_mut()
        .ok_or(EngineFault::InvalidResolutionEffect)?;
    after.extend(super::state_based::directed_win(
        engine,
        player,
        EndReason::Rule(STATED_WIN_RULE),
    )?);
    Ok(())
}

/// The controller of a phased-in permanent; `None` if the reference is not one.
fn permanent_controller(
    query: RulesQuery<'_>,
    object: &ObjectReference,
) -> Result<Option<(ObjectId, PlayerId)>, EngineFault> {
    let ObjectReference::Live(object) = object else {
        return Ok(None);
    };
    if !matches!(
        query.object(*object).map(|state| &state.role),
        Some(ObjectRole::Permanent(permanent)) if !permanent.phased_out
    ) {
        return Ok(None);
    }
    Ok(query
        .current_controller(*object)
        .map_err(|_| EngineFault::Characteristics)?
        .map(|controller| (*object, controller)))
}

/// The two sides of an exchange of control that can be made: two permanents
/// with different controllers that may each change (rules 701.12a-b). `None`
/// is an exchange that does nothing.
pub(super) fn exchange_sides(
    query: RulesQuery<'_>,
    objects: &[ObjectReference],
) -> Result<Option<[(ObjectId, PlayerId); 2]>, EngineFault> {
    let [first, second] = objects else {
        return Ok(None);
    };
    let (Some(first), Some(second)) = (
        permanent_controller(query, first)?,
        permanent_controller(query, second)?,
    ) else {
        return Ok(None);
    };
    if first.0 == second.0
        || first.1 == second.1
        || query.controller_change_prohibited(first.0, second.1)?
        || query.controller_change_prohibited(second.0, first.1)?
    {
        return Ok(None);
    }
    Ok(Some([first, second]))
}

/// Both permanents change controller, or neither does (CR 701.12a-b). The
/// work is constant: two permanents and two continuous effects.
fn exchange_control(
    query: RulesQuery<'_>,
    source: &CoreActionSource<'_>,
    objects: &[ObjectReference],
    sink: &mut CoreActionSink<'_>,
) -> Result<(), EngineFault> {
    let Some([(first, first_controller), (second, second_controller)]) =
        exchange_sides(query, objects)?
    else {
        return Ok(());
    };
    for (object, controller) in [(first, second_controller), (second, first_controller)] {
        give(query, source, (object, controller), sink)?;
    }
    Ok(())
}

/// One control effect without an end.
fn give(
    query: RulesQuery<'_>,
    source: &CoreActionSource<'_>,
    (object, controller): (ObjectId, PlayerId),
    sink: &mut CoreActionSink<'_>,
) -> Result<(), EngineFault> {
    let effect_id = sink.effect_ids.next().ok_or(EngineFault::EffectIdentity)?;
    sink.mutations.push(query.controller_effect(
        effect_id,
        ContinuousEffectContext {
            source_object: &source.source,
            color_words: None,
            duration_source: &source.source,
            controller: source.controller,
            provenance_program: source.program,
        },
        object,
        controller,
    ));
    Ok(())
}

/// Each permanent goes to the player beside it in the list, all at the same
/// time (CR 608.2e). A player who left the game gains control of nothing (CR
/// 800.4b), and a permanent that a player can't gain control of stays. Work:
/// one effect for each permanent.
fn pass_control<'a>(
    query: RulesQuery<'_>,
    source: &CoreActionSource<'_>,
    parts: impl Iterator<Item = (&'a ObjectReference, &'a PlayerId)>,
    sink: &mut CoreActionSink<'_>,
) -> Result<(), EngineFault> {
    for (object, &recipient) in parts {
        let Some((object, _)) = permanent_controller(query, object)? else {
            continue;
        };
        if query.player_is_playing(recipient)
            && !query.controller_change_prohibited(object, recipient)?
        {
            give(query, source, (object, recipient), sink)?;
        }
    }
    Ok(())
}
