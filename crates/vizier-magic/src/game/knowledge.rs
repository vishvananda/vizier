use vizier_core::PlayerId;

use super::{EngineFault, query::RulesQuery};
use crate::state::{
    CardObservation, Duration, KnowledgeGrantId, KnowledgeMask, MagicEventKind,
    ObjectKnowledgeGrant, RulesSource, ZoneKind,
};

/// Facts and lifetime for independently constructed object grants. Object,
/// source and duration references must already belong to the local engine.
/// The canonical reducer remains responsible for validating the resulting event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::game) struct ObjectKnowledgeSpec {
    pub facts: KnowledgeMask,
    pub duration: Duration,
}

impl ObjectKnowledgeSpec {
    pub const REVEALED: Self = Self {
        facts: KnowledgeMask::ALL,
        duration: Duration::Permanent,
    };

    // Knowing selected bottom cards does not reveal the rest of the library.
    // Zone exit, shuffle and reorder use the ordinary grant invalidation rules.
    pub const SELECTED_POSITION: Self = Self {
        facts: KnowledgeMask(
            KnowledgeMask::EXISTENCE.0
                | KnowledgeMask::DEFINITION.0
                | KnowledgeMask::FACE.0
                | KnowledgeMask::POSITION.0,
        ),
        duration: Duration::Permanent,
    };
}

pub(super) fn mutation<'a>(
    engine: impl Into<RulesQuery<'a>>,
    source: &RulesSource,
    viewer: PlayerId,
    target: PlayerId,
) -> Result<Option<MagicEventKind>, EngineFault> {
    let engine = engine.into();
    engine.player(target).ok_or(EngineFault::DrawPlayer)?;
    let objects = engine
        .objects_in(engine.location(ZoneKind::Hand, Some(target)))
        .to_vec();
    if objects.is_empty() {
        return Ok(None);
    }
    objects_mutation(engine, source, viewer, &objects)
}

pub(super) fn inspected_hand_mutation<'a>(
    engine: impl Into<RulesQuery<'a>>,
    source: &RulesSource,
    viewer: PlayerId,
    target: PlayerId,
) -> Result<Option<MagicEventKind>, EngineFault> {
    let mut event = mutation(engine, source, viewer, target)?;
    if let Some(grant) = &mut event {
        record_observation(grant, viewer, CardObservation::Looked);
    }
    Ok(event)
}

pub(super) fn inspected_objects_mutations(
    query: RulesQuery<'_>,
    source: &RulesSource,
    viewer: PlayerId,
    objects: &[vizier_core::ObjectId],
    spec: &ObjectKnowledgeSpec,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let mut events = objects_mutations_with(query, source, &[viewer], objects, spec)?;
    for event in &mut events {
        record_observation(event, viewer, CardObservation::Looked);
    }
    Ok(events)
}

pub(super) fn objects_mutation<'a>(
    engine: impl Into<RulesQuery<'a>>,
    source: &RulesSource,
    viewer: PlayerId,
    objects: &[vizier_core::ObjectId],
) -> Result<Option<MagicEventKind>, EngineFault> {
    Ok(objects_mutations(engine, source, &[viewer], objects)?
        .into_iter()
        .next())
}

pub(super) fn objects_mutations<'a>(
    query: impl Into<RulesQuery<'a>>,
    source: &RulesSource,
    viewers: &[PlayerId],
    objects: &[vizier_core::ObjectId],
) -> Result<Vec<MagicEventKind>, EngineFault> {
    objects_mutations_with(
        query.into(),
        source,
        viewers,
        objects,
        &ObjectKnowledgeSpec::REVEALED,
    )
}

pub(in crate::game) fn objects_mutations_with(
    query: RulesQuery<'_>,
    source: &RulesSource,
    viewers: &[PlayerId],
    objects: &[vizier_core::ObjectId],
    spec: &ObjectKnowledgeSpec,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    if objects.iter().any(|object| query.object(*object).is_none()) {
        return Err(EngineFault::InvalidResolutionEffect);
    }
    grant_events(query, source, viewers, objects, spec)
}

// A coordinator can plan knowledge for a zone successor before staging its
// creation. The reducer validates the grant against the created object.
pub(super) fn moved_object_mutation(
    query: RulesQuery<'_>,
    source: &RulesSource,
    viewer: PlayerId,
    request: &crate::state::ZoneChangeRequest,
    successor: vizier_core::ObjectId,
) -> Result<Option<MagicEventKind>, EngineFault> {
    moved_objects_mutation(query, source, viewer, &[(request, successor)])
}

/// Plans one knowledge batch for zone successors, allocating unique grant IDs
/// across the whole move. Grants are applied after the corresponding zone event.
pub(super) fn moved_objects_mutation(
    query: RulesQuery<'_>,
    source: &RulesSource,
    viewer: PlayerId,
    movements: &[(&crate::state::ZoneChangeRequest, vizier_core::ObjectId)],
) -> Result<Option<MagicEventKind>, EngineFault> {
    Ok(moved_objects_mutations_with(
        query,
        source,
        &[viewer],
        movements,
        &ObjectKnowledgeSpec::REVEALED,
    )?
    .into_iter()
    .next())
}

pub(super) fn moved_objects_mutations(
    query: RulesQuery<'_>,
    source: &RulesSource,
    viewers: &[PlayerId],
    movements: &[(&crate::state::ZoneChangeRequest, vizier_core::ObjectId)],
) -> Result<Vec<MagicEventKind>, EngineFault> {
    moved_objects_mutations_with(
        query,
        source,
        viewers,
        movements,
        &ObjectKnowledgeSpec::REVEALED,
    )
}

pub(in crate::game) fn moved_objects_mutation_with(
    query: RulesQuery<'_>,
    source: &RulesSource,
    viewer: PlayerId,
    movements: &[(&crate::state::ZoneChangeRequest, vizier_core::ObjectId)],
    spec: &ObjectKnowledgeSpec,
) -> Result<Option<MagicEventKind>, EngineFault> {
    Ok(
        moved_objects_mutations_with(query, source, &[viewer], movements, spec)?
            .into_iter()
            .next(),
    )
}

fn moved_objects_mutations_with(
    query: RulesQuery<'_>,
    source: &RulesSource,
    viewers: &[PlayerId],
    movements: &[(&crate::state::ZoneChangeRequest, vizier_core::ObjectId)],
    spec: &ObjectKnowledgeSpec,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    if movements.iter().any(|(request, _)| {
        query.object(request.object).is_none()
            || !matches!(&request.destination, crate::state::ZoneDestination::Move { game, .. }
                if *game == query.address().game)
    }) {
        return Err(EngineFault::InvalidResolutionEffect);
    }
    let successors = movements
        .iter()
        .map(|(_, successor)| *successor)
        .collect::<Vec<_>>();
    grant_events(query, source, viewers, &successors, spec)
}

fn grant_events(
    query: RulesQuery<'_>,
    source: &RulesSource,
    viewers: &[PlayerId],
    objects: &[vizier_core::ObjectId],
    spec: &ObjectKnowledgeSpec,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    if viewers.iter().any(|viewer| query.player(*viewer).is_none()) {
        return Err(EngineFault::InvalidResolutionEffect);
    }
    if objects.is_empty() || viewers.is_empty() {
        return Ok(Vec::new());
    }
    grant_events_from(
        query,
        source,
        viewers,
        objects,
        spec,
        &mut next_knowledge_id(query)?,
    )
}

pub(super) fn inspected_then_revealed(
    query: RulesQuery<'_>,
    source: &RulesSource,
    player: PlayerId,
    inspected: &[vizier_core::ObjectId],
    revealed: Option<vizier_core::ObjectId>,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    if inspected.is_empty() {
        return Ok(Vec::new());
    }
    if query.player(player).is_none()
        || inspected
            .iter()
            .any(|object| query.object(*object).is_none())
        || revealed.is_some_and(|object| !inspected.contains(&object))
    {
        return Err(EngineFault::InvalidResolutionEffect);
    }
    let mut next_id = next_knowledge_id(query)?;
    let spec = &ObjectKnowledgeSpec::REVEALED;
    let mut events = grant_events_from(query, source, &[player], inspected, spec, &mut next_id)?;
    for event in &mut events {
        record_observation(event, player, CardObservation::Looked);
    }
    if let Some(revealed) = revealed {
        let cards = [revealed];
        let viewers = query.participating_players();
        let mut reveal = grant_events_from(query, source, &viewers, &cards, spec, &mut next_id)?;
        record_public_zone_reveal(query, &viewers, &cards, &mut reveal);
        events.extend(reveal);
    }
    Ok(events)
}

/// Grant the facts seen in a reveal to its actual successor incarnations.
pub(in crate::game) fn disclosed_successors(
    query: RulesQuery<'_>,
    source: &RulesSource,
    targets: &std::collections::BTreeMap<(PlayerId, KnowledgeMask), Vec<vizier_core::ObjectId>>,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let mut next_id = next_knowledge_id(query)?;
    let mut result = Vec::new();
    for ((viewer, facts), objects) in targets {
        if query.player(*viewer).is_none()
            || objects.iter().any(|object| query.object(*object).is_none())
        {
            return Err(EngineFault::InvalidResolutionEffect);
        }
        let spec = ObjectKnowledgeSpec {
            facts: *facts,
            duration: Duration::Permanent,
        };
        result.extend(grant_events_from(
            query,
            source,
            &[*viewer],
            objects,
            &spec,
            &mut next_id,
        )?);
    }
    Ok(result)
}

fn grant_events_from(
    query: RulesQuery<'_>,
    source: &RulesSource,
    viewers: &[PlayerId],
    objects: &[vizier_core::ObjectId],
    spec: &ObjectKnowledgeSpec,
    next_id: &mut u64,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let game = query.address().game;
    let mut mutations = Vec::with_capacity(viewers.len());
    for viewer in viewers.iter().copied() {
        let mut grants = Vec::with_capacity(objects.len());
        for object in objects.iter().copied() {
            grants.push(ObjectKnowledgeGrant {
                id: KnowledgeGrantId(*next_id),
                game,
                object,
                facts: spec.facts,
                source: source.clone(),
                created_at: query.next_timestamp(),
                duration: spec.duration.clone(),
            });
            *next_id = next_id.checked_add(1).ok_or(EngineFault::Arena)?;
        }
        mutations.push(MagicEventKind::ObjectKnowledgeGranted {
            game,
            viewer,
            grants,
            observation: None,
        });
    }
    Ok(mutations)
}

/// A public reveal can show several libraries at once. Keep one grant
/// batch, with a separate observation for each revealing player (rules
/// 608.2e and 701.20). A single zone keeps its usual attribution.
pub(super) fn revealed_mutations(
    query: RulesQuery<'_>,
    source: &RulesSource,
    viewers: &[PlayerId],
    cards: &[vizier_core::ObjectId],
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let mut events = objects_mutations(query, source, viewers, cards)?;
    if let Some(first) = cards.first().and_then(|card| query.owner(*card))
        && cards.iter().any(|card| query.owner(*card) != Some(first))
        && query
            .participating_players()
            .iter()
            .all(|p| viewers.contains(p))
        && let Some(owners) = cards
            .iter()
            .map(|card| {
                let owner = query.owner(*card)?;
                let library = query.optional_location(ZoneKind::Library, Some(owner))?;
                (query.object(*card)?.location == library).then_some((*card, owner))
            })
            .collect::<Option<std::collections::BTreeMap<_, _>>>()
    {
        return attributed_grants(events, &owners);
    }
    record_public_zone_reveal(query, viewers, cards, &mut events);
    Ok(events)
}

/// Attribute a public reveal of cards from one player's hidden zone.
pub(super) fn record_public_zone_reveal(
    query: RulesQuery<'_>,
    viewers: &[PlayerId],
    cards: &[vizier_core::ObjectId],
    events: &mut [MagicEventKind],
) {
    let Some(location) = cards
        .first()
        .and_then(|card| query.object(*card))
        .map(|card| card.location)
    else {
        return;
    };
    let players = query.participating_players();
    if !players.iter().all(|player| viewers.contains(player))
        || !cards.iter().all(|card| {
            query
                .object(*card)
                .is_some_and(|card| card.location == location)
        })
    {
        return;
    }
    if let Some(player) = players.into_iter().find(|player| {
        [ZoneKind::Hand, ZoneKind::Library]
            .into_iter()
            .any(|zone| query.optional_location(zone, Some(*player)) == Some(location))
    }) {
        for event in events {
            record_observation(event, player, CardObservation::Revealed);
        }
    }
}

/// Attribute an explicit disclosure to the player who looked or revealed.
pub(super) fn record_observation(
    event: &mut MagicEventKind,
    player: PlayerId,
    kind: CardObservation,
) {
    if let MagicEventKind::ObjectKnowledgeGranted {
        viewer,
        observation,
        ..
    } = event
        && *viewer == player
    {
        *observation = Some(kind);
    }
}

/// CR 708.9 and 702.143. Reveal face-down permanents and spells and the
/// owner's foretold cards before retirement, without turning them face up.
pub(super) fn reveal_face_down(
    query: RulesQuery<'_>,
    owner_leaves: impl Fn(PlayerId) -> bool,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    use crate::state::{CardSubstrate, RuleTag};
    // A match can keep one exile region for all players or one for each.
    let exile = match query.optional_location(ZoneKind::Exile, None) {
        Some(shared) => vec![shared],
        None => query
            .participating_players()
            .into_iter()
            .filter_map(|player| query.optional_location(ZoneKind::Exile, Some(player)))
            .collect(),
    };
    let owners = [ZoneKind::Battlefield, ZoneKind::Stack]
        .into_iter()
        .map(|zone| (zone, query.location(zone, None)))
        .chain(
            exile
                .into_iter()
                .map(|location| (ZoneKind::Exile, location)),
        )
        .flat_map(|(zone, location)| {
            query
                .rules_objects_in(location)
                .map(move |object| (zone, object))
        })
        .filter_map(|(zone, object)| {
            let card = query.object(object)?.representation.card_like()?;
            if card.face.face_down.is_none()
                || (zone == ZoneKind::Exile && !super::foretell::foretold(card.face.face_down))
                || !matches!(card.substrate, CardSubstrate::Components { .. })
            {
                return None;
            }
            let owner = query.owner(object)?;
            owner_leaves(owner).then_some((object, owner))
        })
        .collect::<std::collections::BTreeMap<_, _>>();
    if owners.is_empty() {
        return Ok(Vec::new());
    }
    let objects = owners.keys().copied().collect::<Vec<_>>();
    let grants = objects_mutations(
        query,
        &RulesSource::Rule(RuleTag(708_009)),
        &query.active_game().player_ring,
        &objects,
    )?;
    attributed_grants(grants, &owners)
}

/// Keep the original grants and IDs. Only a viewer's own cards count
/// toward that player's reveal, even though every viewer sees every card.
fn attributed_grants(
    grants: Vec<MagicEventKind>,
    owners: &std::collections::BTreeMap<vizier_core::ObjectId, PlayerId>,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let mut mutations = Vec::with_capacity(grants.len());
    for event in grants {
        let MagicEventKind::ObjectKnowledgeGranted {
            game,
            viewer,
            grants,
            ..
        } = event
        else {
            return Err(EngineFault::InvalidResolutionEffect);
        };
        let (own, others): (Vec<_>, Vec<_>) = grants
            .into_iter()
            .partition(|grant| owners.get(&grant.object) == Some(&viewer));
        for (grants, observation) in [(own, Some(CardObservation::Revealed)), (others, None)] {
            if !grants.is_empty() {
                mutations.push(MagicEventKind::ObjectKnowledgeGranted {
                    game,
                    viewer,
                    grants,
                    observation,
                });
            }
        }
    }
    Ok(mutations)
}

fn next_knowledge_id(query: RulesQuery<'_>) -> Result<u64, EngineFault> {
    query
        .active_game()
        .knowledge
        .viewers
        .values()
        .flat_map(|knowledge| {
            knowledge
                .controlled_player_grants
                .iter()
                .map(|grant| grant.id.0)
                .chain(knowledge.object_grants.iter().map(|grant| grant.id.0))
                .chain(knowledge.component_grants.iter().map(|grant| grant.id.0))
                .chain(knowledge.region_grants.iter().map(|grant| grant.id.0))
        })
        .max()
        .unwrap_or(0)
        .checked_add(1)
        .ok_or(EngineFault::Arena)
}
