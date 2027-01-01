//! CR 714: lore advances chapters, and the final chapter keeps its Saga alive.
use super::EngineFault;
pub(crate) use super::counter_kind::LORE_COUNTER;
use super::query::RulesQuery;
use super::triggers::ObservedTrigger;
use crate::state::CounterKindId;
use crate::state::{
    CommittedEvent, CurrentCharacteristics, GameInt, MagicEventKind, ObjectReference, ObjectRole,
    ObjectState, RegionPlacement, ZoneChangeRequest, ZoneKind, ZoneMoveReason,
};
use vizier_content_magic::{AbilityDefId, AbilityDefinition, AbilityZone, TriggerEventKind};
use vizier_core::{ObjectId, PlayerId};

#[cfg(test)]
#[path = "saga_final_chapter_tests.rs"]
mod final_chapter_tests;
#[cfg(test)]
#[path = "saga_tests.rs"]
pub(crate) mod tests;

fn chapters(ability: &AbilityDefinition) -> impl Iterator<Item = u32> + '_ {
    ability
        .trigger
        .iter()
        .flat_map(|trigger| {
            std::iter::once(trigger.event).chain(trigger.additional_events.iter().copied())
        })
        .filter_map(|event| match event {
            TriggerEventKind::SagaChapter(chapter) => Some(chapter),
            _ => None,
        })
}

pub(super) fn entry_lore(
    pack: &crate::CardPack,
    abilities: &[vizier_content_magic::AbilityDefId],
) -> Option<GameInt> {
    abilities
        .iter()
        .filter_map(|id| pack.catalog().ability(*id))
        .filter_map(|ability| match ability.owner {
            vizier_content_magic::AbilityOwner::Face(face) => pack.catalog().face(face),
            vizier_content_magic::AbilityOwner::Token(_) => None,
        })
        .any(|face| {
            pack.catalog()
                .registries
                .subtypes
                .id_for("Saga")
                .is_some_and(|saga| face.type_line.subtypes.contains(&saga))
        })
        .then_some(GameInt::new(1))
}

pub(super) fn advance_lore(
    query: RulesQuery<'_>,
    player: PlayerId,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let mut mutations = Vec::new();
    for source in query.objects_in(query.location(ZoneKind::Battlefield, None)) {
        let Some(object) = query.object(*source) else {
            continue;
        };
        if !matches!(&object.role, ObjectRole::Permanent(permanent) if !permanent.phased_out) {
            continue;
        }
        let current = query
            .current_characteristics_shared(*source)
            .map_err(|_| EngineFault::Characteristics)?;
        if current.controller != Some(player)
            || !query
                .pack
                .catalog()
                .registries
                .subtypes
                .id_for("Saga")
                .is_some_and(|saga| current.type_line.subtypes.contains(&saga))
            // Only a Saga with a chapter ability gets a counter (rule 714.3c).
            || frame(query.pack, &current.abilities).is_none()
        {
            continue;
        }
        super::source_counter::change_target(
            query,
            &crate::state::TargetRef::Object(*source),
            vizier_content_magic::CounterKind::Lore.runtime_tag(),
            1,
            &mut mutations,
        )?;
    }
    Ok(mutations)
}

pub(super) fn collect_triggers(
    state: &crate::state::MagicState,
    queries: super::query_environment::RulesEnvironment<'_>,
    event: &CommittedEvent,
    output: &mut Vec<ObservedTrigger>,
) -> Result<(), EngineFault> {
    let observes = match &event.kind {
        MagicEventKind::ObjectCounterChanged { kind, .. } => *kind == LORE_COUNTER,
        MagicEventKind::ObjectCreated { object, .. } => object.counters.contains_key(&LORE_COUNTER),
        MagicEventKind::ZoneChanged(batch) => batch
            .transitions
            .iter()
            .flat_map(|transition| &transition.successors)
            .any(|successor| successor.object.counters.contains_key(&LORE_COUNTER)),
        _ => false,
    };
    if !observes {
        return Ok(());
    }
    let Ok(query) = queries.for_flow(state, state.active_flow_address()) else {
        return Ok(());
    };
    match &event.kind {
        MagicEventKind::ObjectCounterChanged {
            object,
            kind,
            before,
            after,
            ..
        } if *kind == LORE_COUNTER => {
            observe(
                query,
                *object,
                before.get(),
                after.get(),
                event.sequence,
                output,
            )?;
        }
        MagicEventKind::ObjectCreated { object, .. }
            if object.location == query.location(ZoneKind::Battlefield, None) =>
        {
            let count = object
                .counters
                .get(&LORE_COUNTER)
                .copied()
                .unwrap_or(GameInt::ZERO)
                .get();
            observe_entry(query, object.id, count, event.sequence, output)?;
        }
        MagicEventKind::ZoneChanged(batch) => {
            for transition in &batch.transitions {
                for successor in &transition.successors {
                    if successor.to.location == query.location(ZoneKind::Battlefield, None) {
                        let count = successor
                            .object
                            .counters
                            .get(&LORE_COUNTER)
                            .copied()
                            .unwrap_or(GameInt::ZERO)
                            .get();
                        observe_entry(query, successor.object.id, count, event.sequence, output)?;
                    }
                }
            }
        }
        _ => {}
    }
    Ok(())
}

fn observe_entry(
    query: RulesQuery<'_>,
    source: ObjectId,
    count: i64,
    caused_by: vizier_core::EventSeq,
    output: &mut Vec<ObservedTrigger>,
) -> Result<(), EngineFault> {
    let ahead = frame(
        query.pack,
        &query
            .current_characteristics_shared(source)
            .map_err(|_| EngineFault::Characteristics)?
            .abilities,
    )
    .is_some_and(|(_, ahead)| ahead);
    observe(
        query,
        source,
        if ahead { count - 1 } else { 0 },
        count,
        caused_by,
        output,
    )
}

fn observe(
    query: RulesQuery<'_>,
    source: ObjectId,
    before: i64,
    after: i64,
    caused_by: vizier_core::EventSeq,
    output: &mut Vec<ObservedTrigger>,
) -> Result<(), EngineFault> {
    if before >= after {
        return Ok(());
    }
    let Some(object) = query.object(source) else {
        return Ok(());
    };
    if !matches!(&object.role, ObjectRole::Permanent(permanent) if !permanent.phased_out) {
        return Ok(());
    }
    let current = query
        .current_characteristics_shared(source)
        .map_err(|_| EngineFault::Characteristics)?;
    let controller = current.controller.ok_or(EngineFault::TriggerPlayer)?;
    for ability in current
        .abilities
        .iter()
        .filter_map(|id| query.pack.catalog().ability(*id))
    {
        if !ability
            .active_zones
            .zones
            .contains(&AbilityZone::Battlefield)
        {
            continue;
        }
        for chapter in crossed_chapters(chapters(ability), before, after) {
            let mut chapter_ability = ability.clone();
            if query.pack.has_final_chapter_observers()
                && let Some(trigger) = &mut chapter_ability.trigger
            {
                // Each chapter symbol is a separate ability, even when
                // multiple symbols share text (rule 714.2c).
                record_chapter(trigger, chapter);
            }
            output.push(ObservedTrigger {
                address: query.address(),
                ability: chapter_ability,
                source: ObjectReference::Live(source),
                controller,
                caused_by,
                captured: Vec::new(),
            });
        }
    }
    Ok(())
}

/// Each chapter symbol crossed by one lore increase triggers separately.
fn crossed_chapters(
    chapters: impl Iterator<Item = u32>,
    before: i64,
    after: i64,
) -> impl Iterator<Item = u32> {
    chapters.filter(move |chapter| before < i64::from(*chapter) && i64::from(*chapter) <= after)
}

/// A transient observation names the chapter symbol that triggered, even
/// when the catalog groups several symbols with a shared effect.
fn record_chapter(trigger: &mut vizier_content_magic::TriggerDefinition, chapter: u32) {
    trigger.event = TriggerEventKind::SagaChapter(chapter);
    trigger.additional_events.clear();
}

fn is_final_chapter(trigger: &vizier_content_magic::TriggerDefinition, last: u32) -> bool {
    trigger.event == TriggerEventKind::SagaChapter(last)
}

/// Filter the actual chapter observations at the event, retaining their
/// order among the other observations. The shared intervening-if check is
/// also used by the later boundary before triggers are placed.
pub(super) fn retain_chapter_observations(
    state: &crate::state::MagicState,
    queries: super::query_environment::RulesEnvironment<'_>,
    output: &mut Vec<ObservedTrigger>,
    from: usize,
) -> Result<(), EngineFault> {
    super::trigger_condition::retain_matching(state, queries, output, from, |entry| {
        chapters(&entry.ability).next().is_some()
    })
}

/// Observe final chapter abilities that survived the boundary's trigger-rule,
/// event-condition and intervening-condition filtering. Each surviving
/// chapter instance can cause one trigger of each matching observer.
pub(super) fn collect_final_chapter_observers(
    state: &crate::state::MagicState,
    queries: super::query_environment::RulesEnvironment<'_>,
    output: &mut Vec<ObservedTrigger>,
    from: usize,
) -> Result<(), EngineFault> {
    let mut final_chapters = Vec::new();
    for observed in &output[from..] {
        let Some(trigger) = &observed.ability.trigger else {
            continue;
        };
        if !matches!(trigger.event, TriggerEventKind::SagaChapter(_)) {
            continue;
        }
        let ObjectReference::Live(saga) = &observed.source else {
            continue;
        };
        let saga = *saga;
        let query = queries
            .for_flow(state, observed.address)
            .map_err(|_| EngineFault::ZoneTriggerRegion)?;
        let current = query
            .current_characteristics_shared(saga)
            .map_err(|_| EngineFault::Characteristics)?;
        if frame(query.pack, &current.abilities)
            .is_some_and(|(last, _)| is_final_chapter(trigger, last))
        {
            final_chapters.push((observed.address, saga, observed.caused_by));
        }
    }
    for (address, saga, caused_by) in final_chapters {
        let query = queries
            .for_flow(state, address)
            .map_err(|_| EngineFault::ZoneTriggerRegion)?;
        observe_final_chapter(query, saga, caused_by, output)?;
    }
    Ok(())
}

fn observe_final_chapter(
    query: RulesQuery<'_>,
    saga: ObjectId,
    caused_by: vizier_core::EventSeq,
    output: &mut Vec<ObservedTrigger>,
) -> Result<(), EngineFault> {
    use vizier_content_magic::TriggerSubject;

    let battlefield = query.location(ZoneKind::Battlefield, None);
    for source in query.battlefield_ability_sources(battlefield) {
        let Some(object) = query.object(*source) else {
            continue;
        };
        if !matches!(&object.role, ObjectRole::Permanent(permanent) if !permanent.phased_out) {
            continue;
        }
        let current = query
            .current_characteristics_shared(*source)
            .map_err(|_| EngineFault::Characteristics)?;
        let controller = current.controller.ok_or(EngineFault::TriggerPlayer)?;
        for ability in super::combat_trigger_definitions::current_instances(
            query,
            *source,
            TriggerEventKind::FinalChapterTriggered,
            &current.abilities,
        )? {
            if !ability
                .active_zones
                .zones
                .contains(&AbilityZone::Battlefield)
            {
                continue;
            }
            let Some(trigger) = &ability.trigger else {
                continue;
            };
            let subject_holds = match trigger.subject {
                TriggerSubject::Any => true,
                TriggerSubject::Source => *source == saga,
                TriggerSubject::SimultaneousMatching
                | TriggerSubject::AttachedObject
                | TriggerSubject::MatchingDamage(_)
                | TriggerSubject::ControlledCreatureCombatDamage
                | TriggerSubject::ControlledCreatureTokensCombatDamage
                | TriggerSubject::ControlledEnchantedCreatureCombatDamage
                | TriggerSubject::ControlledCreatureSubtypeCombatDamage(_)
                | TriggerSubject::EnteredTappedPermanent
                | TriggerSubject::OtherPlayerStep
                | TriggerSubject::TargetedPlayer
                | TriggerSubject::SourceOrMatching
                | TriggerSubject::SourceCombatDamage
                | TriggerSubject::TokenCreatedBySource
                | TriggerSubject::DamageRecipientAttachedObject
                | TriggerSubject::AttachedObjectMatching
                | TriggerSubject::AttachedObjectCombatDamage
                | TriggerSubject::AttachedCreatureCombatDamage
                | TriggerSubject::AttachedCreatureDamage
                | TriggerSubject::AttachedCombatDamageRecipient
                | TriggerSubject::DamagedAttachedObject
                | TriggerSubject::AttachedDamageRecipientObject
                | TriggerSubject::DamagedBySourceThisTurn
                | TriggerSubject::DamagedByAttachedSourceThisTurn
                | TriggerSubject::EnchantedCreatureCombatDamage
                | TriggerSubject::DamageRecipientSource
                | TriggerSubject::DamageRecipientController
                | TriggerSubject::LoneAttacker
                | TriggerSubject::SourceWithTwoOtherAttackers
                | TriggerSubject::SourceWithGreaterPowerAttacker
                | TriggerSubject::SourceAttackingMostLifePlayer
                | TriggerSubject::SourceAttackingAlone
                | TriggerSubject::AttackerAgainstController
                | TriggerSubject::AttacksAttachedPlayer
                | TriggerSubject::AttacksAttachedOrSourcePlayer
                | TriggerSubject::PlayerAttacksSourceController
                | TriggerSubject::CombatAttacker
                | TriggerSubject::CombatBlocker
                | TriggerSubject::EachBlockedAttacker { .. }
                | TriggerSubject::EachBlockingCreature { .. }
                | TriggerSubject::AttachedAttacker => false,
            };
            if !subject_holds {
                continue;
            }
            if let Some(filter) = &trigger.object_filter
                && !super::player_action_triggers::object_matches(
                    query,
                    (ability.id, *source, controller),
                    filter,
                    &ObjectReference::Live(saga),
                )?
            {
                continue;
            }
            output.push(ObservedTrigger {
                address: query.address(),
                ability: ability.clone(),
                source: ObjectReference::Live(*source),
                controller,
                caused_by,
                captured: Vec::new(),
            });
        }
    }
    Ok(())
}

/// Called for a phased-in Saga during the shared battlefield rules pass.
pub(super) fn completion_request(
    query: RulesQuery<'_>,
    object: &ObjectState,
    current: &CurrentCharacteristics,
    waiting: &[ObservedTrigger],
) -> Result<Option<ZoneChangeRequest>, EngineFault> {
    let source = ObjectReference::Live(object.id);
    let last = current
        .abilities
        .iter()
        .filter_map(|id| query.pack.catalog().ability(*id))
        .flat_map(chapters)
        .max();
    // A Saga without a chapter ability has no final chapter (rule 714.4).
    let Some(last) = last else {
        return Ok(None);
    };
    let count = object
        .counters
        .get(&LORE_COUNTER)
        .copied()
        .unwrap_or(GameInt::ZERO)
        .get();
    if count < i64::from(last)
        || waiting
            .iter()
            .any(|trigger| trigger.source == source && chapters(&trigger.ability).next().is_some())
    {
        return Ok(None);
    }
    if query.active_flow().pending_triggers.iter().any(|trigger| {
        matches!(&trigger.origin, crate::state::PendingTriggerOrigin::Card { source: pending_source, ability, .. }
            if *pending_source == source
                && query.pack.catalog().ability(*ability).is_some_and(|definition| chapters(definition).next().is_some()))
    }) {
        return Ok(None);
    }
    if query.objects_in(query.location(ZoneKind::Stack, None)).iter().filter_map(|id| query.object(*id)).any(|object| {
        matches!(&object.role, ObjectRole::StackAbility(ability) if ability.source == source
            && query.pack.catalog().ability(ability.definition).is_some_and(|definition| chapters(definition).next().is_some()))
    }) {
        return Ok(None);
    }
    // A Saga that can't be sacrificed stays (rule 714.4).
    if !super::forbidden_change::can_be_sacrificed(query, object.id) {
        return Ok(None);
    }
    let owner = query.owner(object.id).ok_or(EngineFault::CreatureOwner)?;
    Ok(Some(
        ZoneChangeRequest::move_to(
            object.id,
            query.address().game,
            query.location(ZoneKind::Graveyard, Some(owner)),
            RegionPlacement::Top,
            ObjectRole::ZoneCard,
        )
        .with_reason(ZoneMoveReason::Sacrifice),
    ))
}

pub(super) fn read_ahead_lore(
    pack: &crate::CardPack,
    abilities: &[AbilityDefId],
    designations: &[crate::state::DesignationState],
    counters: &mut std::collections::BTreeMap<CounterKindId, GameInt>,
) -> Result<(), EngineFault> {
    let Some((last, true)) = frame(pack, abilities) else {
        return Ok(());
    };
    let chapter = designations
        .iter()
        .find_map(|designation| {
            if designation.kind == crate::state::CHOSEN_INTEGER_DESIGNATION
                && designation.slot == vizier_content_magic::read_ahead::CHAPTER_SLOT
                && let crate::state::TypedValue::Integer(value) = designation.value
            {
                return Some(value);
            }
            None
        })
        .ok_or(EngineFault::ProgramEvaluation)?;
    if !(1..=i64::from(last)).contains(&chapter.get()) {
        return Err(EngineFault::ProgramEvaluation);
    }
    counters.insert(LORE_COUNTER, chapter);
    Ok(())
}

pub(crate) fn frame(pack: &crate::CardPack, abilities: &[AbilityDefId]) -> Option<(u32, bool)> {
    let mut final_chapter = 0;
    let mut read_ahead = false;
    for ability in abilities
        .iter()
        .filter_map(|id| pack.catalog().ability(*id))
    {
        final_chapter = final_chapter.max(chapters(ability).max().unwrap_or(0));
        read_ahead |= ability
            .programs
            .replacement
            .and_then(|id| pack.catalog().program(id))
            .is_some_and(|program| {
                vizier_content_magic::read_ahead::decode(program)
                    .ok()
                    .flatten()
                    .is_some()
            });
    }
    (final_chapter > 0).then_some((final_chapter, read_ahead))
}
