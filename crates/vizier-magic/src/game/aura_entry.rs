//! Choosing and committing the attachment as part of a non-cast Aura entry.

use vizier_content_magic::{AbilityZone, PermanentType, TargetPredicate};
use vizier_core::ObjectId;

use super::query::RulesQuery;
use super::query_environment::RulesEnvironment;
use super::{EngineFault, MagicEngine, Target};
use crate::state::{
    CauseRef, Duration, MagicEventKind, MagicState, ObjectReference, ObjectRole, RelationEndpoint,
    RelationKind, RelationState, ResolutionMutation, RuleTag, RulesSource, TargetRef,
    ZoneChangeBatch, ZoneChangeRequest, ZoneKind,
};

const ENTRY_HOST_RULE: RuleTag = RuleTag(303_406);

pub(super) fn arrival(batch: &ZoneChangeBatch, object: ObjectId) -> Option<ObjectId> {
    batch
        .transitions
        .iter()
        .find(|move_| move_.old_object == object)?
        .successors
        .iter()
        .find(|successor| matches!(successor.object.role, ObjectRole::Permanent(_)))
        .map(|successor| successor.object.id)
}

/// The hosts that a moved Aura can be given as it enters (CR 303.4f), or
/// `None` when the arrival needs no host. The preview holds only this move, so
/// an Aura cannot choose something that enters with it. An empty domain keeps
/// the card in its zone (CR 303.4g).
pub(super) fn hosts(
    engine: &MagicEngine,
    request: &ZoneChangeRequest,
) -> Result<Option<Vec<Target>>, EngineFault> {
    hosts_with_changes(engine, request, &[])
}

/// The entering permanent may gain enchant in the effect returning it.
/// Stage only the changes locked to that arrival (rules 611.2e and 614.12).
pub(super) fn hosts_with_changes(
    engine: &MagicEngine,
    request: &ZoneChangeRequest,
    effects: &[crate::state::EffectState],
) -> Result<Option<Vec<Target>>, EngineFault> {
    let batch = engine
        .zone_batch(std::slice::from_ref(request))
        .map_err(|_| EngineFault::ZoneChange)?;
    let Some(aura) = arrival(&batch, request.object) else {
        return Ok(None);
    };
    super::entry_effects::with_arrivals(engine.rules_query(), effects, |query| {
        let mut preview = query.magic_state().clone();
        crate::state::apply_zone_change_batch_in_event(&mut preview, &batch)
            .map_err(|_| EngineFault::ZoneChange)?;
        let Some(among) = &request.entry_host_among else {
            return preview_hosts(engine.query_environment(), &preview, aura);
        };
        named_hosts(engine.query_environment(), &preview, aura, among)
    })
}

/// The permanents of `among` that an entering Aura or Equipment can be attached
/// to, or `None` when it enters with no host: an Equipment with no such
/// permanent (rule 301.5e) and any other permanent. An Aura with none stays
/// where it is (rule 303.4i). One attachment test for each permanent.
fn named_hosts(
    queries: RulesEnvironment<'_>,
    preview: &MagicState,
    entering: ObjectId,
    among: &[ObjectId],
) -> Result<Option<Vec<Target>>, EngineFault> {
    if let Some(mut hosts) = preview_hosts(queries, preview, entering)? {
        hosts.retain(|host| matches!(host, Target::Object(host) if among.contains(host)));
        return Ok(Some(hosts));
    }
    let query = queries.query(preview);
    let hosts = among
        .iter()
        .filter(|&&host| query.can_attach_equipment(entering, host))
        .map(|&host| Target::Object(host))
        .collect::<Vec<_>>();
    Ok((!hosts.is_empty()).then_some(hosts))
}

/// The hosts of a card that returns without a resolution, or `None` for no
/// Aura. Only an Aura card pays for the preview of its arrival, so a large set
/// of other cards costs one characteristic read each.
pub(super) fn return_hosts(
    state: &MagicState,
    queries: RulesEnvironment<'_>,
    request: &ZoneChangeRequest,
) -> Result<Option<Vec<Target>>, EngineFault> {
    let subtype = queries.pack.catalog().registries.subtypes.id_for("Aura");
    let card = queries
        .query(state)
        .current_characteristics_shared(request.object)
        .map_err(|_| EngineFault::Characteristics)?;
    if !subtype.is_some_and(|subtype| card.type_line.subtypes.contains(&subtype)) {
        return Ok(None);
    }
    let context = crate::state::ZoneChangeContext {
        catalog: queries.pack.catalog(),
        characteristic_rules: queries.rules,
    };
    let batch = crate::state::propose_zone_changes(state, &context, std::slice::from_ref(request))
        .map_err(|_| EngineFault::ZoneChange)?;
    let Some(aura) = arrival(&batch, request.object) else {
        return Ok(None);
    };
    let mut preview = state.clone();
    crate::state::apply_zone_change_batch_in_event(&mut preview, &batch)
        .map_err(|_| EngineFault::ZoneChange)?;
    preview_hosts(queries, &preview, aura)
}

/// The move with the host that its Aura takes (CR 303.4f), when nobody has a
/// choice. `None` keeps the card where it is: it has no legal host
/// (CR 303.4g). A card with more hosts is asked for before it moves.
pub(super) fn forced_host(
    state: &MagicState,
    queries: RulesEnvironment<'_>,
    mut request: ZoneChangeRequest,
) -> Result<Option<ZoneChangeRequest>, EngineFault> {
    if request.entry_host.is_some() {
        return Ok(Some(request));
    }
    let Some(hosts) = return_hosts(state, queries, &request)? else {
        return Ok(Some(request));
    };
    let [host] = hosts.as_slice() else {
        return Ok(None);
    };
    request.entry_host = Some(match *host {
        Target::Object(object) => TargetRef::Object(object),
        Target::Player(player) => TargetRef::Player(player),
    });
    Ok(Some(request))
}

/// The hosts for the token Aura that the last creation of these events
/// proposes. It cannot choose a token that enters with it. A token with no
/// host is not created (CR 303.4g).
pub(super) fn created_hosts(
    engine: &MagicEngine,
    events: Vec<MagicEventKind>,
    aura: ObjectId,
) -> Result<Option<Vec<Target>>, EngineFault> {
    let entering = events
        .iter()
        .filter_map(|event| {
            if let MagicEventKind::ObjectCreated { object, .. } = event {
                Some(object.id)
            } else {
                None
            }
        })
        .collect::<std::collections::BTreeSet<_>>();
    let (preview, _) = engine.preview_initial_mutations(
        &engine.state,
        RulesSource::Rule(ENTRY_HOST_RULE),
        CauseRef::Rule(ENTRY_HOST_RULE),
        vec![ResolutionMutation::Events(events)],
    )?;
    let mut hosts = preview_hosts(engine.query_environment(), &preview, aura)?;
    if let Some(hosts) = &mut hosts {
        hosts.retain(|host| !matches!(host, Target::Object(object) if entering.contains(object)));
    }
    Ok(hosts)
}

/// A relation takes the next free identity when its event applies, and a move
/// with a host takes one too. Number the planned relations of each event group
/// from the state that the earlier mutations of the plan leave.
pub(super) fn number_planned_relations(
    engine: &MagicEngine,
    mutations: &mut [ResolutionMutation],
) -> Result<(), EngineFault> {
    let planned = |event: &&MagicEventKind| matches!(event, MagicEventKind::RelationCreated(_));
    for index in 0..mutations.len() {
        let ResolutionMutation::Events(events) = &mutations[index] else {
            continue;
        };
        let count = events.iter().filter(planned).count();
        if count == 0 {
            continue;
        }
        let prefix = (index > 0)
            .then(|| {
                engine.preview_initial_mutations(
                    &engine.state,
                    RulesSource::Rule(ENTRY_HOST_RULE),
                    CauseRef::Rule(ENTRY_HOST_RULE),
                    mutations[..index].to_vec(),
                )
            })
            .transpose()?;
        let mut ids = prefix
            .as_ref()
            .map_or(&engine.state, |(state, _)| state)
            .relations()
            .next_ids_with_limit(count, super::MAXIMUM_LIVE_ARENA_ENTRIES)
            .map_err(|_| EngineFault::Arena)?
            .into_iter();
        let ResolutionMutation::Events(events) = &mut mutations[index] else {
            continue;
        };
        for event in events {
            if let MagicEventKind::RelationCreated(relation) = event {
                relation.id = ids.next().ok_or(EngineFault::Arena)?;
            }
        }
    }
    Ok(())
}

/// One characteristic read for each battlefield object, card of the enchanted
/// zone and player.
fn preview_hosts(
    queries: RulesEnvironment<'_>,
    preview: &MagicState,
    aura: ObjectId,
) -> Result<Option<Vec<Target>>, EngineFault> {
    let query = queries.query(preview);
    let subtype = queries.pack.catalog().registries.subtypes.id_for("Aura");
    let current = query
        .current_characteristics_shared(aura)
        .map_err(|_| EngineFault::Characteristics)?;
    if !subtype.is_some_and(|subtype| current.type_line.subtypes.contains(&subtype)) {
        return Ok(None);
    }
    let Some(enchant) = query
        .aura_spell_ability(aura)
        .or_else(|| query.enchant_ability_among(&current.abilities))
        .and_then(|ability| ability.targets.first())
    else {
        return Ok(None);
    };
    // An Aura that is a creature cannot enchant anything (CR 303.4d).
    if query.object_has_permanent_type(aura, PermanentType::Creature)? {
        return Ok(Some(Vec::new()));
    }
    let zone = match &enchant.predicate {
        TargetPredicate::ZoneCards {
            zone: AbilityZone::Graveyard,
            ..
        } => ZoneKind::Graveyard,
        _ => ZoneKind::Battlefield,
    };
    let players = query.participating_players();
    let objects = if zone == ZoneKind::Battlefield {
        query.objects_in(query.location(zone, None)).to_vec()
    } else {
        players
            .iter()
            .flat_map(|&player| {
                query
                    .objects_in(query.location(zone, Some(player)))
                    .iter()
                    .copied()
            })
            .collect()
    };
    let mut result = Vec::new();
    for candidate in objects
        .into_iter()
        .map(Target::Object)
        .chain(players.into_iter().map(Target::Player))
    {
        if legal(
            preview,
            queries,
            aura,
            &enchant.predicate,
            endpoint(candidate),
        )? {
            result.push(candidate);
        }
    }
    Ok(Some(result))
}

/// The cards of a set that would enter the battlefield attached to `host`,
/// each under its owner's control. A host that left has none.
///
/// Work: one preview of the batch and one test for each card.
pub(super) fn attachable(
    query: RulesQuery<'_>,
    cards: &[ObjectReference],
    host: &ObjectReference,
) -> Result<Vec<ObjectReference>, EngineFault> {
    let ObjectReference::Live(host) = *host else {
        return Ok(Vec::new());
    };
    let battlefield = query.location(ZoneKind::Battlefield, None);
    let mut requests = Vec::with_capacity(cards.len());
    for card in cards {
        let ObjectReference::Live(card) = *card else {
            continue;
        };
        let owner = query.owner(card).ok_or(EngineFault::SpellOwner)?;
        requests.extend(crate::game::zone_move::plan(
            query,
            &TargetRef::Object(card),
            battlefield,
            owner,
        )?);
    }
    let host = TargetRef::Object(host);
    Ok(entering_attached(query, requests, Some(&host))?
        .into_iter()
        .filter(|request| request.entry_host.is_some())
        .map(|request| ObjectReference::Live(request.object))
        .collect())
}

/// The requests of one batch of entries that attach to `host`, each with the
/// host where the attachment is legal. An Aura that cannot enchant it stays
/// where it is (rule 303.4i). Any other permanent that cannot be attached to
/// it enters unattached (rules 301.5e and 303.4h).
///
/// Work: one preview of the batch and one test for each entry.
pub(super) fn entering_attached(
    query: RulesQuery<'_>,
    requests: Vec<ZoneChangeRequest>,
    host: Option<&TargetRef>,
) -> Result<Vec<ZoneChangeRequest>, EngineFault> {
    if requests.is_empty() {
        return Ok(requests);
    }
    let queries = RulesEnvironment::new(query.pack, query.characteristic_rules, query.cost_regions);
    let state = query.magic_state();
    let batch = crate::state::propose_zone_changes(
        state,
        &crate::state::ZoneChangeContext {
            catalog: query.pack.catalog(),
            characteristic_rules: query.characteristic_rules,
        },
        &requests,
    )
    .map_err(|_| EngineFault::ZoneChange)?;
    let mut preview = state.clone();
    crate::state::apply_zone_change_batch_in_event(&mut preview, &batch)
        .map_err(|_| EngineFault::ZoneChange)?;
    let after = queries.query(&preview);
    let mut entering = Vec::with_capacity(requests.len());
    for mut request in requests {
        let Some(object) = arrival(&batch, request.object) else {
            entering.push(request);
            continue;
        };
        if let Some(enchant) = after
            .aura_spell_ability(object)
            .and_then(|ability| ability.targets.first())
        {
            let Some(host) = host else {
                continue;
            };
            let endpoint = match host {
                TargetRef::Object(host) => RelationEndpoint::Object(*host),
                TargetRef::Player(host) => RelationEndpoint::Player(*host),
                TargetRef::Team(_) => continue,
            };
            if after.object_has_permanent_type(object, PermanentType::Creature)?
                || !legal(&preview, queries, object, &enchant.predicate, endpoint)?
            {
                continue;
            }
            request.entry_host = Some(host.clone());
        } else if let Some(TargetRef::Object(host)) = host
            && after.can_attach_equipment(object, *host)
        {
            request.entry_host = Some(TargetRef::Object(*host));
        }
        entering.push(request);
    }
    Ok(entering)
}

/// The attachments of the requests that carry a host, in the same event group
/// as their move. A replaced arrival attaches nothing.
pub(super) fn requested_attachments(
    state: &MagicState,
    queries: RulesEnvironment<'_>,
    batch: &ZoneChangeBatch,
    requests: &[ZoneChangeRequest],
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let attachments = requests
        .iter()
        .filter_map(|request| {
            let host = request.entry_host.as_ref()?;
            Some(arrival(batch, request.object).map(|aura| (aura, host)))
        })
        .flatten()
        .collect::<Vec<_>>();
    if attachments.is_empty() {
        return Ok(Vec::new());
    }
    let mut preview = state.clone();
    crate::state::apply_zone_change_batch_in_event(&mut preview, batch)
        .map_err(|_| EngineFault::ZoneChange)?;
    let ids = preview
        .relations()
        .next_ids_with_limit(attachments.len(), super::MAXIMUM_LIVE_ARENA_ENTRIES)
        .map_err(|_| EngineFault::Arena)?;
    let game = queries.query(&preview).address().game;
    ids.into_iter()
        .zip(attachments)
        .map(|(id, (aura, host))| {
            let host = match host {
                TargetRef::Object(object) => RelationEndpoint::Object(*object),
                TargetRef::Player(player) => RelationEndpoint::Player(*player),
                TargetRef::Team(_) => return Err(EngineFault::InvalidResolutionEffect),
            };
            let reference = ObjectReference::Live(aura);
            Ok(MagicEventKind::RelationCreated(RelationState {
                id,
                game,
                kind: RelationKind::Attachment,
                from: RelationEndpoint::Object(aura),
                to: host,
                source: RulesSource::Object(reference.clone()),
                created_at: state.next_timestamp,
                duration: Duration::WhileSource(reference),
            }))
        })
        .collect()
}

fn endpoint(target: Target) -> RelationEndpoint {
    match target {
        Target::Object(object) => RelationEndpoint::Object(object),
        Target::Player(player) => RelationEndpoint::Player(player),
    }
}

fn legal(
    state: &MagicState,
    queries: RulesEnvironment<'_>,
    aura: ObjectId,
    predicate: &TargetPredicate,
    host: RelationEndpoint,
) -> Result<bool, EngineFault> {
    let query = queries.query(state);
    if matches!(host, RelationEndpoint::Object(object) if object == aura
        || query.object(object).is_some_and(|object| matches!(&object.role,
            ObjectRole::Permanent(permanent) if permanent.phased_out)))
    {
        return Ok(false);
    }
    super::state_based::aura_target_legal(state, queries, aura, predicate, host, false)
}

pub(super) enum EntryBinding {
    Continue,
    Prohibited,
}

pub(super) fn bind(
    state: &MagicState,
    queries: RulesEnvironment<'_>,
    batch: &mut ZoneChangeBatch,
    old: ObjectId,
    host: &TargetRef,
) -> Result<EntryBinding, EngineFault> {
    let Some(aura) = arrival(batch, old) else {
        return Ok(EntryBinding::Continue);
    };
    let host = match host {
        TargetRef::Object(object) => RelationEndpoint::Object(*object),
        TargetRef::Player(player) => RelationEndpoint::Player(*player),
        TargetRef::Team(_) => return Err(EngineFault::InvalidResolutionEffect),
    };
    let mut preview = state.clone();
    crate::state::apply_zone_change_batch_in_event(&mut preview, batch)
        .map_err(|_| EngineFault::ZoneChange)?;
    let query = queries.query(&preview);
    let current = query
        .current_characteristics_shared(aura)
        .map_err(|_| EngineFault::Characteristics)?;
    let Some(enchant) = query
        .aura_spell_ability(aura)
        .or_else(|| query.enchant_ability_among(&current.abilities))
        .and_then(|ability| ability.targets.first())
    else {
        return Ok(EntryBinding::Continue);
    };
    if query.object_has_permanent_type(aura, PermanentType::Creature)?
        || !legal(&preview, queries, aura, &enchant.predicate, host)?
    {
        return Ok(EntryBinding::Prohibited);
    }
    let id = preview
        .relations()
        .next_ids_with_limit(1, super::MAXIMUM_LIVE_ARENA_ENTRIES)
        .map_err(|_| EngineFault::Arena)?
        .into_iter()
        .next()
        .ok_or(EngineFault::Arena)?;
    let reference = ObjectReference::Live(aura);
    batch.entry_attachment = Some(Box::new(RelationState {
        id,
        game: query.address().game,
        kind: RelationKind::Attachment,
        from: RelationEndpoint::Object(aura),
        to: host,
        source: RulesSource::Object(reference.clone()),
        created_at: state.next_timestamp,
        duration: Duration::WhileSource(reference),
    }));
    Ok(EntryBinding::Continue)
}
