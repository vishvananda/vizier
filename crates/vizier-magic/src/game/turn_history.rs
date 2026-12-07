//! Recording what the rules read of the past into the state's
//! [`RulesHistory`] as it happens, and reading it back.
//!
//! A fact is recorded when the event that makes it is staged, after
//! everything else the event staged, and read from the state: a position
//! reads the same whatever event history it carries, and a search carries
//! none.

use std::collections::BTreeMap;

use vizier_content_magic::PermanentType;
use vizier_core::PlayerId;

use super::EngineFault;
use super::evaluator::RuntimeQueries;
use super::query::RulesQuery;
use crate::state::{
    DamageEvent, DamageRecipient, FlowId, GameInstanceId, GameInt, HistoryFactKind,
    HistoryObservation, HistoryObservationKind, HistoryRecipient, HistorySpan, MagicEventKind,
    MagicState, ObjectReference, ObjectRole, RuleTag, RulesHistory, TurnId, ZoneChangeBatch,
    ZoneKind,
};

/// The engine's record of the past: no rule of its own.
pub(super) const RULES_HISTORY: RuleTag = RuleTag(100_000);

/// The history changes `event` makes, one a game it records a fact in.
pub(super) fn record(
    state: &MagicState,
    pack: &crate::CardPack,
    rules: &crate::state::CharacteristicRules,
    event: &MagicEventKind,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let observed = observations(state, pack, rules, event)?;
    observed
        .into_iter()
        .filter_map(|(game, observed)| {
            let before = state.instances.get(game)?.rules_history.clone();
            let mut after = before.clone();
            for observation in observed {
                if after.observe(&observation).is_err() {
                    return Some(Err(EngineFault::ProgramEvaluation));
                }
            }
            (after != before).then_some(Ok(MagicEventKind::RulesHistoryChanged {
                game,
                before,
                after,
            }))
        })
        .collect()
}

/// Captures primitive evidence after the event's staged consequences. It never
/// copies `RulesHistoryChanged` or uses its derived `after` value. A recipient
/// adapter must capture these inputs at this boundary, then redact and bind them.
pub(super) fn observations(
    state: &MagicState,
    pack: &crate::CardPack,
    rules: &crate::state::CharacteristicRules,
    event: &MagicEventKind,
) -> Result<BTreeMap<GameInstanceId, Vec<HistoryObservation>>, EngineFault> {
    // As a turn ends, the facts of the turn go, the game's stay, and the
    // player whose turn it was has completed it.
    if let MagicEventKind::TurnChanged {
        game,
        flow,
        before: ending,
        after: starting,
    } = event
        && ending.turn != starting.turn
    {
        if state.instances.get(*game).is_none() {
            return Ok(BTreeMap::new());
        }
        return Ok(BTreeMap::from([(
            *game,
            vec![observation(
                *flow,
                starting.turn,
                HistoryObservationKind::TurnBegan {
                    ending: ending.turn,
                    player: ending.player.id(),
                },
            )],
        )]));
    }
    let mut facts = BTreeMap::<GameInstanceId, Vec<HistoryObservation>>::new();
    match event {
        MagicEventKind::LifeChanged {
            game,
            player,
            before,
            after,
        } if after > before => {
            if let Some(context) = state.active_or_enclosing_flow(*game) {
                facts.entry(*game).or_default().push(observation(
                    context.address().flow,
                    context.flow().turn.turn,
                    HistoryObservationKind::LifeGained { player: *player },
                ));
            }
        }
        MagicEventKind::CardsDrawn {
            game,
            player,
            cards,
        } => draw_facts(state, pack, rules, (*game, *player, cards), &mut facts)?,
        MagicEventKind::ObjectCreated { object, .. } => {
            tapped_for_ability_facts(state, object, &mut facts);
            super::celebration::created_entry(state, pack, rules, object, &mut facts)?;
        }
        MagicEventKind::DamageDealt(damage) => {
            damage_facts(state, pack, rules, damage, &mut facts)?;
        }
        MagicEventKind::ZoneChanged(changes) => {
            super::mayhem::discard_observations(state, changes, &mut facts);
            death_facts(state, pack, rules, changes, &mut facts)?;
            super::revolt::departure_facts(state, changes, &mut facts);
            super::celebration::zone_entries(state, pack, rules, changes, &mut facts)?;
        }
        _ => {}
    }
    super::void_history::observe(state, pack, rules, event, &mut facts)?;
    super::targeting_history::observe(state, pack, rules, event, &mut facts)?;
    Ok(facts)
}

fn observation(flow: FlowId, turn: TurnId, kind: HistoryObservationKind) -> HistoryObservation {
    HistoryObservation { flow, turn, kind }
}

fn damage_facts(
    state: &MagicState,
    pack: &crate::CardPack,
    rules: &crate::state::CharacteristicRules,
    damage: &DamageEvent,
    facts: &mut BTreeMap<GameInstanceId, Vec<HistoryObservation>>,
) -> Result<(), EngineFault> {
    for assignment in &damage.assignments {
        // Only a permanent's identity is read, and a spell leaves the stack
        // as it resolves.
        let source = match assignment.source {
            ObjectReference::Live(object)
                if state
                    .objects()
                    .get(object)
                    .is_some_and(|object| matches!(object.role, ObjectRole::Permanent(_))) =>
            {
                Some(assignment.source.clone())
            }
            _ => None,
        };
        for recipient in &assignment.recipients {
            let (game, recipient, amount) = match *recipient {
                DamageRecipient::Player {
                    game,
                    player,
                    amount,
                } => (game, HistoryRecipient::Player(player), amount),
                DamageRecipient::Object { object, amount } => {
                    let Some(state) = state.objects().get(object) else {
                        continue;
                    };
                    (
                        state.game,
                        HistoryRecipient::Object(ObjectReference::Live(object)),
                        amount,
                    )
                }
            };
            if amount <= GameInt::ZERO {
                continue;
            }
            let Some(context) = state.active_or_enclosing_flow(game) else {
                continue;
            };
            let query = RulesQuery::for_flow(state, context.address(), pack, rules)
                .map_err(|_| EngineFault::ZoneTriggerRegion)?;
            let (flow, turn) = (query.address().flow, query.active_flow().turn.turn);
            let source_types = permanent_type_bits(query, &assignment.source);
            let recipient_types = match &recipient {
                HistoryRecipient::Object(object) => permanent_type_bits(query, object),
                HistoryRecipient::Player(_) => 0,
            };
            let recorded = facts.entry(game).or_default();
            recorded.push(observation(
                flow,
                turn,
                HistoryObservationKind::Damage {
                    source: source.clone(),
                    source_types,
                    recipient_types,
                    recipient,
                    amount,
                },
            ));
        }
    }
    Ok(())
}

fn permanent_type_bits(query: RulesQuery<'_>, object: &ObjectReference) -> u8 {
    PermanentType::ALL
        .into_iter()
        .filter(|kind| {
            RuntimeQueries::object_has_permanent_type(&query, object, *kind) == Some(true)
        })
        .fold(0, |bits, kind| bits | kind.runtime_bit())
}

fn death_facts(
    state: &MagicState,
    pack: &crate::CardPack,
    rules: &crate::state::CharacteristicRules,
    changes: &ZoneChangeBatch,
    facts: &mut BTreeMap<GameInstanceId, Vec<HistoryObservation>>,
) -> Result<(), EngineFault> {
    let game = changes.game;
    // A pack without creatures has no deaths to record.
    let (Some(creature), Some(context)) =
        (pack.creature_type(), state.active_or_enclosing_flow(game))
    else {
        return Ok(());
    };
    let query = RulesQuery::for_flow(state, context.address(), pack, rules)
        .map_err(|_| EngineFault::ZoneTriggerRegion)?;
    let (flow, turn) = (query.address().flow, query.active_flow().turn.turn);
    let battlefield = query.location(ZoneKind::Battlefield, None);
    for transition in &changes.transitions {
        if transition.from.location != battlefield
            || !transition
                .last_known
                .characteristics
                .type_line
                .card_types
                .contains(&creature)
        {
            continue;
        }
        let mut graveyard = transition
            .successors
            .iter()
            .filter(|successor| {
                successor.object.game == game
                    && query
                        .active_game()
                        .regions
                        .get(successor.to.location.region)
                        .is_some_and(|region| region.kind == ZoneKind::Graveyard)
            })
            .peekable();
        if graveyard.peek().is_none() {
            continue;
        }
        let arrivals = graveyard
            .filter(|successor| !successor.object.is_token())
            .map(|successor| ObjectReference::Live(successor.object.id))
            .collect();
        facts.entry(game).or_default().push(observation(
            flow,
            turn,
            HistoryObservationKind::CreatureDied {
                snapshot: ObjectReference::LastKnown(transition.last_known.id),
                arrivals,
            },
        ));
    }
    Ok(())
}

/// An activated ability put on the stack locks the objects chosen for its
/// cost; those still on the battlefield and tapped were tapped to pay it
/// (602.2h). A sacrificed or discarded one is no permanent now.
fn tapped_for_ability_facts(
    state: &MagicState,
    object: &crate::state::ObjectState,
    facts: &mut BTreeMap<GameInstanceId, Vec<HistoryObservation>>,
) {
    let ObjectRole::StackAbility(ability) = &object.role else {
        return;
    };
    if ability.is_copy || ability.kind != crate::state::StackAbilityKind::Activated {
        return;
    }
    let Some(context) = state.active_or_enclosing_flow(object.game) else {
        return;
    };
    let (flow, turn) = (context.address().flow, context.flow().turn.turn);
    for chosen in &ability.choices.ordered_objects {
        let ObjectReference::Live(permanent) = chosen else {
            continue;
        };
        let tapped = state.objects().get(*permanent).is_some_and(
            |permanent| matches!(&permanent.role, ObjectRole::Permanent(state) if state.tapped),
        );
        if tapped {
            facts.entry(object.game).or_default().push(observation(
                flow,
                turn,
                HistoryObservationKind::AbilityCostTapped {
                    permanent: Some(chosen.clone()),
                    source: ability.source.clone(),
                },
            ));
        }
    }
}

/// The draws of `(game, player, cards)`, a `CardsDrawn` event's parts.
fn draw_facts(
    state: &MagicState,
    pack: &crate::CardPack,
    rules: &crate::state::CharacteristicRules,
    (game, player, cards): (GameInstanceId, PlayerId, &ZoneChangeBatch),
    facts: &mut BTreeMap<GameInstanceId, Vec<HistoryObservation>>,
) -> Result<(), EngineFault> {
    let Some(context) = state.active_or_enclosing_flow(game) else {
        return Ok(());
    };
    let query = RulesQuery::for_flow(state, context.address(), pack, rules)
        .map_err(|_| EngineFault::ZoneTriggerRegion)?;
    let (flow, turn) = (query.address().flow, query.active_flow().turn.turn);
    let hand = query.location(ZoneKind::Hand, Some(player));
    let recorded = facts.entry(game).or_default();
    let successors = cards
        .transitions
        .iter()
        .flat_map(|transition| &transition.successors)
        .filter(|successor| successor.object.game == game && successor.to.location == hand);
    let cards = successors
        .map(|successor| Some(ObjectReference::Live(successor.object.id)))
        .collect::<Vec<_>>();
    if !cards.is_empty() {
        recorded.push(observation(
            flow,
            turn,
            HistoryObservationKind::CardsDrawn { player, cards },
        ));
    }
    Ok(())
}

/// The facts of the turn in progress in `query`'s flow.
pub(super) fn this_turn(query: RulesQuery<'_>) -> impl Iterator<Item = &HistoryFactKind> {
    let flow = query.address().flow;
    let turn = query.active_flow().turn.turn;
    history(query).facts.iter().filter_map(move |fact| {
        (fact.span == HistorySpan::Turn && fact.flow == flow && fact.turn == turn)
            .then_some(&fact.kind)
    })
}

/// The facts of the game so far in `query`'s flow.
pub(super) fn this_game(query: RulesQuery<'_>) -> impl Iterator<Item = &HistoryFactKind> {
    let flow = query.address().flow;
    history(query).facts.iter().filter_map(move |fact| {
        (fact.span == HistorySpan::Game && fact.flow == flow).then_some(&fact.kind)
    })
}

fn history(query: RulesQuery<'_>) -> &RulesHistory {
    &query.active_game().rules_history
}

/// A damage dealt to a player this turn.
pub(super) struct PlayerDamage<'a> {
    /// The source, when it was a permanent.
    pub source: Option<&'a ObjectReference>,
    pub player: PlayerId,
    pub amount: i64,
    /// The source's permanent types as it dealt the damage, as runtime bits.
    pub types: u8,
}

/// Each damage dealt to a player in this turn.
pub(super) fn player_damage_this_turn(
    query: RulesQuery<'_>,
) -> impl Iterator<Item = PlayerDamage<'_>> {
    this_turn(query).filter_map(|kind| match kind {
        HistoryFactKind::Damage {
            source,
            source_types,
            recipient: HistoryRecipient::Player(player),
            amount,
            ..
        } => Some(PlayerDamage {
            source: source.as_ref(),
            player: *player,
            amount: amount.get(),
            types: *source_types,
        }),
        _ => None,
    })
}

/// Whether `source`, or any source when it is `None`, dealt damage to
/// `subject` this turn.
pub(super) fn damaged_this_turn(
    query: RulesQuery<'_>,
    source: Option<&ObjectReference>,
    subject: &ObjectReference,
) -> bool {
    damaged_object_this_turn(query, source, subject, None)
}

pub(super) fn damaged_creature_this_turn(
    query: RulesQuery<'_>,
    source: &ObjectReference,
    subject: &ObjectReference,
) -> bool {
    damaged_object_this_turn(query, Some(source), subject, Some(PermanentType::Creature))
}

fn damaged_object_this_turn(
    query: RulesQuery<'_>,
    source: Option<&ObjectReference>,
    subject: &ObjectReference,
    recipient_type: Option<PermanentType>,
) -> bool {
    this_turn(query).any(|kind| {
        matches!(kind, HistoryFactKind::Damage {
            source: dealt_by,
            recipient_types,
            recipient: HistoryRecipient::Object(object),
            ..
        } if object == subject
            && (source.is_none() || dealt_by.as_ref() == source)
            && recipient_type.is_none_or(|kind| recipient_types & kind.runtime_bit() != 0))
    })
}

/// Each creature that died this turn, by its snapshot.
pub(super) fn deaths_this_turn(query: RulesQuery<'_>) -> impl Iterator<Item = &ObjectReference> {
    death_receipts_this_turn(query).map(|(creature, _)| creature)
}

/// The exact battlefield and surviving graveyard incarnations for each death.
pub(super) fn death_receipts_this_turn(
    query: RulesQuery<'_>,
) -> impl Iterator<Item = (&ObjectReference, &[ObjectReference])> {
    this_turn(query).filter_map(|kind| match kind {
        HistoryFactKind::Died { creature, arrivals } => Some((creature, arrivals.as_slice())),
        _ => None,
    })
}

pub(super) fn damage_death_receipts<'a>(
    query: RulesQuery<'a>,
    source: &'a ObjectReference,
) -> impl Iterator<Item = (&'a ObjectReference, &'a [ObjectReference])> + 'a {
    death_receipts_this_turn(query)
        .filter(move |(creature, _)| super::damage_history::matches(query, source, creature))
}

/// The cards `player` drew this turn that are still in their hand, with the
/// order they were drawn in.
pub(super) fn drawn_this_turn(
    query: RulesQuery<'_>,
    player: PlayerId,
) -> impl Iterator<Item = (u32, vizier_core::ObjectId)> + '_ {
    let hand = query.location(ZoneKind::Hand, Some(player));
    this_turn(query).filter_map(move |kind| match kind {
        HistoryFactKind::Drew {
            player: drew,
            card: Some(ObjectReference::Live(card)),
            ordinal,
        } if *drew == player
            && query
                .object(*card)
                .is_some_and(|object| object.location == hand) =>
        {
            Some((*ordinal, *card))
        }
        _ => None,
    })
}

/// The last card `player` drew this turn, while it is in their hand.
pub(super) fn last_drawn_this_turn(
    query: RulesQuery<'_>,
    player: PlayerId,
) -> Option<vizier_core::ObjectId> {
    let last = this_turn(query)
        .filter_map(|kind| match kind {
            HistoryFactKind::Drew {
                player: drew,
                card,
                ordinal,
            } if *drew == player => Some((*ordinal, card.as_ref())),
            _ => None,
        })
        .max_by_key(|(ordinal, _)| *ordinal)?;
    let ObjectReference::Live(card) = last.1? else {
        return None;
    };
    let hand = query.location(ZoneKind::Hand, Some(player));
    query
        .object(*card)
        .is_some_and(|object| object.location == hand)
        .then_some(*card)
}

/// Whether `permanent` was tapped this turn to pay the cost of an ability
/// of `source`, which may since have left: both are compared as objects.
pub(super) fn tapped_for_ability_this_turn(
    query: RulesQuery<'_>,
    permanent: vizier_core::ObjectId,
    source: &ObjectReference,
) -> bool {
    let Some(source) = query.reference_object(source).map(|object| object.id) else {
        return false;
    };
    this_turn(query).any(|kind| {
        matches!(kind, HistoryFactKind::TappedForAbility {
            permanent: Some(ObjectReference::Live(tapped)),
            source: paid_for,
        } if *tapped == permanent
            && query.reference_object(paid_for).is_some_and(|object| object.id == source))
    })
}

/// The turn `player` last completed in `query`'s flow.
pub(super) fn last_completed_turn(query: RulesQuery<'_>, player: PlayerId) -> Option<TurnId> {
    let flow = query.address().flow;
    history(query)
        .facts
        .iter()
        .find_map(|fact| match fact.kind {
            HistoryFactKind::TurnEnded { player: ended }
                if ended == player && fact.flow == flow =>
            {
                Some(fact.turn)
            }
            _ => None,
        })
}
