//! Dash's alternative-cost announcement. Entry composes haste and a linked return.
use super::command::{faulted, rejected};
use super::in_flight::{InFlightAction, InFlightSubject};
use super::{CommandRejection, EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::state::{ModeId, ObjectReference, RuleTag, StackChoices, ZoneKind};
use vizier_content_magic::{AbilityDefinition, AdditionalCostDefinition, CostExprId, NumberExpr};
use vizier_core::{ObjectId, PlayerId};

pub(super) const DASH_CAST: RuleTag = RuleTag(70_109);

pub(super) fn ability(engine: &MagicEngine, object: ObjectId) -> Option<&AbilityDefinition> {
    let mechanic = engine.pack.catalog().registries.mechanics.id_for("dash")?;
    engine
        .pack
        .abilities(engine.card_definition(object)?)
        .into_iter()
        .find(|ability| ability.mechanic == mechanic && ability.activation.is_some())
}

pub(super) fn can_elect(engine: &MagicEngine, object: ObjectId, player: PlayerId) -> bool {
    ability(engine, object).is_some()
        && (engine.object_in_player_region(object, ZoneKind::Hand, player)
            || (super::exile_play_permission::allows(engine, player, object)
                && !super::foretell::can_cast(engine, object, player)
                && !super::airbend::can_cast(engine, object, player)
                && !super::plot::can_cast(engine, player, object)))
        && super::delayed_free_cast::cast_context(engine, object, player).is_none()
        && super::cascade::cast_context(engine, object, player).is_none()
}

pub(super) fn cast_modes(engine: &MagicEngine, object: ObjectId, player: PlayerId) -> Vec<ModeId> {
    let _ = (engine, object, player);
    vec![ModeId(1), ModeId(2)]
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
            dashed: if modes == [ModeId(2)] {
                crate::state::DashCost::Paid
            } else {
                crate::state::DashCost::Unpaid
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

pub(super) fn append_entry(
    engine: &MagicEngine,
    spell: ObjectId,
    permanent: ObjectId,
    mutations: &mut Vec<crate::state::MagicEventKind>,
) -> Result<(), EngineFault> {
    use crate::state::{Duration, MagicEventKind, ObjectRole};
    let Some(state) = engine.state.objects().get(spell) else {
        return Ok(());
    };
    let ObjectRole::Spell(spell_state) = &state.role else {
        return Ok(());
    };
    if spell_state.cast_via != crate::state::CastMethod::Alternative(DASH_CAST) {
        return Ok(());
    }
    let ability = ability(engine, spell).ok_or(EngineFault::AbilityDefinition)?;
    let program = ability
        .programs
        .resolution
        .ok_or(EngineFault::AbilityDefinition)?;
    let ids = engine
        .state
        .effects()
        .next_ids_with_limit(2, super::MAXIMUM_LIVE_ARENA_ENTRIES)
        .map_err(|_| EngineFault::EffectIdentity)?;
    let haste = engine
        .pack
        .catalog()
        .registries
        .keywords
        .id_for("Haste")
        .ok_or(EngineFault::Characteristics)?;
    let MagicEventKind::EffectCreated(mut grant) = engine.rules_query().keyword_effect(
        ids[0],
        &ObjectReference::Live(permanent),
        spell_state.controller,
        program,
        permanent,
        haste,
    ) else {
        unreachable!("keyword grant creates an effect");
    };
    grant.duration = Duration::WhileSource(ObjectReference::Live(permanent));
    mutations.push(MagicEventKind::EffectCreated(grant));
    mutations.push(super::schedule::program_event(
        engine.rules_query(),
        ids[1],
        super::schedule::ScheduledProgramContext {
            source: ObjectReference::Live(permanent),
            controller: spell_state.controller,
            provenance_program: program,
        },
        ability.id,
        vizier_rules::ScheduleBoundaryKind::any(vizier_rules::ScheduleStep::End),
        &[],
    )?);
    Ok(())
}
