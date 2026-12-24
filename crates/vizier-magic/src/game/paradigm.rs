//! Paradigm (rule 702.192a). A resolving spell with the companion ability is
//! exiled instead of going to the graveyard. The first time that happens to a
//! card of a player, one delayed trigger is armed that stays for the rest of
//! the game: at each of the player's first main phases it casts a copy of the
//! exiled card with the free cast that cipher uses. The face holds that
//! trigger as a non-intrinsic ability at a fixed ordinal.
//!
//! The armed trigger is also the record that a spell of this name has resolved
//! for the player. A copy of the spell does not arm it, because the copy does
//! not stay in exile.
//!
//! Work: one indexed lookup for each resolving spell, and one pass over the
//! effects for each resolved paradigm card.
#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_content_magic::cipher_program::PARADIGM_ORDINAL;
use vizier_content_magic::{AbilityDefinition, DefinitionCatalog, TriggerEventKind, TriggerStep};
use vizier_core::ObjectId;

use super::EngineFault;
use super::query::RulesQuery;
use crate::CardPack;
use crate::state::{
    CardSubstrate, CharacteristicRules, Duration, EffectKind, MagicEventKind, MagicState,
    ObjectReference, ObjectRole, ObjectState, RegionPlacement, RuleTag, TypedValue,
    ZoneChangeBatch, ZoneChangeRequest, ZoneKind,
};

/// Marks the exile successor of a resolved paradigm spell.
pub(super) const PARADIGM_EXILE: RuleTag = RuleTag(702_192);
/// The event kind of the trigger at each first main phase of its controller.
pub(super) const PARADIGM_SCHEDULE: RuleTag = RuleTag(702_193);

pub(super) fn is_ability_for_catalog(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> bool {
    super::cipher::is_trigger(catalog, ability)
        && ability.trigger.as_ref().is_some_and(|trigger| {
            trigger.event == TriggerEventKind::StepOrPhase
                && trigger.step == Some(TriggerStep::FirstMainPhase)
        })
}

/// The paradigm trigger that the face of this spell card holds.
fn face_ability<'a>(pack: &'a CardPack, object: &ObjectState) -> Option<&'a AbilityDefinition> {
    let face = object.representation.card_like()?.face.face;
    let catalog = pack.catalog();
    catalog
        .ability_on_face(face, PARADIGM_ORDINAL)
        .and_then(|id| catalog.ability(id))
        .filter(|ability| is_ability_for_catalog(catalog, ability))
}

/// The move of a resolving paradigm spell. `None` is another spell.
pub(super) fn replacement_move<'a>(
    query: impl Into<RulesQuery<'a>>,
    object: ObjectId,
) -> Option<ZoneChangeRequest> {
    let query = query.into();
    let row = query.object(object)?;
    if !matches!(row.role, ObjectRole::Spell(_)) {
        return None;
    }
    face_ability(query.pack, row)?;
    Some(
        ZoneChangeRequest::move_to(
            object,
            query.address().game,
            query.location(ZoneKind::Exile, None),
            RegionPlacement::Top,
            ObjectRole::ZoneCard,
        )
        .with_cast_method(Some(PARADIGM_EXILE)),
    )
}

/// Arm the trigger for the exiled card of each resolved paradigm spell.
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
            if !object.representation.card_like().is_some_and(|card| {
                card.face.cast_method == Some(PARADIGM_EXILE)
                    && matches!(card.substrate, CardSubstrate::Components { .. })
            }) || object.location != query.location(ZoneKind::Exile, None)
            {
                continue;
            }
            let Some(ability) = face_ability(pack, object) else {
                continue;
            };
            let armed = query.effects().any(|(_, effect)| {
                effect.controller == Some(spell.controller)
                    && matches!(&effect.kind, EffectKind::DelayedTrigger(delayed)
                        if delayed.event_kind == PARADIGM_SCHEDULE && delayed.ability == ability.id)
            });
            if armed {
                continue;
            }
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
                    ability: ability.id,
                    event_kind: PARADIGM_SCHEDULE,
                    captured: vec![TypedValue::Object(ObjectReference::Live(object.id))],
                    cancellation_cost: None,
                    duration: Duration::Permanent,
                },
            ));
        }
    }
    Ok(events)
}
