//! Blitz's alternative-cost election and grants on the entered incarnation.
use super::command::{faulted, rejected};
use super::in_flight::{InFlightAction, InFlightSubject};
use super::{CommandRejection, EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::state::{ModeId, ObjectReference, RuleTag, StackChoices, ZoneKind};
use vizier_content_magic::{AbilityDefinition, AbilityZone};
use vizier_core::{ObjectId, PlayerId};

pub(super) const BLITZ_CAST: RuleTag = RuleTag(70_152);

pub(super) fn ability(engine: &MagicEngine, object: ObjectId) -> Option<&AbilityDefinition> {
    let mechanic = engine.pack.catalog().registries.mechanics.id_for("blitz")?;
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
            || graveyard_allowed(engine, object, player)
            || super::exile_play_permission::allows(engine, player, object)
            || super::library_top_permission::can_cast(engine, player, object, false))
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
    let choices = StackChoices {
        blitzed: if modes == [ModeId(2)] {
            crate::state::BlitzCost::Paid
        } else {
            crate::state::BlitzCost::Unpaid
        },
        ..Default::default()
    };
    engine.resume_cast_choices(meta, object, choices)
}

pub(super) fn selected(engine: &MagicEngine, object: ObjectId) -> bool {
    engine.in_flight.as_ref().is_some_and(|cursor| {
        cursor.subject == InFlightSubject::Cast(object)
            && match &cursor.stage {
                super::in_flight::InFlightStage::Payment(choices)
                | super::in_flight::InFlightStage::Targets { choices, .. }
                | super::in_flight::InFlightStage::Variables { choices, .. } => {
                    choices.blitzed == crate::state::BlitzCost::Paid
                }
                _ => false,
            }
    })
}

pub(super) fn variable_cost(engine: &MagicEngine, object: ObjectId) -> bool {
    ability(engine, object)
        .and_then(|a| a.activation.as_ref()?.mana_cost)
        .and_then(|cost| engine.pack.catalog().cost(cost))
        .is_some_and(|cost| {
            cost.symbols
                .contains(&vizier_content_magic::ManaSymbol::Variable)
        })
}

pub(super) fn minimum_choices(engine: &MagicEngine, object: ObjectId) -> StackChoices {
    let mut choices = StackChoices {
        blitzed: crate::state::BlitzCost::Paid,
        ..Default::default()
    };
    if variable_cost(engine, object) {
        choices
            .variables
            .insert(crate::state::VariableId(0), crate::state::GameInt::ZERO);
    }
    choices
}

pub(super) fn sacrifice_allowed(
    engine: &MagicEngine,
    stack: &ObjectReference,
    target: &crate::state::TargetRef,
    controller: PlayerId,
) -> bool {
    let query = engine.rules_query();
    let blitz = query
        .reference_object(stack)
        .and_then(|object| {
            if let crate::state::ObjectRole::StackAbility(ability) = &object.role {
                engine.pack.catalog().ability(ability.definition)
            } else {
                None
            }
        })
        .is_some_and(|ability| {
            engine.pack.catalog().registries.mechanics.id_for("blitz") == Some(ability.mechanic)
                && ability
                    .link
                    .is_some_and(|link| link.role == vizier_content_magic::AbilityLinkRole::Pair)
        });
    !blitz
        || matches!(target, crate::state::TargetRef::Object(object) if query.controller(*object) == Some(controller))
}

pub(super) fn plan_sacrifice(
    engine: &MagicEngine,
    source: &super::core_action_plan::CoreActionSource<'_>,
    target: &crate::state::TargetRef,
    sink: &mut super::core_action_plan::CoreActionSink<'_>,
) -> Result<(), EngineFault> {
    if sacrifice_allowed(engine, &source.stack_object, target, source.controller)
        && let Some(request) = super::sacrifice::request(engine, target)?
    {
        sink.requests.push(request);
    }
    Ok(())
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
    if spell_state.cast_via != crate::state::CastMethod::Alternative(BLITZ_CAST) {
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
        .next_ids_with_limit(3, super::MAXIMUM_LIVE_ARENA_ENTRIES)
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
    let death = engine
        .pack
        .catalog()
        .ability_on_owner(ability.owner, u32::MAX - ability.ordinal)
        .ok_or(EngineFault::AbilityDefinition)?;
    let source = ObjectReference::Live(permanent);
    let Some(MagicEventKind::EffectCreated(mut death_grant)) =
        engine.rules_query().grant_ability_effect(
            ids[1],
            super::effect_creation::ContinuousEffectContext {
                color_words: None,
                source_object: &source,
                duration_source: &source,
                controller: spell_state.controller,
                provenance_program: program,
            },
            permanent,
            death,
            false,
            true,
        )?
    else {
        return Err(EngineFault::AbilityDefinition);
    };
    death_grant.duration = Duration::Permanent;
    mutations.push(MagicEventKind::EffectCreated(death_grant));
    mutations.push(super::schedule::program_event(
        engine.rules_query(),
        ids[2],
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
