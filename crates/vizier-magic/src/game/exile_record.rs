//! CR 607.2a. The writer of the record of exiled cards. A card goes on the
//! record of an object when an ability of that object exiles it: by an
//! instruction of its resolution, by a cost, or by a replacement. Only a card
//! that reads the record writes it.

use crate::CardPack;
use crate::state::exile_record::{EXILED_WITH_DESIGNATION, EXILED_WITH_RULE};
use crate::state::{
    DesignationOccurrenceId, DesignationState, Duration, GameInstanceId, MagicEventKind,
    MagicState, ObjectReference, ObjectRole, ObjectState, RegionId, RulesSource, TypedValue,
    ZoneChangeBatch, ZoneChangeRequest, ZoneDestination, ZoneKind,
};
use std::collections::BTreeMap;
use vizier_content_magic::{
    AbilityDefId, AbilityDefinition, AbilityOwner, CardDefId, DefinitionCatalog, StaticOperation,
};
use vizier_core::ObjectId;

const RECORD_IDS: u64 = 1 << 63;

/// The source of the resolving ability, or the resolving spell, when its card
/// reads the record. The work is the number of ability programs of one card.
pub(super) fn holder(
    state: &MagicState,
    pack: &CardPack,
    source: &RulesSource,
) -> Option<ObjectId> {
    if !pack.reads_exile_record() {
        return None;
    }
    let RulesSource::Object(ObjectReference::Live(object)) = source else {
        return None;
    };
    match &state.objects().get(*object)?.role {
        ObjectRole::StackAbility(ability) => {
            source_holder(pack, ability.definition, &ability.source)
        }
        ObjectRole::Spell(_) => reading_card(state, pack.catalog(), *object),
        ObjectRole::ZoneCard
        | ObjectRole::Permanent(_)
        | ObjectRole::InherentAbility(_)
        | ObjectRole::Emblem { .. } => None,
    }
}

/// The same answer for a procedure that holds the resolving ability.
pub(super) fn source_holder(
    pack: &CardPack,
    definition: AbilityDefId,
    source: &ObjectReference,
) -> Option<ObjectId> {
    if !pack.reads_exile_record() {
        return None;
    }
    let ObjectReference::Live(source) = source else {
        return None;
    };
    card_reads(pack.catalog(), definition).then_some(*source)
}

fn card_reads(catalog: &DefinitionCatalog, definition: AbilityDefId) -> bool {
    match catalog.ability(definition).map(|ability| ability.owner) {
        Some(AbilityOwner::Face(face)) => catalog
            .face(face)
            .is_some_and(|face| printed_reads(catalog, face.card)),
        Some(AbilityOwner::Token(token)) => catalog
            .token(token)
            .is_some_and(|token| abilities_read(catalog, &token.abilities)),
        None => false,
    }
}

/// The abilities of each face are printed on the card (rule 607.1b).
fn printed_reads(catalog: &DefinitionCatalog, card: CardDefId) -> bool {
    catalog.card(card).is_some_and(|card| {
        card.faces
            .iter()
            .filter_map(|face| catalog.face(*face))
            .any(|face| abilities_read(catalog, &face.abilities))
    })
}

fn abilities_read(catalog: &DefinitionCatalog, abilities: &[AbilityDefId]) -> bool {
    abilities
        .iter()
        .filter_map(|id| catalog.ability(*id))
        .any(|ability| ability_reads(catalog, ability) || granted_reads(catalog, ability))
}

/// A station symbol or another static part gives its object an ability that
/// the face lists only through the grant (rule 607.5). The ability reads the
/// record that the printed abilities of the same object write.
fn granted_reads(catalog: &DefinitionCatalog, ability: &AbilityDefinition) -> bool {
    ability
        .static_contributions
        .iter()
        .filter_map(|part| catalog.static_operations(part.program).ok())
        .flatten()
        .any(|operation| {
            matches!(operation, StaticOperation::GrantAbility { ordinal, .. }
                if catalog
                    .ability_on_owner(ability.owner, *ordinal)
                    .and_then(|id| catalog.ability(id))
                    .is_some_and(|granted| ability_reads(catalog, granted)))
        })
}

/// Whether one ability reads the record of its object.
pub(crate) fn ability_reads(catalog: &DefinitionCatalog, ability: &AbilityDefinition) -> bool {
    let programs = &ability.programs;
    programs
        .condition
        .into_iter()
        .chain(programs.cost)
        .chain(programs.resolution)
        .chain(programs.replacement)
        .chain(programs.continuous.iter().copied())
        .chain(ability.static_contributions.iter().map(|part| part.program))
        .chain(
            ability
                .static_contributions
                .iter()
                .filter_map(|part| Some(part.value?.program)),
        )
        .filter_map(|program| catalog.program(program))
        .any(vizier_content_magic::reads_exile_record)
        || vizier_content_magic::targets_read_exile_record(ability)
        // A cost that returns a card of the record reads it too.
        || ability.additional_costs.iter().any(|cost| {
            matches!(
                cost,
                vizier_content_magic::AdditionalCostDefinition::PutExiledWithSourceIntoGraveyard { .. }
            )
        })
        // "Any of the exiled card's colors" reads the record as the mana
        // ability is offered.
        || ability.activation.as_ref().is_some_and(|activation| {
            matches!(
                activation.mana_colors_among,
                Some(vizier_content_magic::TargetPredicate::ObjectMatching {
                    domain: vizier_content_magic::TargetObjectDomain::ExiledWithSource,
                    ..
                })
            )
        })
}

/// Whether an entrant with these abilities reads the record: a copy that is
/// chosen as it enters is not yet on its card.
pub(super) fn entrant_reads(catalog: &DefinitionCatalog, abilities: &[AbilityDefId]) -> bool {
    abilities_read(catalog, abilities)
}

/// The object, when its card reads the record. A copy has the abilities of
/// what it copied, and they read the copy's own record (rule 607.2).
pub(crate) fn reading_card(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    object: ObjectId,
) -> Option<ObjectId> {
    let card = state.objects().get(object)?.representation.card_like()?;
    let reads = if let Some(copy) = &card.copy {
        abilities_read(catalog, &copy.copiable.abilities)
    } else {
        printed_reads(catalog, card.card_definition()?)
    };
    reads.then_some(object)
}

/// Mark the exiles of a cost for the record of `host`.
pub(super) fn mark<'a>(
    state: &MagicState,
    requests: impl IntoIterator<Item = &'a mut ZoneChangeRequest>,
    host: ObjectId,
) {
    for request in requests {
        if request.object != host && exiles(state, request) {
            request.exiled_with = Some(host);
        }
    }
}

fn exiles(state: &MagicState, request: &ZoneChangeRequest) -> bool {
    matches!(&request.destination, ZoneDestination::Move { game, location, .. }
        if in_exile(state, *game, location.region))
}

fn in_exile(state: &MagicState, game: GameInstanceId, region: RegionId) -> bool {
    state
        .instances
        .get(game)
        .and_then(|game| game.regions.get(region))
        .is_some_and(|region| region.kind == ZoneKind::Exile)
}

/// A spell keeps the record of its card, and the permanent that a spell
/// becomes keeps the record of the spell (rule 400.7d).
pub(super) fn carry_cow(
    state: &MagicState,
    requests: &mut std::borrow::Cow<'_, [ZoneChangeRequest]>,
) {
    for index in 0..requests.len() {
        let request = &requests[index];
        let Some(object) = state.objects().get(request.object) else {
            continue;
        };
        if object.designations.is_empty() {
            continue;
        }
        let ZoneDestination::Move { role, .. } = &request.destination else {
            continue;
        };
        let follows = match role.as_ref() {
            ObjectRole::Spell(_) => request.completed_cast,
            ObjectRole::Permanent(_) => matches!(&object.role, ObjectRole::Spell(_)),
            ObjectRole::ZoneCard
            | ObjectRole::StackAbility(_)
            | ObjectRole::InherentAbility(_)
            | ObjectRole::Emblem { .. } => false,
        };
        if follows && entries_of(object).next().is_some() {
            requests.to_mut()[index]
                .entering_designations
                .extend(entries_of(object).cloned());
        }
    }
}

/// The record that `object` holds.
pub(super) fn entries_of(object: &ObjectState) -> impl Iterator<Item = &DesignationState> {
    object
        .designations
        .iter()
        .filter(|entry| entry.kind == EXILED_WITH_DESIGNATION)
}

/// The cards that a batch put in exile for the record of each object. The
/// `instructed` requests are those of the resolving ability of `resolving`.
/// One pass reads each list, so the work is linear in the batch.
pub(super) fn arrivals(
    state: &MagicState,
    resolving: Option<ObjectId>,
    instructed: &[ZoneChangeRequest],
    requests: &[ZoneChangeRequest],
    batch: &ZoneChangeBatch,
) -> BTreeMap<ObjectId, Vec<ObjectId>> {
    let mut hosts = requests
        .iter()
        .filter_map(|request| Some((request.object, request.exiled_with?)))
        .collect::<BTreeMap<_, _>>();
    if let Some(host) = resolving {
        for request in instructed.iter().filter(|request| exiles(state, request)) {
            hosts.entry(request.object).or_insert(host);
        }
    }
    let mut records = BTreeMap::<ObjectId, Vec<ObjectId>>::new();
    if hosts.is_empty() {
        return records;
    }
    // A host that enters in the same batch takes the record as the permanent.
    let entered = batch
        .transitions
        .iter()
        .flat_map(|transition| {
            transition
                .successors
                .iter()
                .filter(|successor| {
                    matches!(
                        &successor.object.role,
                        ObjectRole::Permanent(_) | ObjectRole::Spell(_)
                    )
                })
                .map(|successor| (transition.old_object, successor.object.id))
        })
        .collect::<BTreeMap<_, _>>();
    for transition in &batch.transitions {
        let Some(host) = hosts.get(&transition.old_object) else {
            continue;
        };
        let host = entered.get(host).unwrap_or(host);
        records.entry(*host).or_default().extend(
            transition
                .successors
                .iter()
                .filter(|successor| {
                    !successor.object.is_token()
                        && in_exile(
                            state,
                            successor.object.game,
                            successor.object.location.region,
                        )
                })
                .map(|successor| successor.object.id),
        );
    }
    records
}

/// The entries for a batch of state-based actions, in which only a
/// replacement exiles (rule 704.3). A holder that leaves in the batch is a
/// new object after it (rule 400.7), so it takes none.
pub(super) fn state_based<'a>(
    state: &'a MagicState,
    requests: &[ZoneChangeRequest],
    batch: &ZoneChangeBatch,
    departed: &'a std::collections::BTreeSet<ObjectId>,
) -> impl Iterator<Item = MagicEventKind> + 'a {
    arrivals(state, None, &[], requests, batch)
        .into_iter()
        .filter(|(holder, _)| !departed.contains(holder))
        .filter_map(|(holder, cards)| entries(state, holder, &cards))
}

/// The entries for `cards` on the record of `holder`, after the cards are in
/// exile.
pub(super) fn entries(
    state: &MagicState,
    holder: ObjectId,
    cards: &[ObjectId],
) -> Option<MagicEventKind> {
    if cards.is_empty() {
        return None;
    }
    let before = state.objects().get(holder)?.designations.clone();
    let mut after = before.clone();
    after.extend(cards.iter().map(|card| entry(state, *card)));
    Some(MagicEventKind::ObjectDesignationsChanged {
        object: holder,
        before,
        after,
    })
}

/// The entry for `card`, which is in exile.
pub(super) fn entry(state: &MagicState, card: ObjectId) -> DesignationState {
    DesignationState {
        // The card names its entry. Other writers count up from small
        // numbers, and the gap between two entries keeps them apart.
        id: DesignationOccurrenceId(RECORD_IDS | u64::from(card.slot) << 16),
        kind: EXILED_WITH_DESIGNATION,
        slot: 0,
        value: TypedValue::Object(ObjectReference::Live(card)),
        source: RulesSource::Rule(EXILED_WITH_RULE),
        created_at: state.next_timestamp,
        duration: Duration::Permanent,
    }
}

#[cfg(test)]
#[path = "exile_record_tests.rs"]
mod tests;

/// Each face-down card of `objects` that is in exile turns face up where it is
/// (rule 406.3). Work: one lookup for each member.
pub(super) fn turned_face_up(
    engine: &super::MagicEngine,
    objects: &[ObjectReference],
) -> Vec<MagicEventKind> {
    let exile = engine.location(ZoneKind::Exile, None);
    objects
        .iter()
        .filter_map(|reference| {
            let ObjectReference::Live(object) = reference else {
                return None;
            };
            let row = engine.state.objects().get(*object)?;
            if row.location != exile {
                return None;
            }
            let before = row.representation.card_like()?.face.clone();
            before.face_down?;
            let mut after = before.clone();
            after.face_down = None;
            Some(MagicEventKind::FaceStateChanged {
                object: *object,
                before,
                after,
            })
        })
        .collect()
}
