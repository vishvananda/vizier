//! "No more than N creatures can attack this defender each combat", and the
//! same limit on all attackers or all blockers (rules 508.1c, 508.1d, 509.1b
//! and 509.1c). One battlefield pass finds the caps of a declaration. A
//! creature that is put onto the battlefield attacking or blocking is not
//! limited (rules 508.4c and 509.4c).

#![forbid(clippy::wildcard_enum_match_arm)]

use std::collections::BTreeMap;

use vizier_content_magic::StaticRestriction;
use vizier_core::{ObjectId, PlayerId};
use vizier_rules::ProhibitedAct;

use super::MagicEngine;
use crate::state::{DefenderRef, ObjectReference, ZoneKind};

/// The attackers that a cap can limit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Capped {
    /// Every attacker.
    Any,
    Player(PlayerId),
    Permanent(ObjectId),
}

impl Capped {
    pub(super) fn of(defender: &DefenderRef) -> Option<Self> {
        match defender {
            DefenderRef::Player(player) => Some(Self::Player(*player)),
            DefenderRef::Planeswalker(ObjectReference::Live(object))
            | DefenderRef::Battle(ObjectReference::Live(object)) => Some(Self::Permanent(*object)),
            DefenderRef::Planeswalker(ObjectReference::LastKnown(_))
            | DefenderRef::Battle(ObjectReference::LastKnown(_)) => None,
        }
    }
}

/// The most attackers of each capped defender and the most blockers. Of
/// several caps on one of them, the smallest one holds.
#[derive(Debug, Default)]
pub(super) struct Caps {
    pub(super) attackers: BTreeMap<Capped, usize>,
    pub(super) blockers: Option<usize>,
    /// The requirements to attack with at least one creature: the player
    /// who states it, and whether that player must be attacked.
    pub(super) demands: Vec<(PlayerId, bool)>,
}

/// One way for one creature to attack, as the maximum sees it.
#[derive(Debug, Clone, Copy)]
pub(super) struct Choice {
    /// The capped place that it fills.
    pub(super) place: Capped,
    /// The requirements of the creature that it obeys.
    pub(super) gain: usize,
    /// The demands of players that it meets, one bit for each.
    pub(super) meets: u32,
}

impl Caps {
    /// `None` when the rules of a permanent cannot be read. The work is one
    /// restriction list for each permanent.
    pub(super) fn read(engine: &MagicEngine) -> Option<Self> {
        let mut caps = Self::default();
        // A face-up plane or scheme states its caps from the command zone
        // (rules 901.7 and 904.8).
        let battlefield = engine.objects_in(engine.location(ZoneKind::Battlefield, None));
        let face_up = super::triggers::step_sources::face_up_cards(engine.rules_query());
        for object in battlefield.iter().copied().chain(face_up) {
            for restriction in engine.static_restrictions(object)? {
                let StaticRestriction::Prohibition { act, .. } = restriction else {
                    continue;
                };
                let (defender, limit) = match act {
                    ProhibitedAct::AttackedAtMost(cap) => {
                        let defender = if cap.itself {
                            Capped::Permanent(object)
                        } else {
                            Capped::Player(engine.controller(object)?)
                        };
                        (defender, usize::from(cap.limit))
                    }
                    ProhibitedAct::DeclaredAtMost(cap) => {
                        let limit = usize::from(cap.limit);
                        if cap.blocking {
                            caps.blockers =
                                Some(caps.blockers.map_or(limit, |found| found.min(limit)));
                            continue;
                        }
                        (Capped::Any, limit)
                    }
                    ProhibitedAct::DemandsAttack { of_controller } => {
                        let controller = engine.controller(object)?;
                        caps.demands.push((controller, of_controller));
                        continue;
                    }
                    ProhibitedAct::BlockAffected
                    | ProhibitedAct::CastSpell(_)
                    | ProhibitedAct::GainLife(_)
                    | ProhibitedAct::LoseLife(_)
                    | ProhibitedAct::ChangeLife(_)
                    | ProhibitedAct::LoseGame(_)
                    | ProhibitedAct::WinGame(_)
                    | ProhibitedAct::Block
                    | ProhibitedAct::CastSpellOutsideSorceryTiming(_)
                    | ProhibitedAct::CastSpellOutsideOwnTurn(_)
                    | ProhibitedAct::Activate(..)
                    | ProhibitedAct::PlayLand(_)
                    | ProhibitedAct::Crew
                    | ProhibitedAct::BlockByAffected
                    | ProhibitedAct::DragsAttackers
                    | ProhibitedAct::AttackNeedsCompanion
                    | ProhibitedAct::BlockNeedsCompanion
                    | ProhibitedAct::UntapStep
                    | ProhibitedAct::EntersUntapped
                    | ProhibitedAct::EntersUntappedUnderOpponent
                    | ProhibitedAct::EntersUntappedUnderController
                    | ProhibitedAct::EntersTapped
                    | ProhibitedAct::EntersTappedUnderOpponent
                    | ProhibitedAct::EntersTappedUnderController
                    | ProhibitedAct::EntersUncastExiled
                    | ProhibitedAct::CountsAsNamed
                    | ProhibitedAct::CounterSpell(_)
                    | ProhibitedAct::LiftActivationLimit(..)
                    | ProhibitedAct::CastAnotherSpell(_)
                    | ProhibitedAct::Live(..)
                    | ProhibitedAct::Tax(..)
                    | ProhibitedAct::LegendRule
                    | ProhibitedAct::DamageRemoval
                    | ProhibitedAct::IgnoredHexproof
                    | ProhibitedAct::EvasionOfRecipient(_)
                    | ProhibitedAct::EvasionAgainstRecipient(_)
                    | ProhibitedAct::UntapInOtherSteps
                    | ProhibitedAct::RequireBlockBy { .. }
                    | ProhibitedAct::ByPlayer(_)
                    | ProhibitedAct::BeTargeted(_)
                    | ProhibitedAct::Change(_)
                    | ProhibitedAct::RequireTwoBlockers
                    | ProhibitedAct::ReplaceCount
                    | ProhibitedAct::MayExert
                    | ProhibitedAct::SpendAsAny(..)
                    | ProhibitedAct::TargetedInGraveyards
                    | ProhibitedAct::KeptFromColoredSpells { .. }
                    | ProhibitedAct::DamageUnpreventable { .. }
                    | ProhibitedAct::ReceiveCounters(_)
                    | ProhibitedAct::KeepsCounters(_)
                    | ProhibitedAct::GetCounters(_)
                    | ProhibitedAct::GetPoisonCounters(_)
                    | ProhibitedAct::Draw(_)
                    | ProhibitedAct::SearchLibraries(_)
                    | ProhibitedAct::MadeToSacrifice(_)
                    | ProhibitedAct::MadeToDiscard(_)
                    | ProhibitedAct::PayLifeForSpell(_)
                    | ProhibitedAct::PayLifeForAbility(_)
                    | ProhibitedAct::PayLifeForNonManaAbility(_)
                    | ProhibitedAct::SacrificeForSpell(_)
                    | ProhibitedAct::SacrificeForAbility(_)
                    | ProhibitedAct::HaveKeyword(_)
                    | ProhibitedAct::AttachOnlyTo
                    | ProhibitedAct::EnterBattlefieldFrom(_)
                    | ProhibitedAct::PaysWithToughness(_) => continue,
                };
                caps.attackers
                    .entry(defender)
                    .and_modify(|smallest| *smallest = (*smallest).min(limit))
                    .or_insert(limit);
            }
        }
        Some(caps)
    }

    /// Whether a declaration with these defenders keeps every attack cap.
    pub(super) fn admit<'a>(&self, defenders: impl Iterator<Item = &'a DefenderRef>) -> bool {
        let mut used = BTreeMap::<Capped, usize>::new();
        for defender in defenders {
            for key in [Some(Capped::Any), Capped::of(defender)]
                .into_iter()
                .flatten()
            {
                let Some(&limit) = self.attackers.get(&key) else {
                    continue;
                };
                let used = used.entry(key).or_default();
                *used += 1;
                if *used > limit {
                    return false;
                }
            }
        }
        true
    }

    /// The most requirements that one declaration can obey. Each creature
    /// lists its ways to attack for free; not attacking obeys nothing, and
    /// `weights` counts the players' requirements of each bit. The work is
    /// the creatures, times their ways, times the ways to fill the capped
    /// places and to meet the demands.
    pub(super) fn most_obeyed<'a>(
        &self,
        creatures: impl IntoIterator<Item = &'a Vec<Choice>>,
        weights: &[usize],
    ) -> usize {
        let keys = self.attackers.keys().copied().collect::<Vec<_>>();
        let mut best = BTreeMap::from([((vec![0_usize; keys.len()], 0_u32), 0_usize)]);
        for choices in creatures {
            let mut next = best.clone();
            for ((used, met), obeyed) in &best {
                'choices: for choice in choices {
                    let mut used = used.clone();
                    for key in [Capped::Any, choice.place] {
                        let Ok(place) = keys.binary_search(&key) else {
                            continue;
                        };
                        if used[place] >= self.attackers[&key] {
                            continue 'choices;
                        }
                        used[place] += 1;
                    }
                    let total = obeyed + choice.gain;
                    next.entry((used, met | choice.meets))
                        .and_modify(|found| *found = (*found).max(total))
                        .or_insert(total);
                }
            }
            best = next;
        }
        best.into_iter()
            .map(|((_, met), obeyed)| obeyed + met_weight(met, weights))
            .max()
            .unwrap_or(0)
    }
}

/// The requirements of players that the met demands obey.
pub(super) fn met_weight(met: u32, weights: &[usize]) -> usize {
    weights
        .iter()
        .enumerate()
        .filter(|(bit, _)| met & (1 << bit) != 0)
        .map(|(_, weight)| weight)
        .sum()
}
