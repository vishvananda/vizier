//! Hideaway reuses the private library continuation and the shared partitioner.
use super::Choice;
use crate::game::command::faulted;
use crate::game::resolve::{InstantResolutionEffects, start_resolving};
use crate::game::{EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::state::{
    Duration, EffectKind, EffectState, MagicEventKind, ObjectReference, ObjectRole,
    RegionPlacement, RegionRandomSelectionEvent, RegionReorderEvent, RuleQueryEffect,
    RuleQueryKind, RuleTag, RulesSource, TypedValue, ZoneChangeRequest, ZoneKind,
};
use vizier_core::ObjectId;
use vizier_engine::region_inspection::{InspectionAccess, choose_and_bury};

pub(in crate::game) const HIDEAWAY: RuleTag = RuleTag(702_075);

#[path = "hideaway_knowledge.rs"]
pub(in crate::game) mod knowledge;

#[cfg(test)]
#[path = "hideaway_tests.rs"]
mod tests;

#[cfg(test)]
pub(in crate::game) fn assert_hideaway_runtime_contract() {
    tests::hideaway_choice_is_private_mandatory_and_replayable();
}

pub(super) struct Partition<'a> {
    pub(super) engine: &'a MagicEngine,
    pub(super) order: &'a [ObjectId],
    pub(super) random: Option<MagicEventKind>,
    pub(super) region: crate::state::RegionId,
}

impl InspectionAccess for Partition<'_> {
    type Item = ObjectId;
    type Error = EngineFault;

    fn ordered_items(&self) -> &[ObjectId] {
        self.order
    }

    fn random_order(&mut self, items: &mut [ObjectId]) -> Result<(), EngineFault> {
        let before = self.engine.state.rng;
        let (selected, after, draws) =
            crate::game::random_discard::select(items.to_vec(), items.len(), before)?;
        self.random = Some(MagicEventKind::RegionRandomSelection(Box::new(
            RegionRandomSelectionEvent {
                game: self.engine.state.active_game_id(),
                region: self.region,
                candidates: items.to_vec(),
                selected: selected.clone(),
                rng_before: before,
                rng_after: after,
                draws,
            },
        )));
        items.copy_from_slice(&selected);
        Ok(())
    }
}

pub(super) fn finish(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack: ObjectId,
    choice: &Choice,
    selected: Option<ObjectId>,
) -> MagicOutcome {
    let plan = plan(engine, stack, choice, selected);
    match plan {
        Ok(mutations) => crate::game::library_top_exile::finish_resolution_instant(
            meta,
            stack,
            engine,
            InstantResolutionEffects {
                mutations,
                ..Default::default()
            },
        ),
        Err(error) => faulted(error),
    }
}

fn plan(
    engine: &MagicEngine,
    stack: ObjectId,
    choice: &Choice,
    selected: Option<ObjectId>,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let region = engine
        .active_game()
        .regions
        .get(choice.region)
        .ok_or(EngineFault::ProgramEvaluation)?;
    let mut adapter = Partition {
        engine,
        order: &region.loose_objects,
        random: None,
        region: choice.region,
    };
    let partition = choose_and_bury(&mut adapter, choice.top.len(), selected)
        .map_err(|_| EngineFault::InvalidInFlightCursor)?;
    if partition
        .inspected
        .iter()
        .rev()
        .copied()
        .collect::<Vec<_>>()
        != choice.top
    {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    let mut mutations = vec![start_resolving(engine, stack)];
    if let Some(event) = adapter.random {
        mutations.push(event);
    }
    if let Some(card) = selected {
        exile(engine, stack, card, &mut mutations)?;
    }
    let before = region
        .loose_objects
        .iter()
        .copied()
        .filter(|card| Some(*card) != selected)
        .collect::<Vec<_>>();
    let after = partition.remaining;
    if after != before {
        mutations.push(MagicEventKind::RegionReordered(RegionReorderEvent {
            game: engine.state.active_game_id(),
            region: choice.region,
            before,
            after,
            affected: choice
                .top
                .iter()
                .copied()
                .filter(|card| Some(*card) != selected)
                .collect(),
            before_identity_epoch: region.identity_epoch,
            after_identity_epoch: region
                .identity_epoch
                .checked_add(1)
                .ok_or(EngineFault::ProgramEvaluation)?,
        }));
    }
    Ok(mutations)
}

fn exile(
    engine: &MagicEngine,
    stack: ObjectId,
    card: ObjectId,
    mutations: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    let Some(ObjectRole::StackAbility(ability)) =
        engine.state.objects().get(stack).map(|object| &object.role)
    else {
        return Err(EngineFault::StackObject);
    };
    let definition = engine
        .pack
        .catalog()
        .ability(ability.definition)
        .ok_or(EngineFault::AbilityDefinition)?;
    let link = definition.link.ok_or(EngineFault::AbilityDefinition)?;
    let request = ZoneChangeRequest::move_to(
        card,
        engine.state.active_game_id(),
        engine.location(ZoneKind::Exile, None),
        RegionPlacement::Top,
        ObjectRole::ZoneCard,
    )
    .with_face_down(Some(crate::game::face_down_cast::FACE_DOWN_EXILED_CARD));
    let batch = engine
        .zone_batch(std::slice::from_ref(&request))
        .map_err(|_| EngineFault::ZoneChange)?;
    let exiled = batch
        .transitions
        .iter()
        .flat_map(|transition| &transition.successors)
        .find(|successor| successor.object.location == engine.location(ZoneKind::Exile, None))
        .map(|successor| successor.object.id);
    mutations.push(MagicEventKind::ZoneChanged(batch));
    if let Some(card) = exiled {
        let id = engine
            .state
            .effects()
            .next_ids_with_limit(1, crate::game::MAXIMUM_LIVE_ARENA_ENTRIES)
            .map_err(|_| EngineFault::EffectIdentity)?[0];
        if let Some(event) = crate::game::knowledge::moved_object_mutation(
            engine.rules_query(),
            &RulesSource::Rule(HIDEAWAY),
            ability.controller,
            &request,
            card,
        )? {
            mutations.push(event);
        }
        // The record of the source takes the card too (rule 607.2a), for
        // an ability of the card that reads "cards exiled with" it.
        if let Some(holder) = crate::game::exile_record::source_holder(
            &engine.pack,
            ability.definition,
            &ability.source,
        ) && let Some(record) =
            crate::game::exile_record::entries(&engine.state, holder, &[card])
        {
            mutations.push(record);
        }
        mutations.push(MagicEventKind::EffectCreated(Box::new(EffectState {
            id,
            game: engine.state.active_game_id(),
            flow: Some(engine.active_flow_id()),
            source: RulesSource::Object(ability.source.clone()),
            controller: Some(ability.controller),
            created_at: engine.state.next_timestamp,
            duration: Duration::Permanent,
            program: ability.program,
            kind: EffectKind::Query(RuleQueryEffect {
                kind: RuleQueryKind::Permission,
                query: HIDEAWAY,
                predicate: None,
                priority: 0,
            }),
            captured: vec![
                TypedValue::Object(ObjectReference::Live(card)),
                TypedValue::Integer(i64::from(link.group).into()),
            ],
        })));
    }
    Ok(())
}

pub(in crate::game) fn return_card(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack: ObjectId,
    ability: &crate::state::StackAbilityState,
) -> MagicOutcome {
    let result = return_plan(engine, ability);
    match result {
        Ok((mut mutations, requests)) => {
            mutations.insert(0, start_resolving(engine, stack));
            crate::game::library_top_exile::finish_resolution_instant(
                meta,
                stack,
                engine,
                InstantResolutionEffects {
                    mutations,
                    requests,
                    ..Default::default()
                },
            )
        }
        Err(error) => faulted(error),
    }
}

fn return_plan(
    engine: &MagicEngine,
    ability: &crate::state::StackAbilityState,
) -> Result<(Vec<MagicEventKind>, Vec<ZoneChangeRequest>), EngineFault> {
    let group = engine
        .pack
        .catalog()
        .ability(ability.definition)
        .and_then(|definition| definition.link)
        .ok_or(EngineFault::AbilityDefinition)?
        .group;
    let mut mutations = Vec::new();
    let mut requests = Vec::new();
    for (id, effect) in engine.state.active_effects() {
        if effect.source != RulesSource::Object(ability.source.clone()) {
            continue;
        }
        let EffectKind::Query(query) = &effect.kind else {
            continue;
        };
        if query.query != HIDEAWAY {
            continue;
        }
        let [TypedValue::Object(card), TypedValue::Integer(link)] = effect.captured.as_slice()
        else {
            return Err(EngineFault::InvalidResolutionEffect);
        };
        if *link != i64::from(group).into() {
            continue;
        }
        mutations.push(MagicEventKind::EffectRemoved {
            effect: id,
            before: Box::new(effect.clone()),
        });
        let ObjectReference::Live(card) = card else {
            continue;
        };
        if engine
            .state
            .active_object(*card)
            .is_none_or(|object| object.location != engine.location(ZoneKind::Exile, None))
        {
            continue;
        }
        let owner = engine.owner(*card).ok_or(EngineFault::CreatureOwner)?;
        requests.push(ZoneChangeRequest::move_to(
            *card,
            engine.state.active_game_id(),
            engine.location(ZoneKind::Hand, Some(owner)),
            RegionPlacement::Top,
            ObjectRole::ZoneCard,
        ));
    }
    Ok((mutations, requests))
}
