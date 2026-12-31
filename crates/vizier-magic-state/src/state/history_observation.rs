//! Primitive evidence for the compact rules history. The production recorder
//! and history reconstruction share this reducer; neither reads a fact summary
//! from an event. Input adapters own event-time characteristics and disclosure.

#![forbid(clippy::wildcard_enum_match_arm)]
use std::sync::Arc;
use vizier_core::PlayerId;
use vizier_rules::PairAct;

use super::{
    FlowId, GameInt, HistoryFact, HistoryFactKind, HistoryMove, HistoryRecipient, HistorySpan,
    ObjectReference, PlayerTally, RulesHistory, TurnId,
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
    /// Something happened to this object.
    Happened {
        object: R,
        happening: super::Happening,
    },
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
    /// One public end of a move, with its characteristics at that moment.
    Moved {
        object: Option<R>,
        change: Arc<HistoryMove>,
    },
    /// One object acted on another, with what each was at that moment.
    Paired {
        act: PairAct,
        actor: R,
        object: R,
        actor_face: Arc<HistoryMove>,
        object_face: Arc<HistoryMove>,
    },
    /// Public departure control, retained without disclosing the destination.
    PermanentLeft { controller: PlayerId },
    /// An actual life increase after replacement effects.
    LifeGained { player: PlayerId, amount: GameInt },
    /// One public act of a player, with no object identity.
    Tallied {
        player: PlayerId,
        tally: PlayerTally,
        amount: GameInt,
    },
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
    /// A combat ended (rule 511.3). The facts of that combat go.
    CombatEnded,
    /// This exact incarnation left its zone. A permitted snapshot can retain
    /// references under the shared policy; the successor gets no old facts.
    Departed { old: R, snapshot: R },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HistoryObservationError {
    NonpositiveDamage,
    NonpositiveLifeGain,
    NonpositiveTally,
    DrawOrdinalExhausted,
    TallyExhausted,
    DamageSourcesExhausted,
    UnchangedTurn,
    UnchangedIncarnation,
}

/// The facts that a batch of observations adds to the end of a history.
pub type AppendedFacts<R, T, F> = Vec<HistoryFact<R, T, F>>;

impl<R: Clone + Eq, T: Clone + Eq, F: Clone + Eq> RulesHistory<R, T, F> {
    /// Computes append-only facts for `observations` against `self` without
    /// cloning `self.facts`. Returns `Ok(Some(added))` when every observation
    /// only appends facts (possibly empty after deduplication), or `Ok(None)`
    /// when any observation prunes or replaces existing facts (such as
    /// `TurnBegan` or a total of the game) or reads them (a damage).
    ///
    /// # Errors
    /// Rejects the same invalid primitive evidence and draw-ordinal overflow as
    /// [`Self::observe`].
    pub fn plan_append(
        &self,
        observations: &[HistoryObservation<R, T, F>],
    ) -> Result<Option<AppendedFacts<R, T, F>>, HistoryObservationError> {
        if observations
            .iter()
            .any(|observation| match &observation.kind {
                HistoryObservationKind::TurnBegan { .. }
                | HistoryObservationKind::CombatEnded
                | HistoryObservationKind::Departed { .. } => true,
                // A new total of the game replaces the one before it.
                HistoryObservationKind::Tallied { tally, .. } => tally.is_game_total(),
                // The source of a damage gets its place from the facts before it.
                HistoryObservationKind::Moved { change, .. } => change.damage.is_some(),
                // A new sum of excess damage replaces the one before it.
                HistoryObservationKind::Happened { happening, .. } => {
                    matches!(happening, super::Happening::ExcessDamaged(_))
                }
                HistoryObservationKind::FriendlyTargeted { .. }
                | HistoryObservationKind::PermanentAcquired { .. }
                | HistoryObservationKind::CardDiscarded { .. }
                | HistoryObservationKind::NonlandPermanentLeft
                | HistoryObservationKind::SpellWarped
                | HistoryObservationKind::Damage { .. }
                | HistoryObservationKind::CreatureDied { .. }
                | HistoryObservationKind::Paired { .. }
                | HistoryObservationKind::PermanentLeft { .. }
                | HistoryObservationKind::LifeGained { .. }
                | HistoryObservationKind::NonlandPermanentEntered { .. }
                | HistoryObservationKind::CardsDrawn { .. }
                | HistoryObservationKind::AbilityCostTapped { .. } => false,
            })
        {
            return Ok(None);
        }
        let mut added = Vec::with_capacity(observations.len());
        let push_fact = |added: &mut Vec<HistoryFact<R, T, F>>, fact: HistoryFact<R, T, F>| {
            if fact.can_repeat() {
                let repeated = |kept: &HistoryFact<R, T, F>| fact.repeats(kept);
                if self.facts.iter().any(repeated) || added.iter().any(repeated) {
                    return;
                }
            }
            added.push(fact);
        };
        for observation in observations {
            let kind = match &observation.kind {
                HistoryObservationKind::FriendlyTargeted { object } => {
                    HistoryFactKind::FriendlyTargeted {
                        object: object.clone(),
                    }
                }
                HistoryObservationKind::Happened { object, happening } => {
                    HistoryFactKind::Happened {
                        object: object.clone(),
                        happening: *happening,
                    }
                }
                HistoryObservationKind::PermanentAcquired {
                    permanent,
                    controller,
                } => HistoryFactKind::PermanentAcquired {
                    permanent: permanent.clone(),
                    controller: *controller,
                },
                HistoryObservationKind::NonlandPermanentLeft => {
                    HistoryFactKind::NonlandPermanentLeft
                }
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
                    push_fact(
                        &mut added,
                        observation.fact(HistoryFactKind::Damage {
                            source: source.clone(),
                            source_types: *source_types,
                            recipient_types: *recipient_types,
                            recipient: recipient.clone(),
                            amount: *amount,
                        }),
                    );
                    if let Some(source) = source {
                        push_fact(
                            &mut added,
                            observation.fact(HistoryFactKind::DamagedThisGame {
                                source: source.clone(),
                                recipient: recipient.clone(),
                            }),
                        );
                    }
                    continue;
                }
                HistoryObservationKind::CardDiscarded { player, card } => {
                    HistoryFactKind::Discarded {
                        player: *player,
                        card: card.clone(),
                    }
                }
                HistoryObservationKind::CreatureDied { snapshot, arrivals } => {
                    HistoryFactKind::Died {
                        creature: snapshot.clone(),
                        arrivals: arrivals.clone(),
                    }
                }
                HistoryObservationKind::LifeGained { player, amount } => {
                    if *amount <= GameInt::ZERO {
                        return Err(HistoryObservationError::NonpositiveLifeGain);
                    }
                    HistoryFactKind::LifeGained {
                        player: *player,
                        amount: *amount,
                    }
                }
                HistoryObservationKind::Tallied {
                    player,
                    tally,
                    amount,
                } => {
                    if *amount <= GameInt::ZERO {
                        return Err(HistoryObservationError::NonpositiveTally);
                    }
                    HistoryFactKind::Tallied {
                        player: *player,
                        tally: *tally,
                        amount: *amount,
                    }
                }
                HistoryObservationKind::Moved { object, change } => HistoryFactKind::Moved {
                    object: object.clone(),
                    change: change.clone(),
                },
                HistoryObservationKind::Paired {
                    act,
                    actor,
                    object,
                    actor_face,
                    object_face,
                } => HistoryFactKind::Paired {
                    act: *act,
                    actor: actor.clone(),
                    object: object.clone(),
                    actor_face: actor_face.clone(),
                    object_face: object_face.clone(),
                },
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
                    let is_draw = |fact: &HistoryFact<R, T, F>| {
                        fact.flow == observation.flow
                            && fact.turn == observation.turn
                            && fact.span == HistorySpan::Turn
                            && matches!(fact.kind, HistoryFactKind::Drew { player: drew, .. } if drew == *player)
                    };
                    let drawn = self.facts.iter().filter(|fact| is_draw(fact)).count()
                        + added.iter().filter(|fact| is_draw(fact)).count();
                    let drawn = u32::try_from(drawn)
                        .map_err(|_| HistoryObservationError::DrawOrdinalExhausted)?;
                    let through = u32::try_from(cards.len())
                        .ok()
                        .and_then(|count| drawn.checked_add(count))
                        .ok_or(HistoryObservationError::DrawOrdinalExhausted)?;
                    for (previous, card) in (drawn..through).zip(cards) {
                        push_fact(
                            &mut added,
                            observation.fact(HistoryFactKind::Drew {
                                player: *player,
                                card: card.clone(),
                                ordinal: previous + 1,
                            }),
                        );
                    }
                    continue;
                }
                HistoryObservationKind::AbilityCostTapped { permanent, source } => {
                    HistoryFactKind::TappedForAbility {
                        permanent: permanent.clone(),
                        source: source.clone(),
                    }
                }
                HistoryObservationKind::TurnBegan { .. }
                | HistoryObservationKind::CombatEnded
                | HistoryObservationKind::Departed { .. } => unreachable!("filtered above"),
            };
            push_fact(&mut added, observation.fact(kind));
        }
        Ok(Some(added))
    }

    /// Applies `observations` directly to `self` in place without allocating
    /// an intermediate `RulesHistoryAppended` vector. Returns `Ok(true)` iff
    /// `self` changed (matching when `plan_append` or `RulesHistoryChanged`
    /// would emit an event).
    ///
    /// # Errors
    /// Rejects the same invalid primitive evidence and draw-ordinal overflow as
    /// [`Self::observe`].
    pub fn observe_batch_in_place(
        &mut self,
        observations: &[HistoryObservation<R, T, F>],
    ) -> Result<bool, HistoryObservationError> {
        if observations.is_empty() {
            return Ok(false);
        }
        let append_only = !observations
            .iter()
            .any(|observation| match &observation.kind {
                HistoryObservationKind::TurnBegan { .. }
                | HistoryObservationKind::CombatEnded
                | HistoryObservationKind::Departed { .. } => true,
                HistoryObservationKind::Tallied { tally, .. } => tally.is_game_total(),
                HistoryObservationKind::Moved { change, .. } => change.damage.is_some(),
                HistoryObservationKind::Happened { happening, .. } => {
                    matches!(happening, super::Happening::ExcessDamaged(_))
                }
                HistoryObservationKind::FriendlyTargeted { .. }
                | HistoryObservationKind::PermanentAcquired { .. }
                | HistoryObservationKind::CardDiscarded { .. }
                | HistoryObservationKind::NonlandPermanentLeft
                | HistoryObservationKind::SpellWarped
                | HistoryObservationKind::Damage { .. }
                | HistoryObservationKind::CreatureDied { .. }
                | HistoryObservationKind::Paired { .. }
                | HistoryObservationKind::PermanentLeft { .. }
                | HistoryObservationKind::LifeGained { .. }
                | HistoryObservationKind::NonlandPermanentEntered { .. }
                | HistoryObservationKind::CardsDrawn { .. }
                | HistoryObservationKind::AbilityCostTapped { .. } => false,
            });
        if append_only {
            let before_len = self.facts.len();
            for observation in observations {
                self.observe(observation)?;
            }
            Ok(self.facts.len() != before_len)
        } else {
            let before = self.clone();
            for observation in observations {
                self.observe(observation)?;
            }
            Ok(!self.facts.shares_storage(&before.facts) && *self != before)
        }
    }

    /// The place of `source` among the sources of damage of this turn: its
    /// earlier place, or the next one. One pass over the facts of the turn.
    fn damage_source(
        &self,
        observation: &HistoryObservation<R, T, F>,
        source: Option<&R>,
    ) -> Result<u32, HistoryObservationError> {
        let mut last = 0;
        for fact in self.facts.iter() {
            if fact.flow == observation.flow
                && fact.turn == observation.turn
                && let HistoryFactKind::Moved { object, change } = &fact.kind
                && let Some(damage) = change.damage
            {
                if object.as_ref() == source {
                    return Ok(damage.source);
                }
                last = last.max(damage.source);
            }
        }
        last.checked_add(1)
            .ok_or(HistoryObservationError::DamageSourcesExhausted)
    }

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
            HistoryObservationKind::Happened { object, happening } => HistoryFactKind::Happened {
                object: object.clone(),
                happening: *happening,
            },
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
            HistoryObservationKind::LifeGained { player, amount } => {
                if *amount <= GameInt::ZERO {
                    return Err(HistoryObservationError::NonpositiveLifeGain);
                }
                HistoryFactKind::LifeGained {
                    player: *player,
                    amount: *amount,
                }
            }
            HistoryObservationKind::Tallied {
                player,
                tally,
                amount,
            } => {
                if *amount <= GameInt::ZERO {
                    return Err(HistoryObservationError::NonpositiveTally);
                }
                // A total of the game is the one so far and this part.
                let so_far = self
                    .facts
                    .iter()
                    .filter(|fact| tally.is_game_total() && fact.flow == observation.flow)
                    .find_map(|fact| fact.kind.tally_amount(*player, *tally))
                    .unwrap_or(GameInt::ZERO);
                let amount = so_far
                    .get()
                    .checked_add(amount.get())
                    .ok_or(HistoryObservationError::TallyExhausted)?;
                HistoryFactKind::Tallied {
                    player: *player,
                    tally: *tally,
                    amount: GameInt::new(amount),
                }
            }
            HistoryObservationKind::Moved { object, change } => {
                let mut change = change.clone();
                if let Some(mut damage) = change.damage {
                    damage.source = self.damage_source(observation, object.as_ref())?;
                    Arc::make_mut(&mut change).damage = Some(damage);
                }
                HistoryFactKind::Moved {
                    object: object.clone(),
                    change,
                }
            }
            HistoryObservationKind::Paired {
                act,
                actor,
                object,
                actor_face,
                object_face,
            } => HistoryFactKind::Paired {
                act: *act,
                actor: actor.clone(),
                object: object.clone(),
                actor_face: actor_face.clone(),
                object_face: object_face.clone(),
            },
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
                // Rule 608.2i. A turn's facts end with it, so what the next
                // turn reads of this one stays as facts of the next turn.
                let lost = self.tallied_in_turn(&observation.flow, ending, PlayerTally::LifeLost);
                let drawn = self.tallied_in_turn(&observation.flow, ending, PlayerTally::CardDrawn);
                let damaged = self.damaged_since_their_turn(&observation.flow, ending, *player);
                let (attacked, earlier) = self.attacked_in_turn(&observation.flow, ending, *player);
                *self = self.at_turn(&observation.flow, &observation.turn);
                if attacked != 0 {
                    self.record(observation.fact(HistoryFactKind::Tallied {
                        player: *player,
                        tally: PlayerTally::AttackedInLastTurn,
                        amount: GameInt::new(attacked),
                    }));
                } else if earlier {
                    self.forget_attacks(&observation.flow, *player);
                }
                for player in damaged {
                    self.record(observation.fact(HistoryFactKind::Tallied {
                        player,
                        tally: PlayerTally::CombatDamagedSinceTheirTurn,
                        amount: GameInt::new(1),
                    }));
                }
                for (player, amount) in drawn {
                    self.record(observation.fact(HistoryFactKind::Tallied {
                        player,
                        tally: PlayerTally::DrewLastTurn,
                        amount,
                    }));
                }
                for (player, amount) in lost {
                    self.record(observation.fact(HistoryFactKind::Tallied {
                        player,
                        tally: PlayerTally::LifeLostLastTurn,
                        amount,
                    }));
                }
                self.record(HistoryFact {
                    flow: observation.flow.clone(),
                    turn: ending.clone(),
                    span: HistorySpan::Game,
                    kind: HistoryFactKind::TurnEnded { player: *player },
                });
                return Ok(());
            }
            HistoryObservationKind::CombatEnded => {
                self.forget_combat(&observation.flow);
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

impl<R: Clone, T: Clone + Eq, F: Clone + Eq> RulesHistory<R, T, F> {
    /// The player and the amount of each fact of `tally` in the turn
    /// `ending`. One pass over the facts.
    fn tallied_in_turn(
        &self,
        flow: &F,
        ending: &T,
        tally: PlayerTally,
    ) -> Vec<(PlayerId, GameInt)> {
        self.facts
            .iter()
            .filter_map(|fact| {
                if let HistoryFactKind::Tallied {
                    player,
                    tally: kept,
                    amount,
                } = &fact.kind
                    && *kept == tally
                    && fact.flow == *flow
                    && fact.turn == *ending
                {
                    Some((*player, *amount))
                } else {
                    None
                }
            })
            .collect()
    }

    /// Drops what happened in the combat of `flow` that ended. One pass over
    /// the facts, and no copy when no fact of a combat is there.
    fn forget_combat(&mut self, flow: &F) {
        let of_combat = |fact: &HistoryFact<R, T, F>| {
            fact.flow == *flow
                && matches!(
                    fact.kind,
                    HistoryFactKind::Paired {
                        act: PairAct::BlocksThisCombat | PairAct::AttacksThisCombat,
                        ..
                    }
                )
        };
        if self.facts.iter().any(of_combat) {
            self.facts.retain(|fact| !of_combat(fact));
        }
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
            HistoryObservationKind::Happened { object, happening } => {
                HistoryObservationKind::Happened {
                    object: reference(object)?,
                    happening: *happening,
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
            HistoryObservationKind::Tallied {
                player,
                tally,
                amount,
            } => HistoryObservationKind::Tallied {
                player: *player,
                tally: *tally,
                amount: *amount,
            },
            HistoryObservationKind::LifeGained { player, amount } => {
                HistoryObservationKind::LifeGained {
                    player: *player,
                    amount: *amount,
                }
            }
            HistoryObservationKind::Moved { object, change } => HistoryObservationKind::Moved {
                object: object.as_ref().map(&mut reference).transpose()?,
                change: change.clone(),
            },
            HistoryObservationKind::Paired {
                act,
                actor,
                object,
                actor_face,
                object_face,
            } => HistoryObservationKind::Paired {
                act: *act,
                actor: reference(actor)?,
                object: reference(object)?,
                actor_face: actor_face.clone(),
                object_face: object_face.clone(),
            },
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
            HistoryObservationKind::CombatEnded => HistoryObservationKind::CombatEnded,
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
