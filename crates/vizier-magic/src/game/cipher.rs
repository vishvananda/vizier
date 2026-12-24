//! CR 702.99: encoding is a grant linked to two exact object incarnations.
use super::command::BoundaryPlan;
use super::query::{RulesQuery, predicate_matches};
use super::{EngineFault, MagicEngine};
use crate::state::{
    CardSubstrate, DamageEvent, DamageRecipient, Duration, MagicEventKind, ObjectReference,
    ObjectRole, RegionPlacement, RulesSource, TargetRef, TypedValue, ZoneChangeRequest, ZoneKind,
};
use vizier_content_magic::{AbilityDefinition, DefinitionCatalog, TargetPredicate};
use vizier_core::{EventSeq, ObjectId, PlayerId};

pub(super) const CIPHER_CAST: crate::state::RuleTag = crate::state::RuleTag(70_299);
#[path = "cipher_cast.rs"]
pub(super) mod casting;

pub(super) fn is_trigger(catalog: &DefinitionCatalog, ability: &AbilityDefinition) -> bool {
    ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .is_some_and(vizier_content_magic::cipher_program::is_cast_copy)
}

pub(super) fn candidates(
    query: RulesQuery<'_>,
    object: ObjectId,
) -> Result<Vec<ObjectId>, EngineFault> {
    let Some(state) = query.object(object) else {
        return Ok(Vec::new());
    };
    let ObjectRole::Spell(spell) = &state.role else {
        return Ok(Vec::new());
    };
    if !state
        .representation
        .card_like()
        .is_some_and(|card| matches!(card.substrate, CardSubstrate::Components { .. }))
    {
        return Ok(Vec::new());
    }
    let kind = query
        .pack
        .creature_type()
        .ok_or(EngineFault::Characteristics)?;
    let predicate = TargetPredicate::SourceControllerPermanentTypes(vec![kind]);
    Ok(query
        .objects_in(query.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .filter(|id| {
            predicate_matches(
                query,
                &predicate,
                spell.controller,
                None,
                &TargetRef::Object(*id),
            )
        })
        .collect())
}

pub(super) fn encode(
    engine: &MagicEngine,
    spell: ObjectId,
    bearer: ObjectId,
) -> Result<BoundaryPlan, EngineFault> {
    let query = engine.rules_query();
    if !candidates(query, spell)?.contains(&bearer) {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    let ObjectRole::Spell(state) = &query.object(spell).ok_or(EngineFault::StackObject)?.role
    else {
        return Err(EngineFault::StackObject);
    };
    let face = query
        .object(spell)
        .and_then(|row| row.representation.card_like())
        .ok_or(EngineFault::SpellDefinition)?
        .face
        .face;
    let trigger = query
        .pack
        .catalog()
        .abilities
        .iter()
        .find(|ability| {
            ability.owner == vizier_content_magic::AbilityOwner::Face(face)
                && is_trigger(query.pack.catalog(), ability)
        })
        .ok_or(EngineFault::AbilityDefinition)?;
    let batch = engine
        .zone_batch(&[ZoneChangeRequest::move_to(
            spell,
            query.address().game,
            query.location(ZoneKind::Exile, None),
            RegionPlacement::Top,
            ObjectRole::ZoneCard,
        )])
        .map_err(|_| EngineFault::ZoneChange)?;
    let mut mutations = Vec::new();
    if let Some(exiled) = batch
        .transitions
        .first()
        .and_then(|row| row.successors.first())
        .filter(|row| row.object.location == query.location(ZoneKind::Exile, None))
    {
        let source = ObjectReference::Live(exiled.object.id);
        let id = engine
            .state
            .effects()
            .next_ids(1)
            .map_err(|_| EngineFault::EffectIdentity)?[0];
        let Some(MagicEventKind::EffectCreated(mut effect)) = query.grant_ability_effect(
            id,
            super::effect_creation::ContinuousEffectContext {
                color_words: None,
                source_object: &source,
                duration_source: &source,
                controller: state.controller,
                provenance_program: state.program,
            },
            bearer,
            trigger.id,
            false,
            true,
        )?
        else {
            return Err(EngineFault::Characteristics);
        };
        effect.duration = Duration::WhileSource(source);
        mutations.push(MagicEventKind::EffectCreated(effect));
    }
    mutations.insert(0, MagicEventKind::ZoneChanged(batch));
    Ok(BoundaryPlan {
        middle: mutations,
        ..BoundaryPlan::default()
    })
}

pub(super) fn collect(
    query: RulesQuery<'_>,
    host: ObjectId,
    controller: PlayerId,
    ability: &AbilityDefinition,
    event: (&DamageEvent, EventSeq),
    output: &mut Vec<super::triggers::ObservedTrigger>,
) -> Result<(), EngineFault> {
    let instances = query
        .granted_ability_instances(host, ability.id)
        .map_err(|_| EngineFault::Characteristics)?;
    for id in instances {
        let effect = query.effect(id).ok_or(EngineFault::EffectIdentity)?;
        let RulesSource::Object(ObjectReference::Live(card)) = effect.source else {
            continue;
        };
        if query
            .object(card)
            .is_none_or(|row| row.location != query.location(ZoneKind::Exile, None))
        {
            continue;
        }
        for recipient in event
            .0
            .assignments
            .iter()
            .filter(|assignment| {
                assignment.combat && assignment.source == ObjectReference::Live(host)
            })
            .flat_map(|assignment| &assignment.recipients)
        {
            if let DamageRecipient::Player { amount, .. } = recipient
                && amount.get() > 0
            {
                output.push(super::triggers::ObservedTrigger {
                    address: query.address(),
                    ability: ability.clone(),
                    source: ObjectReference::Live(host),
                    controller,
                    caused_by: event.1,
                    captured: vec![TypedValue::Object(ObjectReference::Live(card))],
                });
            }
        }
    }
    Ok(())
}

pub(super) struct Observer<'a> {
    query: RulesQuery<'a>,
    host: (ObjectId, PlayerId),
    event: (&'a DamageEvent, EventSeq),
    seen: std::collections::BTreeSet<vizier_content_magic::AbilityDefId>,
}
impl<'a> Observer<'a> {
    pub(super) fn new(
        query: RulesQuery<'a>,
        host: (ObjectId, PlayerId),
        event: (&'a DamageEvent, EventSeq),
    ) -> Self {
        Self {
            query,
            host,
            event,
            seen: std::collections::BTreeSet::new(),
        }
    }
    pub(super) fn collect(
        &mut self,
        ability: &AbilityDefinition,
        output: &mut Vec<super::triggers::ObservedTrigger>,
    ) -> Result<bool, EngineFault> {
        if !is_trigger(self.query.pack.catalog(), ability) {
            return Ok(false);
        }
        if self.seen.insert(ability.id) {
            collect(
                self.query,
                self.host.0,
                self.host.1,
                ability,
                self.event,
                output,
            )?;
        }
        Ok(true)
    }
}
