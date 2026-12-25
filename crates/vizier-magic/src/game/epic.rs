//! Epic (rule 702.50a). The face of the spell holds one non-intrinsic trigger
//! at a fixed ordinal. The move of the resolving spell arms it for the rest of
//! the game: at each upkeep of its controller it copies the spell as it last
//! was on the stack. A copy that it makes is marked, so that it does not arm
//! the trigger again (the copy has no epic ability). The armed trigger is also
//! the record that its controller cannot cast spells (rule 702.50b); it is
//! public, and nothing removes it.
//!
//! Work: one indexed lookup for each resolving spell, one pass over the moves
//! of a batch, and one pass over the effects for each test of a cast. There is
//! one effect for each epic spell that resolved.
#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_content_magic::cipher_program::EPIC_ORDINAL;
use vizier_content_magic::{AbilityDefinition, DefinitionCatalog, TriggerEventKind, TriggerStep};
use vizier_core::{ObjectId, PlayerId};

use super::EngineFault;
use super::query::RulesQuery;
use crate::CardPack;
use crate::state::{
    CharacteristicRules, Duration, EffectKind, MagicEventKind, MagicState, ObjectReference,
    ObjectRole, ObjectState, Representation, RuleTag, TypedValue, ZoneChangeBatch,
    ZoneChangeRequest,
};

/// The event kind of the trigger at each upkeep of its controller.
pub(super) const EPIC_SCHEDULE: RuleTag = RuleTag(702_501);
/// Marks the move of a resolved epic spell.
const EPIC_RESOLVED: RuleTag = RuleTag(702_502);
/// Marks a copy that the epic trigger made, and each copy of that copy.
pub(super) const EPIC_COPY: RuleTag = RuleTag(702_503);

pub(super) fn is_ability_for_catalog(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> bool {
    ability.trigger.as_ref().is_some_and(|trigger| {
        trigger.event == TriggerEventKind::StepOrPhase && trigger.step == Some(TriggerStep::Upkeep)
    }) && ability.active_zones.zones == [vizier_content_magic::AbilityZone::Stack]
        && ability
            .programs
            .resolution
            .and_then(|id| catalog.program(id))
            .is_some_and(|program| *program == vizier_content_magic::casualty::copy_program())
}

/// The epic trigger that the face of this spell card holds.
fn face_ability<'a>(pack: &'a CardPack, object: &ObjectState) -> Option<&'a AbilityDefinition> {
    let face = object.representation.card_like()?.face.face;
    let catalog = pack.catalog();
    catalog
        .ability_on_face(face, EPIC_ORDINAL)
        .and_then(|id| catalog.ability(id))
        .filter(|ability| is_ability_for_catalog(catalog, ability))
}

fn is_epic_copy(object: &ObjectState) -> bool {
    object
        .representation
        .card_like()
        .is_some_and(|card| card.face.cast_method == Some(EPIC_COPY))
}

/// Mark the copy that the epic trigger makes.
pub(super) fn mark_copy(object: &mut ObjectState) {
    if let Representation::CardLike(card) = &mut object.representation {
        card.face.cast_method = Some(EPIC_COPY);
    }
}

/// The move of a resolving spell, marked if the spell has epic.
pub(super) fn resolved_move(
    query: RulesQuery<'_>,
    object: ObjectId,
    request: ZoneChangeRequest,
) -> ZoneChangeRequest {
    let epic = request.cast_method.is_none()
        && query.object(object).is_some_and(|row| {
            matches!(row.role, ObjectRole::Spell(_))
                && !is_epic_copy(row)
                && face_ability(query.pack, row).is_some()
        });
    if epic {
        request.with_cast_method(Some(EPIC_RESOLVED))
    } else {
        request
    }
}

/// Arm one trigger for each resolved epic spell of this batch.
pub(super) fn resolved_events(
    state: &MagicState,
    pack: &CardPack,
    rules: &CharacteristicRules,
    requests: &[ZoneChangeRequest],
    batch: &ZoneChangeBatch,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let query = RulesQuery::new(state, pack, rules);
    let mut events = Vec::new();
    for request in requests {
        if request.cast_method != Some(Some(EPIC_RESOLVED)) {
            continue;
        }
        let Some(transition) = batch
            .transitions
            .iter()
            .find(|transition| transition.old_object == request.object)
        else {
            continue;
        };
        let last_known = &transition.last_known;
        let ObjectRole::Spell(spell) = &last_known.object.role else {
            continue;
        };
        let Some(ability) = face_ability(pack, &last_known.object) else {
            continue;
        };
        let id = state
            .effects()
            .next_ids(events.len() + 1)
            .map_err(|_| EngineFault::EffectIdentity)?[events.len()];
        let reference = ObjectReference::LastKnown(last_known.id);
        events.push(super::schedule::effect_event(
            query,
            id,
            super::schedule::DelayedTriggerSpec {
                source: reference.clone(),
                controller: spell.controller,
                program: spell.program,
                ability: ability.id,
                event_kind: EPIC_SCHEDULE,
                captured: vec![TypedValue::Object(reference)],
                cancellation_cost: None,
                duration: Duration::Permanent,
            },
        ));
    }
    Ok(events)
}

/// Whether epic stops this player from casting spells.
pub(super) fn cannot_cast(query: RulesQuery<'_>, player: PlayerId) -> bool {
    query.effects().any(|(_, effect)| {
        effect.controller == Some(player)
            && matches!(&effect.kind, EffectKind::DelayedTrigger(delayed)
                if delayed.event_kind == EPIC_SCHEDULE)
    })
}
