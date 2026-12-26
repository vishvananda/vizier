//! Warp's alternative-cost announcement and exact-incarnation exile permission.
use super::command::{faulted, rejected};
use super::in_flight::{InFlightAction, InFlightSubject};
use super::{CommandRejection, EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::state::{EffectKind, ModeId, ObjectReference, RuleTag, StackChoices, ZoneKind};
use vizier_content_magic::{
    AbilityDefinition, AbilityZone, AdditionalCostDefinition, CostExprId, NumberExpr,
};
use vizier_core::{ObjectId, PlayerId};

pub(super) const WARP_CAST: RuleTag = RuleTag(70_185);
pub(super) const WARP_PERMISSION: RuleTag = RuleTag(701_851);

pub(super) fn ability(engine: &MagicEngine, object: ObjectId) -> Option<&AbilityDefinition> {
    let mechanic = engine.pack.catalog().registries.mechanics.id_for("warp")?;
    engine
        .pack
        .abilities(engine.card_definition(object)?)
        .into_iter()
        .find(|ability| ability.mechanic == mechanic && ability.activation.is_some())
}

pub(super) fn graveyard_allowed(engine: &MagicEngine, object: ObjectId, player: PlayerId) -> bool {
    engine.object_in_player_region(object, ZoneKind::Graveyard, player)
        && ability(engine, object)
            .is_some_and(|ability| ability.active_zones.zones.contains(&AbilityZone::Graveyard))
}

pub(super) fn can_elect(engine: &MagicEngine, object: ObjectId, player: PlayerId) -> bool {
    ability(engine, object).is_some()
        && (engine.object_in_player_region(object, ZoneKind::Hand, player)
            || graveyard_allowed(engine, object, player))
        && super::delayed_free_cast::cast_context(engine, object, player).is_none()
        && super::cascade::cast_context(engine, object, player).is_none()
}

pub(super) fn cast_modes(engine: &MagicEngine, object: ObjectId, player: PlayerId) -> Vec<ModeId> {
    if graveyard_allowed(engine, object, player) {
        vec![ModeId(2)]
    } else {
        vec![ModeId(1), ModeId(2)]
    }
}

pub(super) fn mode_contract(
    engine: &MagicEngine,
    cursor: &InFlightAction,
) -> Option<(u32, u32, Vec<ModeId>)> {
    let InFlightSubject::Cast(object) = cursor.subject else {
        return None;
    };
    can_elect(engine, object, cursor.decision_player)
        .then(|| (1, 1, cast_modes(engine, object, cursor.decision_player)))
}

pub(super) fn begin(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
) -> MagicOutcome {
    if engine.priority_holder() != Some(meta.player) {
        return rejected(CommandRejection::NoPriority);
    }
    let modes = cast_modes(engine, object, meta.player);
    let cursor = match InFlightAction::for_subject_modes(
        &engine.state,
        meta,
        InFlightSubject::Cast(object),
        1,
        1,
        modes,
    ) {
        Ok(cursor) => cursor,
        Err(error) => return faulted(error),
    };
    engine.in_flight = Some(cursor);
    engine.pending_mode_decision().map_or_else(
        || faulted(EngineFault::DecisionRouting),
        MagicOutcome::SuspendedModes,
    )
}

pub(super) fn resume(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    modes: &[ModeId],
) -> MagicOutcome {
    engine.resume_cast_choices(
        meta,
        object,
        StackChoices {
            warped: if modes == [ModeId(2)] {
                crate::state::WarpCost::Paid
            } else {
                crate::state::WarpCost::Unpaid
            },
            ..Default::default()
        },
    )
}

pub(super) fn cost(engine: &MagicEngine, object: ObjectId) -> Option<(CostExprId, u32)> {
    let ability = ability(engine, object)?;
    let life = match ability.additional_costs.as_slice() {
        [] => 0,
        [AdditionalCostDefinition::PayLife(NumberExpr::Constant(life))] => {
            u32::try_from(*life).ok()?
        }
        _ => return None,
    };
    Some((ability.activation.as_ref()?.mana_cost?, life))
}

/// The warp cost's mana options, each carrying its life payment.
pub(super) fn payment_options(
    engine: &MagicEngine,
    object: ObjectId,
    choices: &StackChoices,
) -> Option<Vec<crate::cardpack::CostPaymentOption>> {
    can_elect(engine, object, engine.owner(object)?).then_some(())?;
    let (cost, life) = cost(engine, object)?;
    let mut options = engine
        .pack
        .locked_cost_payment_options(cost, &choices.variables)?;
    for option in &mut options {
        option.life = option.life.checked_add(life)?;
    }
    Some(options)
}

/// "You may cast it from exile on a later turn" (rule 702.185a).
pub(super) fn can_cast_exiled(engine: &MagicEngine, object: ObjectId, player: PlayerId) -> bool {
    let current = engine.rules_query().active_flow().turn.turn.0;
    exiled_by_warp(engine, object, player).is_some_and(|turn| turn < current)
}

/// The turn in which warp exiled this card, for a warped card that `player`
/// owns in exile (rule 702.185b). Work: one pass over the effects.
pub(super) fn exiled_by_warp(
    engine: &MagicEngine,
    object: ObjectId,
    player: PlayerId,
) -> Option<u64> {
    let query = engine.rules_query();
    let card = query.object(object)?;
    if card.location != query.location(ZoneKind::Exile, None) || query.owner(object) != Some(player)
    {
        return None;
    }
    query.effects().find_map(|(_, effect)| {
        let EffectKind::Query(permission) = &effect.kind else {
            return None;
        };
        let [
            crate::state::TypedValue::Object(reference),
            crate::state::TypedValue::Integer(turn),
        ] = effect.captured.as_slice()
        else {
            return None;
        };
        (permission.query == WARP_PERMISSION
            && permission.kind == crate::state::RuleQueryKind::Permission
            && effect.controller == Some(player)
            && query.duration_active(&effect.duration)
            && super::linked_exile_mana::current_exiled_card(query, reference)
                == Some(ObjectReference::Live(object)))
        .then(|| u64::try_from(turn.get()).ok())
        .flatten()
    })
}

pub(super) fn entry_schedule(
    engine: &MagicEngine,
    spell: ObjectId,
    permanent: ObjectId,
) -> Result<Option<crate::state::MagicEventKind>, EngineFault> {
    let Some(state) = engine.state.objects().get(spell) else {
        return Ok(None);
    };
    let crate::state::ObjectRole::Spell(spell_state) = &state.role else {
        return Ok(None);
    };
    if spell_state.cast_via != crate::state::CastMethod::Alternative(WARP_CAST) {
        return Ok(None);
    }
    let ability = ability(engine, spell).ok_or(EngineFault::AbilityDefinition)?;
    let program = ability
        .programs
        .resolution
        .ok_or(EngineFault::AbilityDefinition)?;
    let effect = engine
        .state
        .effects()
        .next_ids_with_limit(1, super::MAXIMUM_LIVE_ARENA_ENTRIES)
        .map_err(|_| EngineFault::EffectIdentity)?[0];
    super::schedule::program_event(
        engine.rules_query(),
        effect,
        super::schedule::ScheduledProgramContext {
            source: ObjectReference::Live(permanent),
            controller: spell_state.controller,
            provenance_program: program,
        },
        ability.id,
        vizier_rules::ScheduleBoundaryKind::any(vizier_rules::ScheduleStep::End),
        &[],
    )
    .map(Some)
}
