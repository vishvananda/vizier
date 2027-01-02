//! The general damage observer. The sources and the damaged permanents satisfy
//! the shared object predicate. Each observing ability tests each damage
//! assignment and each recipient once.
use std::collections::BTreeMap;

use vizier_content_magic::{
    AbilityDefinition, DamageDealer, DamageKindFilter, DamageRecorded, DamageWatch,
    DamageWatchGrouping, DamagedPlayers, EventRole, TargetObjectDomain, TargetPredicate,
    TargetPredicateInput, TriggerObservationCondition, TriggerSubject,
};
use vizier_core::{EventSeq, ObjectId, PlayerId};
use vizier_rules::ObjectPredicate;

use crate::game::EngineFault;
use crate::game::query::RulesQuery;
use crate::game::token_damage_trigger::Input;
use crate::game::triggers::ObservedTrigger;
use crate::state::{
    DamageEvent, DamageRecipient, GameInt, ObjectReference, ObjectRole, TypedValue, ZoneKind,
};

/// The observing ability. The source of a created watcher may have left
/// (rule 603.7d to 603.7f).
pub(in crate::game) struct Watcher<'a> {
    pub source: ObjectReference,
    pub controller: PlayerId,
    pub ability: &'a AbilityDefinition,
    /// The object that a created watcher records (rule 603.7c).
    pub recorded: Option<&'a ObjectReference>,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Damaged {
    Player(PlayerId),
    Permanent(ObjectId),
}

/// The members of one observation that the grouping keeps apart.
type Group<'a> = (Option<&'a ObjectReference>, Option<Damaged>);

fn object_predicate(
    predicate: Option<&TargetPredicate>,
) -> Result<Option<(&ObjectPredicate, &[TargetPredicateInput])>, EngineFault> {
    let Some(predicate) = predicate else {
        return Ok(None);
    };
    let TargetPredicate::ObjectMatching {
        domain: TargetObjectDomain::Permanent,
        predicate,
        inputs,
    } = predicate
    else {
        return Err(EngineFault::UnsupportedTriggerEffect);
    };
    Ok(Some((predicate, inputs)))
}

/// Damage is observed as it is dealt, before any state-based action can remove
/// a source or a damaged permanent (rules 120.3 and 704.3). A departed source
/// is read from its last known information (rule 608.2h). The amounts are the
/// damage dealt after replacement and prevention (rule 120.4).
pub(super) fn collect(input: Input<'_, '_>, watch: DamageWatch) -> Result<(), EngineFault> {
    let Input {
        query,
        damage,
        excess,
        caused_by,
        source,
        controller,
        ability,
        output,
    } = input;
    let watcher = Watcher {
        source: ObjectReference::Live(source),
        controller,
        ability,
        recorded: None,
    };
    observe(query, (damage, excess, caused_by), watcher, watch, output)
}

/// The watches of cards in graveyards (rule 113.6k).
pub(in crate::game) fn collect_graveyard(
    query: RulesQuery<'_>,
    (damage, excess, caused_by): (&DamageEvent, &BTreeMap<ObjectId, i64>, EventSeq),
    output: &mut Vec<ObservedTrigger>,
) -> Result<(), EngineFault> {
    let kind = vizier_content_magic::TriggerEventKind::Damage;
    for waiting in crate::game::graveyard_watchers::watching(query, kind)? {
        let Some(TriggerSubject::MatchingDamage(watch)) = waiting
            .ability
            .trigger
            .as_ref()
            .map(|trigger| trigger.subject)
        else {
            continue;
        };
        let watcher = Watcher {
            source: waiting.source,
            controller: waiting.controller,
            ability: waiting.ability,
            recorded: None,
        };
        observe(query, (damage, excess, caused_by), watcher, watch, output)?;
    }
    Ok(())
}

/// The watches of emblems, which are in the command zone (rules 113.6 and
/// 114.4). The work is linear in the emblems and their abilities.
pub(in crate::game) fn collect_emblems(
    query: RulesQuery<'_>,
    (damage, excess, caused_by): (&DamageEvent, &BTreeMap<ObjectId, i64>, EventSeq),
    output: &mut Vec<ObservedTrigger>,
) -> Result<(), EngineFault> {
    for id in crate::game::triggers::step_sources::command_zone(query) {
        // A face-up card of the command zone is a source of its own, with
        // the permanents; only an emblem is observed here.
        if !query
            .object(id)
            .is_some_and(|object| matches!(object.role, ObjectRole::Emblem { .. }))
        {
            continue;
        }
        let (controller, definition) = crate::game::variant_deck::command_source(query, id)
            .ok_or(EngineFault::AbilityDefinition)?;
        let face = query
            .pack
            .default_face(definition)
            .ok_or(EngineFault::AbilityDefinition)?;
        for ability in &face.abilities {
            let Some(ability) = query.pack.catalog().ability(*ability) else {
                continue;
            };
            let Some(TriggerSubject::MatchingDamage(watch)) =
                ability.trigger.as_ref().map(|trigger| trigger.subject)
            else {
                continue;
            };
            let watcher = Watcher {
                source: ObjectReference::Live(id),
                controller,
                ability,
                recorded: None,
            };
            observe(query, (damage, excess, caused_by), watcher, watch, output)?;
        }
    }
    Ok(())
}

/// The lands that `player` controls, in one pass over the battlefield.
fn lands(query: RulesQuery<'_>, player: PlayerId) -> usize {
    let land = query.pack.catalog().registries.card_types.id_for("Land");
    query
        .objects_in(query.location(ZoneKind::Battlefield, None))
        .iter()
        .filter(|object| query.controller(**object) == Some(player))
        .filter(|object| crate::game::query::object_has_type(query, **object, land))
        .count()
}

/// The observations of one watch for one damage event.
pub(in crate::game) fn observe(
    query: RulesQuery<'_>,
    (damage, excess, caused_by): (&DamageEvent, &BTreeMap<ObjectId, i64>, EventSeq),
    Watcher {
        source: watcher,
        controller,
        ability,
        recorded,
    }: Watcher<'_>,
    watch: DamageWatch,
    output: &mut Vec<ObservedTrigger>,
) -> Result<(), EngineFault> {
    if (watch.recorded == DamageRecorded::Nothing) != recorded.is_none() {
        return Err(EngineFault::UnsupportedTriggerEffect);
    }
    let trigger = ability
        .trigger
        .as_ref()
        .ok_or(EngineFault::ZoneTriggerMissingMetadata)?;
    let source_filter = object_predicate(trigger.object_filter.as_ref())?;
    if watch.watches_excess() && (!watch.excess_is_named() || source_filter.is_some()) {
        return Err(EngineFault::UnsupportedTriggerEffect);
    }
    let (damaged_filter, exact, toughness) = match trigger.observation_condition.as_ref() {
        None => (None, None, false),
        Some(TriggerObservationCondition::DamagedPermanent(predicate)) => {
            (object_predicate(Some(predicate))?, None, false)
        }
        Some(TriggerObservationCondition::RecipientDamageEquals(amount))
            if *amount > 0 && watch.tests_each_recipient() =>
        {
            (None, Some(GameInt::new(i64::from(*amount))), false)
        }
        Some(TriggerObservationCondition::DamageEqualsToughness(predicate))
            if watch.tests_recipient_toughness() =>
        {
            (object_predicate(Some(predicate))?, None, true)
        }
        Some(_) => return Err(EngineFault::UnsupportedTriggerEffect),
    };
    let substitutions = crate::game::text_words::ability_substitutions(query, &watcher, ability.id);
    let holds = |filter: Option<(&ObjectPredicate, &[TargetPredicateInput])>,
                 object: &ObjectReference| {
        filter.is_none_or(|filter| {
            crate::game::query::bound_predicate_holds(
                query,
                controller,
                Some(&watcher),
                object,
                filter,
                &substitutions,
            )
        })
    };
    let host = match (watch.dealer, &watcher) {
        (DamageDealer::AttachedHost, ObjectReference::Live(source)) => {
            query.attached_object(*source)
        }
        (DamageDealer::AttachedHost, ObjectReference::LastKnown(_))
        | (DamageDealer::Object | DamageDealer::Permanent | DamageDealer::Spell, _) => None,
    };
    let attached_player = match &watcher {
        ObjectReference::Live(source) => query.attached_player(*source),
        ObjectReference::LastKnown(_) => None,
    };
    let dealer_matches = |dealer: &ObjectReference| {
        let role = || query.reference_object(dealer).map(|object| &object.role);
        let kind = match watch.dealer {
            DamageDealer::Object => true,
            DamageDealer::Permanent => matches!(role(), Some(ObjectRole::Permanent(_))),
            DamageDealer::Spell => matches!(role(), Some(ObjectRole::Spell(_))),
            DamageDealer::AttachedHost => {
                host.is_some_and(|host| query.object_reference_matches(dealer, host))
            }
        };
        kind && (watch.recorded != DamageRecorded::Dealer || recorded == Some(dealer))
            && holds(source_filter, dealer)
    };
    // Each observation keeps the source of its first member, and for an
    // ability that names them, each source once.
    let keeps = crate::game::event_members::keeps(ability);
    let mut observations: Vec<(Group<'_>, GameInt, &ObjectReference)> = Vec::new();
    let mut members: Vec<Vec<ObjectReference>> = Vec::new();
    let mut positions: BTreeMap<Group<'_>, usize> = BTreeMap::new();
    // Only a source-grouped amount test needs a second key. A recipient
    // may recur in another assignment of this same event.
    let mut by_recipient = BTreeMap::<usize, BTreeMap<Damaged, GameInt>>::new();
    // The excess of one permanent counts once, not once for each source.
    let mut counted = std::collections::BTreeSet::new();
    let mut players = std::collections::BTreeSet::new();
    for assignment in &damage.assignments {
        let kind_matches = match watch.kind {
            DamageKindFilter::Any | DamageKindFilter::Excess => true,
            DamageKindFilter::Combat => assignment.combat,
            DamageKindFilter::Noncombat | DamageKindFilter::ExcessNoncombat => !assignment.combat,
        };
        if !kind_matches {
            continue;
        }
        let mut dealer = None;
        for recipient in &assignment.recipients {
            if !crate::game::damage_triggers::recipient_in_game(query, recipient) {
                continue;
            }
            let (damaged, amount) = match recipient {
                DamageRecipient::Player { player, amount, .. } => {
                    let player_counts = match watch.players {
                        DamagedPlayers::Excluded => false,
                        DamagedPlayers::Any => true,
                        DamagedPlayers::Opponents => {
                            query.players_are_opponents(controller, *player)
                        }
                        DamagedPlayers::Controller => *player == controller,
                        DamagedPlayers::Attached => attached_player == Some(*player),
                        DamagedPlayers::Others => *player != controller,
                        DamagedPlayers::SourceOwner => {
                            query
                                .reference_object(&assignment.source)
                                .and_then(|source| query.owner(source.id))
                                == Some(*player)
                        }
                        DamagedPlayers::MoreLands => {
                            lands(query, *player) > lands(query, controller)
                        }
                    };
                    if !player_counts {
                        continue;
                    }
                    (Damaged::Player(*player), *amount)
                }
                DamageRecipient::Object { object, amount } => {
                    let permanent = ObjectReference::Live(*object);
                    if !watch.permanents
                        || watch.recorded == DamageRecorded::Recipient
                            && recorded != Some(&permanent)
                        || !holds(damaged_filter, &permanent)
                    {
                        continue;
                    }
                    let amount = if !watch.watches_excess() {
                        *amount
                    } else if counted.insert(*object) {
                        // A missing entry is an excess that was not read.
                        GameInt::new(
                            *excess
                                .get(object)
                                .ok_or(EngineFault::UnsupportedTriggerEffect)?,
                        )
                    } else {
                        continue;
                    };
                    (Damaged::Permanent(*object), amount)
                }
            };
            if amount <= GameInt::ZERO
                || !*dealer.get_or_insert_with(|| dealer_matches(&assignment.source))
            {
                continue;
            }
            let group = match watch.grouping {
                DamageWatchGrouping::EachPair => (Some(&assignment.source), Some(damaged)),
                DamageWatchGrouping::EachSource => (Some(&assignment.source), None),
                DamageWatchGrouping::EachRecipient => (None, Some(damaged)),
                DamageWatchGrouping::Batch | DamageWatchGrouping::BatchPlayers => (None, None),
            };
            let position = *positions.entry(group).or_insert_with(|| {
                observations.push((group, GameInt::ZERO, &assignment.source));
                members.push(Vec::new());
                observations.len() - 1
            });
            if exact.is_some() {
                let part = by_recipient
                    .entry(position)
                    .or_default()
                    .entry(damaged)
                    .or_insert(GameInt::ZERO);
                *part = part
                    .checked_add(amount)
                    .map_err(|_| EngineFault::ProgramEvaluation)?;
            }
            // One assignment holds each recipient of its source.
            if keeps && members[position].last() != Some(&assignment.source) {
                members[position].push(assignment.source.clone());
            }
            // A count of players takes each damaged player once.
            let amount = match (watch.grouping, damaged) {
                (DamageWatchGrouping::BatchPlayers, Damaged::Player(player)) => {
                    GameInt::new(i64::from(players.insert(player)))
                }
                (DamageWatchGrouping::BatchPlayers, Damaged::Permanent(_)) => GameInt::ZERO,
                (
                    DamageWatchGrouping::EachPair
                    | DamageWatchGrouping::EachSource
                    | DamageWatchGrouping::EachRecipient
                    | DamageWatchGrouping::Batch,
                    _,
                ) => amount,
            };
            let total = &mut observations[position].1;
            *total = total
                .checked_add(amount)
                .map_err(|_| EngineFault::ProgramEvaluation)?;
        }
    }
    if observations.is_empty() {
        return Ok(());
    }
    let mut observations: Vec<_> = observations.into_iter().zip(members).collect();
    // Damaged players are observed in turn order from the active player.
    if watch.grouping == DamageWatchGrouping::EachRecipient {
        let ring = &query.active_game().player_ring;
        observations.sort_by_key(|(((_, damaged), _, _), _)| match damaged {
            Some(Damaged::Player(player)) => ring
                .iter()
                .position(|seat| seat == player)
                .unwrap_or(ring.len()),
            Some(Damaged::Permanent(_)) | None => ring.len(),
        });
    }
    let needs_amount =
        crate::game::damage_triggers::captures_event_amount(query.pack.catalog(), ability);
    let named = crate::game::damage_triggers::watched_object(query.pack.catalog(), ability);
    let names_dealer_controller = watch.names_dealer_controller()
        && crate::game::trigger_event_values::names_event_player(query.pack.catalog(), ability);
    for (position, (((dealer, damaged), total, first), members)) in
        observations.into_iter().enumerate()
    {
        // EachSource keeps first encounter order. One or many matching
        // recipients give exactly one trigger for that source.
        if let Some(required) = exact
            && !by_recipient
                .get(&position)
                .is_some_and(|parts| parts.values().any(|part| *part == required))
        {
            continue;
        }
        if toughness {
            let Some(Damaged::Permanent(permanent)) = damaged else {
                return Err(EngineFault::UnsupportedTriggerEffect);
            };
            let current = query
                .current_characteristics_shared(permanent)
                .map_err(|_| EngineFault::Characteristics)?;
            if current.toughness != Some(total) {
                continue;
            }
        }
        if keeps {
            output.push(ObservedTrigger {
                address: query.address(),
                ability: ability.clone(),
                source: watcher.clone(),
                controller,
                caused_by,
                captured: crate::game::event_members::capture(members)?,
            });
            continue;
        }
        let mut captured = Vec::new();
        if watch.stores_player() {
            let Some(Damaged::Player(player)) = damaged else {
                return Err(EngineFault::UnsupportedTriggerEffect);
            };
            captured.push(TypedValue::Player(player));
        }
        match named {
            // The source and the damaged permanent keep their identity, so
            // a later read has last known information (rule 608.2h).
            Some(EventRole::Dealer) => {
                let Some(dealer) = dealer else {
                    return Err(EngineFault::UnsupportedTriggerEffect);
                };
                captured.push(TypedValue::Object(dealer.clone()));
            }
            Some(EventRole::Object) => {
                let Some(Damaged::Permanent(permanent)) = damaged else {
                    return Err(EngineFault::UnsupportedTriggerEffect);
                };
                captured.push(TypedValue::Object(ObjectReference::Live(permanent)));
            }
            Some(
                EventRole::Player
                | EventRole::Amount
                | EventRole::KeptObject
                | EventRole::KeptPlayer
                | EventRole::KeptNumber,
            )
            | None => {}
        }
        if needs_amount {
            captured.push(TypedValue::Integer(total));
        }
        // "That player" comes before the damaged player (rule 603.2e).
        if names_dealer_controller {
            let player = crate::game::trigger_reference::reference_controller(query, first)
                .ok_or(EngineFault::TriggerPlayer)?;
            captured.insert(0, TypedValue::Player(player));
        }
        output.push(ObservedTrigger {
            address: query.address(),
            ability: ability.clone(),
            source: watcher.clone(),
            controller,
            caused_by,
            captured,
        });
    }
    Ok(())
}
