//! "Reveal the first card you draw each turn" and the abilities linked to it
//! (CR 607.2). The reveal is made as the card is drawn, before a later draw
//! of the same instruction (CR 121.2).
//!
//! A permanent whose line says "you may reveal" offers itself in the choice
//! that the draw asks (see `miracle::draw`).
//!
//! Work: the live static restrictions once for the first draw of a player in
//! a turn, and the abilities of each permanent that reveals it.

use vizier_content_magic::{PlayerAction, StaticRestriction, TriggerEventKind};
use vizier_core::{EventSeq, ObjectId, PlayerId};

use super::command::{BoundaryContext, stage_boundary_events};
use super::triggers::ObservedTrigger;
use super::{EngineFault, query::RulesQuery};
use crate::state::{
    CardObservation, CauseRef, CommittedEvent, Duration, EventTransaction, KnowledgeMask,
    ObjectReference, RulesSource, TypedValue,
};

/// One permanent that reveals the card, and its linked abilities that see it.
struct Revealer {
    source: ObjectId,
    seen: Vec<vizier_content_magic::AbilityDefinition>,
    /// The ability that names the reveal when none sees the card.
    linked: vizier_content_magic::AbilityDefId,
}

/// The permanents whose controller reveals their first draw of this turn,
/// all the time or by choice.
fn sources(
    query: RulesQuery<'_>,
    player: PlayerId,
    by_choice: bool,
) -> Result<Vec<ObjectId>, EngineFault> {
    let own_turn = query.active_flow().turn.player.active() == Some(player);
    let mut sources = Vec::new();
    for restriction in query.live_static_restrictions()?.iter() {
        if let StaticRestriction::RevealFirstDraw {
            own_turns_only,
            optional,
        } = restriction.restriction
            && optional == by_choice
            && (own_turn || !own_turns_only)
            && restriction.you(query) == Some(player)
            && !sources.contains(&restriction.source)
        {
            sources.push(restriction.source);
        }
    }
    sources.sort_unstable();
    Ok(sources)
}

/// The permanents that this player may reveal a first draw for.
pub(super) fn optional_sources(
    query: RulesQuery<'_>,
    player: PlayerId,
) -> Result<Vec<ObjectId>, EngineFault> {
    sources(query, player, true)
}

fn revealers(
    query: RulesQuery<'_>,
    player: PlayerId,
    card: ObjectId,
    sources: Vec<ObjectId>,
) -> Result<Vec<Revealer>, EngineFault> {
    let kind = TriggerEventKind::PlayerAction(PlayerAction::RevealFirstDraw);
    let mut revealers = Vec::new();
    for source in sources {
        let current = query
            .current_characteristics_shared(source)
            .map_err(|_| EngineFault::Characteristics)?;
        let abilities = query
            .ability_instances(source, current.abilities.as_slice(), |ability| {
                ability
                    .trigger
                    .as_ref()
                    .is_some_and(|trigger| trigger.observes(kind))
            })
            .map_err(|_| EngineFault::Characteristics)?;
        let Some(linked) = abilities.first().map(|ability| ability.id) else {
            continue;
        };
        let mut seen = Vec::new();
        for ability in abilities {
            let trigger = ability
                .trigger
                .as_ref()
                .ok_or(EngineFault::AbilityDefinition)?;
            if trigger.observation_condition.is_some() {
                return Err(EngineFault::TriggerConditionProgramUnhandled);
            }
            let matches = match &trigger.object_filter {
                None => true,
                Some(filter) => super::player_action_triggers::object_matches(
                    query,
                    (ability.id, source, player),
                    filter,
                    &ObjectReference::Live(card),
                )?,
            };
            if matches {
                seen.push(ability.clone());
            }
        }
        revealers.push(Revealer {
            source,
            seen,
            linked,
        });
    }
    Ok(revealers)
}

/// The reveals that no player chooses, as the card is drawn.
pub(super) fn stage(
    transaction: &mut EventTransaction<'_>,
    context: &mut BoundaryContext<'_>,
    cause: CauseRef,
    parent: Option<EventSeq>,
    player: PlayerId,
    card: ObjectId,
) -> Result<Vec<CommittedEvent>, EngineFault> {
    let query = context.queries.query(transaction.state());
    let found = revealers(query, player, card, sources(query, player, false)?)?;
    show(transaction, context, cause, parent, player, card, found)
}

/// The reveal that the player chose to make for this permanent.
pub(super) fn stage_chosen(
    transaction: &mut EventTransaction<'_>,
    context: &mut BoundaryContext<'_>,
    cause: CauseRef,
    parent: Option<EventSeq>,
    source: ObjectId,
) -> Result<Vec<CommittedEvent>, EngineFault> {
    let query = context.queries.query(transaction.state());
    let player = query
        .live_static_restrictions()?
        .iter()
        .find(|restriction| {
            restriction.source == source
                && matches!(
                    restriction.restriction,
                    StaticRestriction::RevealFirstDraw { optional: true, .. }
                )
        })
        .and_then(|restriction| restriction.you(query))
        .ok_or(EngineFault::AbilityDefinition)?;
    let card = super::turn_history::last_drawn_this_turn(query, player)
        .ok_or(EngineFault::InvalidInFlightCursor)?;
    let found = revealers(query, player, card, vec![source])?;
    show(transaction, context, cause, parent, player, card, found)
}

/// Show the card to every player. It stays shown while a linked ability that
/// saw it waits or is on the stack (CR 701.20a).
fn show(
    transaction: &mut EventTransaction<'_>,
    context: &mut BoundaryContext<'_>,
    mut cause: CauseRef,
    mut parent: Option<EventSeq>,
    player: PlayerId,
    card: ObjectId,
    found: Vec<Revealer>,
) -> Result<Vec<CommittedEvent>, EngineFault> {
    let mut events = Vec::new();
    for revealer in found {
        // With no ability that saw the card, the duration is over at once.
        let mut durations: Vec<_> = revealer.seen.iter().map(|ability| ability.id).collect();
        if durations.is_empty() {
            durations.push(revealer.linked);
        }
        let mut sequence = None;
        for ability in durations {
            let query = context.queries.query(transaction.state());
            let viewers = query
                .active_game()
                .players
                .keys()
                .copied()
                .collect::<Vec<_>>();
            let spec = super::knowledge::ObjectKnowledgeSpec {
                facts: KnowledgeMask::ALL,
                duration: Duration::MiracleReveal {
                    source: ObjectReference::Live(card),
                    ability,
                },
            };
            let mut reveals = super::knowledge::objects_mutations_with(
                query,
                &RulesSource::Object(ObjectReference::Live(revealer.source)),
                &viewers,
                &[card],
                &spec,
            )?;
            for event in &mut reveals {
                super::knowledge::record_observation(event, player, CardObservation::Revealed);
            }
            let mut staged = stage_boundary_events(transaction, context, cause, parent, reveals)?;
            if let Some(last) = staged.last() {
                cause = CauseRef::Event(last.sequence);
                parent = Some(last.sequence);
                sequence = Some(last.sequence);
            }
            events.append(&mut staged);
        }
        let caused_by = sequence
            .or(parent)
            .ok_or(EngineFault::EmptyEventTransaction)?;
        for ability in revealer.seen {
            // The card that the reveal shows while this ability is pending.
            let captured = vec![TypedValue::Object(ObjectReference::Live(card))];
            context.observed_triggers.push(ObservedTrigger {
                address: transaction.state().active_flow_address(),
                ability,
                source: ObjectReference::Live(revealer.source),
                controller: player,
                caused_by,
                captured,
            });
        }
    }
    Ok(events)
}
