//! Primitive evidence for the compact rules history. The production recorder
//! and history reconstruction share this reducer; neither reads a fact summary
//! from an event. Input adapters own event-time characteristics and disclosure.

#![forbid(clippy::wildcard_enum_match_arm)]
use vizier_core::PlayerId;

use super::{
    FlowId, GameInt, HistoryFact, HistoryFactKind, HistoryRecipient, HistorySpan, ObjectReference,
    RulesHistory, TurnId,
};

/// One observed event in its rules flow and turn. References must identify
/// exact incarnations in the adapter's namespace, not physical successors.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryObservation<R = ObjectReference, T = TurnId, F = FlowId> {
    pub flow: F,
    pub turn: T,
    pub kind: HistoryObservationKind<R, T>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HistoryObservationKind<R = ObjectReference, T = TurnId> {
    /// A newly chosen target controlled by the targeting stack object’s controller.
    FriendlyTargeted { object: R },
    /// A battlefield entry or an actual change of effective controller.
    PermanentAcquired { permanent: R, controller: PlayerId },
    /// Completed discard into the graveyard, naming the new incarnation.
    CardDiscarded { player: PlayerId, card: R },
    /// Event-time characteristics identify a departing nonland permanent.
    NonlandPermanentLeft,
    /// A completed casting announcement paid the spell's warp cost.
    SpellWarped,
    /// Actual positive damage after prevention, with object types at the event.
    /// `source` is named only when it was a permanent.
    Damage {
        source: Option<R>,
        source_types: u8,
        recipient_types: u8,
        recipient: HistoryRecipient<R>,
        amount: GameInt,
    },
    /// A creature moved from the battlefield to a graveyard. Its first card
    /// arrivals are public and tied to this specific occurrence.
    CreatureDied { snapshot: R, arrivals: Vec<R> },
    /// Public departure control, retained without disclosing the destination.
    PermanentLeft { controller: PlayerId },
    /// An actual life increase after replacement effects.
    LifeGained { player: PlayerId },
    /// A nonland permanent entered under this controller.
    NonlandPermanentEntered { controller: PlayerId },
    /// Completed draws, in occurrence order. An observer may know a draw
    /// without knowing its card. The reducer derives the turn ordinals.
    CardsDrawn {
        player: PlayerId,
        cards: Vec<Option<R>>,
    },
    /// A permanent tapped to pay for an activated ability of `source`.
    AbilityCostTapped { permanent: Option<R>, source: R },
    /// A new turn began; `HistoryObservation::turn` names that new turn.
    TurnBegan { ending: T, player: PlayerId },
    /// This exact incarnation left its zone. A permitted snapshot can retain
    /// references under the shared policy; the successor gets no old facts.
    Departed { old: R, snapshot: R },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HistoryObservationError {
    NonpositiveDamage,
    DrawOrdinalExhausted,
    UnchangedTurn,
    UnchangedIncarnation,
}

impl<R: Clone + Eq, T: Clone + Eq, F: Clone + Eq> RulesHistory<R, T, F> {
    /// Folds one primitive observation through the same policy as state
    /// recording. This is not stream admission: adapters must check scope,
    /// continuity, visibility and family coverage before claiming completeness.
    ///
    /// # Errors
    /// Rejects invalid primitive evidence and draw-ordinal overflow without
    /// changing the history.
    pub fn observe(
        &mut self,
        observation: &HistoryObservation<R, T, F>,
    ) -> Result<(), HistoryObservationError> {
        let kind = match &observation.kind {
            HistoryObservationKind::FriendlyTargeted { object } => {
                HistoryFactKind::FriendlyTargeted {
                    object: object.clone(),
                }
            }
            HistoryObservationKind::PermanentAcquired {
                permanent,
                controller,
            } => HistoryFactKind::PermanentAcquired {
                permanent: permanent.clone(),
                controller: *controller,
            },
            HistoryObservationKind::NonlandPermanentLeft => HistoryFactKind::NonlandPermanentLeft,
            HistoryObservationKind::SpellWarped => HistoryFactKind::SpellWarped,
            HistoryObservationKind::Damage {
                source,
                source_types,
                recipient_types,
                recipient,
                amount,
            } => {
                if *amount <= GameInt::ZERO {
                    return Err(HistoryObservationError::NonpositiveDamage);
                }
                self.record(observation.fact(HistoryFactKind::Damage {
                    source: source.clone(),
                    source_types: *source_types,
                    recipient_types: *recipient_types,
                    recipient: recipient.clone(),
                    amount: *amount,
                }));
                if let Some(source) = source {
                    self.record(observation.fact(HistoryFactKind::DamagedThisGame {
                        source: source.clone(),
                        recipient: recipient.clone(),
                    }));
                }
                return Ok(());
            }
            HistoryObservationKind::CardDiscarded { player, card } => HistoryFactKind::Discarded {
                player: *player,
                card: card.clone(),
            },
            HistoryObservationKind::CreatureDied { snapshot, arrivals } => HistoryFactKind::Died {
                creature: snapshot.clone(),
                arrivals: arrivals.clone(),
            },
            HistoryObservationKind::LifeGained { player } => {
                HistoryFactKind::LifeGained { player: *player }
            }
            HistoryObservationKind::PermanentLeft { controller } => {
                HistoryFactKind::PermanentLeft {
                    controller: *controller,
                }
            }
            HistoryObservationKind::NonlandPermanentEntered { controller } => {
                HistoryFactKind::NonlandPermanentEntered {
                    controller: *controller,
                }
            }
            HistoryObservationKind::CardsDrawn { player, cards } => {
                let drawn = self.facts.iter().filter(|fact| {
                    fact.flow == observation.flow && fact.turn == observation.turn
                        && fact.span == HistorySpan::Turn
                        && matches!(fact.kind, HistoryFactKind::Drew { player: drew, .. } if drew == *player)
                }).count();
                let drawn = u32::try_from(drawn)
                    .map_err(|_| HistoryObservationError::DrawOrdinalExhausted)?;
                let through = u32::try_from(cards.len())
                    .ok()
                    .and_then(|count| drawn.checked_add(count))
                    .ok_or(HistoryObservationError::DrawOrdinalExhausted)?;
                for (previous, card) in (drawn..through).zip(cards) {
                    self.record(observation.fact(HistoryFactKind::Drew {
                        player: *player,
                        card: card.clone(),
                        ordinal: previous + 1,
                    }));
                }
                return Ok(());
            }
            HistoryObservationKind::AbilityCostTapped { permanent, source } => {
                HistoryFactKind::TappedForAbility {
                    permanent: permanent.clone(),
                    source: source.clone(),
                }
            }
            HistoryObservationKind::TurnBegan { ending, player } => {
                if *ending == observation.turn {
                    return Err(HistoryObservationError::UnchangedTurn);
                }
                *self = self.at_turn(&observation.flow, &observation.turn);
                self.record(HistoryFact {
                    flow: observation.flow.clone(),
                    turn: ending.clone(),
                    span: HistorySpan::Game,
                    kind: HistoryFactKind::TurnEnded { player: *player },
                });
                return Ok(());
            }
            HistoryObservationKind::Departed { old, snapshot } => {
                if old == snapshot {
                    return Err(HistoryObservationError::UnchangedIncarnation);
                }
                self.follow_departure(old, snapshot);
                return Ok(());
            }
        };
        self.record(observation.fact(kind));
        Ok(())
    }
}

impl<R, T: Clone, F: Clone> HistoryObservation<R, T, F> {
    fn fact(&self, kind: HistoryFactKind<R>) -> HistoryFact<R, T, F> {
        HistoryFact {
            flow: self.flow.clone(),
            turn: self.turn.clone(),
            span: kind.family().span(),
            kind,
        }
    }
}

impl<R, T, F> HistoryObservation<R, T, F> {
    /// Maps primitive evidence without deriving it from exported summaries.
    /// The adapter must establish permission and exact-incarnation continuity.
    ///
    /// # Errors
    /// Returns the first unavailable reference, turn or flow binding.
    pub fn try_map<R2, T2, F2, E>(
        &self,
        mut reference: impl FnMut(&R) -> Result<R2, E>,
        mut turn: impl FnMut(&T) -> Result<T2, E>,
        flow: impl FnOnce(&F) -> Result<F2, E>,
    ) -> Result<HistoryObservation<R2, T2, F2>, E> {
        let kind = match &self.kind {
            HistoryObservationKind::FriendlyTargeted { object } => {
                HistoryObservationKind::FriendlyTargeted {
                    object: reference(object)?,
                }
            }
            HistoryObservationKind::PermanentAcquired {
                permanent,
                controller,
            } => HistoryObservationKind::PermanentAcquired {
                permanent: reference(permanent)?,
                controller: *controller,
            },
            HistoryObservationKind::NonlandPermanentLeft => {
                HistoryObservationKind::NonlandPermanentLeft
            }
            HistoryObservationKind::SpellWarped => HistoryObservationKind::SpellWarped,
            HistoryObservationKind::Damage {
                source,
                source_types,
                recipient_types,
                recipient,
                amount,
            } => HistoryObservationKind::Damage {
                source: source.as_ref().map(&mut reference).transpose()?,
                source_types: *source_types,
                recipient_types: *recipient_types,
                recipient: match recipient {
                    HistoryRecipient::Player(player) => HistoryRecipient::Player(*player),
                    HistoryRecipient::Object(object) => {
                        HistoryRecipient::Object(reference(object)?)
                    }
                },
                amount: *amount,
            },
            HistoryObservationKind::CardDiscarded { player, card } => {
                HistoryObservationKind::CardDiscarded {
                    player: *player,
                    card: reference(card)?,
                }
            }
            HistoryObservationKind::CreatureDied { snapshot, arrivals } => {
                HistoryObservationKind::CreatureDied {
                    snapshot: reference(snapshot)?,
                    arrivals: arrivals
                        .iter()
                        .map(&mut reference)
                        .collect::<Result<_, _>>()?,
                }
            }
            HistoryObservationKind::LifeGained { player } => {
                HistoryObservationKind::LifeGained { player: *player }
            }
            HistoryObservationKind::PermanentLeft { controller } => {
                HistoryObservationKind::PermanentLeft {
                    controller: *controller,
                }
            }
            HistoryObservationKind::NonlandPermanentEntered { controller } => {
                HistoryObservationKind::NonlandPermanentEntered {
                    controller: *controller,
                }
            }
            HistoryObservationKind::CardsDrawn { player, cards } => {
                HistoryObservationKind::CardsDrawn {
                    player: *player,
                    cards: cards
                        .iter()
                        .map(|card| card.as_ref().map(&mut reference).transpose())
                        .collect::<Result<_, _>>()?,
                }
            }
            HistoryObservationKind::AbilityCostTapped { permanent, source } => {
                HistoryObservationKind::AbilityCostTapped {
                    permanent: permanent.as_ref().map(&mut reference).transpose()?,
                    source: reference(source)?,
                }
            }
            HistoryObservationKind::TurnBegan { ending, player } => {
                HistoryObservationKind::TurnBegan {
                    ending: turn(ending)?,
                    player: *player,
                }
            }
            HistoryObservationKind::Departed { old, snapshot } => {
                HistoryObservationKind::Departed {
                    old: reference(old)?,
                    snapshot: reference(snapshot)?,
                }
            }
        };
        Ok(HistoryObservation {
            flow: flow(&self.flow)?,
            turn: turn(&self.turn)?,
            kind,
        })
    }
}

#[cfg(test)]
#[path = "history_observation_tests.rs"]
mod tests;
