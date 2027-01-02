//! CR 702.88: exile a resolving hand-cast spell and arm one optional next-upkeep cast.

use vizier_content_magic::AbilityDefinition;
use vizier_core::{ObjectId, PlayerId};
use vizier_rules::ActionKind;

use super::query::RulesQuery;
use super::{EngineFault, MagicEngine};
use crate::CardPack;
use crate::state::{
    CastMethod, CharacteristicRules, Duration, MagicEventKind, MagicState, ObjectReference,
    ObjectRole, RegionPlacement, RuleTag, TypedValue, ZoneChangeBatch, ZoneChangeRequest, ZoneKind,
};

pub(super) const REBOUND_CAST: RuleTag = RuleTag(70_288);

pub(super) fn is_ability(pack: &CardPack, ability: &AbilityDefinition) -> bool {
    is_ability_for_catalog(pack.catalog(), ability)
}

pub(super) fn is_ability_for_catalog(
    catalog: &vizier_content_magic::DefinitionCatalog,
    ability: &AbilityDefinition,
) -> bool {
    ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .is_some_and(|program| {
            super::program_action::contains(&program.operations, ActionKind::ReboundChoice)
        })
}

fn ability(query: RulesQuery<'_>, object: ObjectId) -> Option<&AbilityDefinition> {
    let characteristics = query.current_characteristics_shared(object).ok()?;
    characteristics
        .abilities
        .iter()
        .filter_map(|id| query.pack.catalog().ability(*id))
        .find(|ability| is_ability(query.pack, ability))
}

pub(super) fn replacement_move<'a>(
    query: impl Into<RulesQuery<'a>>,
    object: ObjectId,
) -> Option<ZoneChangeRequest> {
    let query = query.into();
    let ObjectRole::Spell(spell) = &query.object(object)?.role else {
        return None;
    };
    if spell.cast_via != CastMethod::Copy
        && spell.cast_from == query.location(ZoneKind::Hand, Some(spell.controller))
        && (ability(query, object).is_some()
            || matches!(
                super::standing_spells::rebound_rule(query, spell.controller, Some(object)),
                Ok(Some(_))
            )
            || matches!(
                super::spell_change::bound_rebound(query, object),
                Ok(Some(_))
            ))
    {
        return Some(
            ZoneChangeRequest::move_to(
                object,
                query.address().game,
                query.location(ZoneKind::Exile, None),
                RegionPlacement::Top,
                ObjectRole::ZoneCard,
            )
            .with_cast_method(Some(REBOUND_CAST)),
        );
    }
    None
}

/// Bind the delayed trigger to the actual exile successor, never a component lookup.
pub(super) fn exile_events(
    state: &MagicState,
    pack: &CardPack,
    rules: &CharacteristicRules,
    batch: &ZoneChangeBatch,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let query = RulesQuery::new(state, pack, rules);
    let mut events = Vec::new();
    for transition in &batch.transitions {
        let ObjectRole::Spell(spell) = &transition.last_known.object.role else {
            continue;
        };
        for successor in &transition.successors {
            let object = &successor.object;
            if object.location != query.location(ZoneKind::Exile, None)
                || !matches!(&object.representation, crate::state::Representation::CardLike(card)
                    if card.face.cast_method == Some(REBOUND_CAST))
            {
                continue;
            }
            let printed = transition
                .last_known
                .characteristics
                .abilities
                .iter()
                .filter_map(|id| pack.catalog().ability(*id))
                .find(|ability| is_ability(pack, ability));
            let ability = if let Some(printed) = printed {
                printed.id
            } else if let Some(bound) =
                super::spell_change::bound_rebound(query, transition.last_known.object.id)?
            {
                bound
            } else if let Some(linked) =
                super::standing_spells::rebound_rule(query, spell.controller, None)?
            {
                linked
            } else {
                continue;
            };
            let id = state
                .effects()
                .next_ids(events.len() + 1)
                .map_err(|_| EngineFault::EffectIdentity)?[events.len()];
            events.push(super::schedule::effect_event(
                query,
                id,
                super::schedule::DelayedTriggerSpec {
                    source: ObjectReference::Live(object.id),
                    controller: spell.controller,
                    program: spell.program,
                    ability,
                    event_kind: super::schedule::schedule_event_kind(
                        vizier_rules::ScheduleBoundaryKind::controller(
                            vizier_rules::ScheduleStep::Upkeep,
                        ),
                    ),
                    captured: vec![TypedValue::Object(ObjectReference::Live(object.id))],
                    cancellation_cost: None,
                    duration: Duration::Permanent,
                },
            ));
        }
    }
    Ok(events)
}

pub(super) fn is_stack_ability(engine: &MagicEngine, object: ObjectId) -> bool {
    let Some(state) = engine.state.objects().get(object) else {
        return false;
    };
    let ObjectRole::StackAbility(ability) = &state.role else {
        return false;
    };
    engine
        .pack
        .catalog()
        .ability(ability.definition)
        .is_some_and(|ability| is_ability(&engine.pack, ability))
}

pub(super) fn stack_source(engine: &MagicEngine, object: ObjectId) -> Option<(ObjectId, PlayerId)> {
    let ObjectRole::StackAbility(ability) = &engine.state.objects().get(object)?.role else {
        return None;
    };
    if !is_ability(
        &engine.pack,
        engine.pack.catalog().ability(ability.definition)?,
    ) {
        return None;
    }
    let [TypedValue::Object(ObjectReference::Live(card))] = ability.captured.as_slice() else {
        return None;
    };
    Some((*card, ability.controller))
}

pub(super) fn cast_context(
    engine: &MagicEngine,
    card: ObjectId,
    player: PlayerId,
) -> Option<ObjectId> {
    let stack = *engine.stack_objects().last()?;
    (stack_source(engine, stack) == Some((card, player))
        && engine.state.active_object(card)?.location == engine.location(ZoneKind::Exile, None))
    .then_some(stack)
}
