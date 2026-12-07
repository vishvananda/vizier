//! Reproduce prescribed chance with a normal Vizier RNG seed. The reference
//! trace supplies domains and natural outcomes, independent of Vizier verdicts.
use cantrip_engine::{Cause, CoinFlip, Event, Record, Step, ZoneKind as ReferenceZone, ZoneReason};
use cantrip_script::GameScript;
use vizier_core::DeterministicRng;
use vizier_magic::{
    MagicEngine,
    state::{MagicEventKind, ZoneKind},
};

use super::{ComplianceError, Result, SCENARIO_MATCH};

pub(super) struct ChanceFixture {
    seed: [u8; 32],
    draws: Option<Vec<Draw>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Draw {
    Roll(u64, u64),
    BlockPile(u64, u64),
    Region(ZoneKind, u64, u64),
}

impl Draw {
    fn coordinates(self) -> (u64, u64) {
        match self {
            Self::Roll(domain, result)
            | Self::BlockPile(domain, result)
            | Self::Region(_, domain, result) => (domain, result),
        }
    }
}

fn region_draws(group: &[Record], next: Option<&Record>) -> Option<Vec<Draw>> {
    let first = group.first()?;
    let next = next.filter(|next| next.cause == first.cause)?;
    let Event::ZoneChange {
        from, to, reason, ..
    } = next.event
    else {
        return None;
    };
    let zone = if from.is(ReferenceZone::Hand) && reason == ZoneReason::Discard {
        ZoneKind::Hand
    } else if from.is(ReferenceZone::Library) && to.is(ReferenceZone::Exile) {
        ZoneKind::Library
    } else {
        return None;
    };
    let Event::ChosenAtRandom { count, .. } = first.event else {
        return None;
    };
    let mut reference = (0..count).collect::<Vec<_>>();
    let mut vizier = reference.clone();
    let mut result = Vec::with_capacity(group.len());
    for row in group {
        let Event::ChosenAtRandom { count, index } = row.event else {
            return None;
        };
        let index = usize::try_from(index).ok()?;
        if reference.len() != usize::try_from(count).ok()? || index >= reference.len() {
            return None;
        }
        // Reference discards use a forward partial shuffle. Library exile
        // leaves survivors in order. Vizier swaps the last candidate into the
        // vacated slot in either region.
        let selected = if zone == ZoneKind::Hand {
            reference.swap(0, index);
            reference.remove(0)
        } else {
            reference.remove(index)
        };
        let index = vizier.iter().position(|candidate| *candidate == selected)?;
        vizier.swap_remove(index);
        result.push(Draw::Region(zone, u64::from(count), index as u64));
    }
    Some(result)
}

fn reference_draws(log: &[Record], replaces_blockers: bool) -> Result<Vec<Draw>> {
    let mut draws = Vec::new();
    let mut unmodeled_draw = false;
    let mut cursor = 0;
    while let Some(row) = log.get(cursor) {
        cursor += 1;
        let previous = draws.len();
        match row.event {
            Event::CoinFlipped { result, .. } => {
                let heads = matches!(result, CoinFlip::Won | CoinFlip::Heads | CoinFlip::WonHeads);
                draws.push(Draw::Roll(2, u64::from(heads)));
            }
            Event::DieRolled { sides, natural, .. } => draws.push(Draw::Roll(
                u64::from(sides),
                u64::from(natural.saturating_sub(1)),
            )),
            Event::ChosenAtRandom { count, index }
                if replaces_blockers
                    && row.step == Step::DeclareBlockers
                    && row.cause == Cause::Turn =>
            {
                draws.push(Draw::BlockPile(u64::from(count), u64::from(index)));
            }
            Event::ChosenAtRandom { .. } => {
                let start = cursor - 1;
                while log.get(cursor).is_some_and(|next| {
                    next.cause == row.cause && matches!(next.event, Event::ChosenAtRandom { .. })
                }) {
                    cursor += 1;
                }
                if let Some(group) = region_draws(&log[start..cursor], log.get(cursor)) {
                    draws.extend(group);
                } else {
                    unmodeled_draw = true;
                }
            }
            Event::Shuffled { .. } => unmodeled_draw = true,
            _ => {}
        }
        if unmodeled_draw && draws.len() > previous {
            return Err(ComplianceError::unsupported(
                "prescribed chance follows a separate random operation",
            ));
        }
    }
    Ok(draws)
}

impl ChanceFixture {
    pub(super) fn prepare(script: &GameScript) -> Result<Self> {
        if script.dice.is_empty() {
            return Ok(Self {
                seed: [1; 32],
                draws: None,
            });
        }
        let reference = cantrip_script::run::run(script).map_err(|error| {
            ComplianceError::unsupported(format!(
                "scripted chance has no native replay: {}",
                error.message
            ))
        })?;
        let replaces_blockers = script.decks.iter().flatten().any(|card| {
            cantrip_engine::card(&card.card)
                .is_some_and(|id| !cantrip_engine::cards().get(id).blockers_instead.is_empty())
        });
        let draws = reference_draws(&reference.game.log, replaces_blockers)?;
        if draws.len() > 10 {
            return Err(ComplianceError::unsupported(
                "prescribed chance has more than ten draws",
            ));
        }
        for attempt in 0..100_000_u64 {
            let mut seed = [1; 32];
            seed[..8].copy_from_slice(&attempt.to_le_bytes());
            let mut rng = DeterministicRng::new(SCENARIO_MATCH, seed, 0);
            if draws.iter().all(|draw| {
                let (domain, result) = draw.coordinates();
                rng.uniform_index(domain)
                    .is_ok_and(|draw| draw.result == result)
            }) {
                return Ok(Self {
                    seed,
                    draws: Some(draws),
                });
            }
        }
        Err(ComplianceError::unsupported(
            "no seed matched the prescribed chance within the search bound",
        ))
    }

    pub(super) const fn seed(&self) -> [u8; 32] {
        self.seed
    }

    pub(super) fn check(&self, engine: &MagicEngine) -> Result<()> {
        let Some(expected) = &self.draws else {
            return Ok(());
        };
        let instance = engine.state().active_instance();
        let expects_zone = |zone| {
            expected.iter().any(|draw| match draw {
                Draw::Region(expected, ..) => zone == *expected,
                Draw::BlockPile(..) => zone == ZoneKind::Battlefield,
                Draw::Roll(..) => false,
            })
        };
        let mut actual = Vec::new();
        for event in engine.batches().iter().flat_map(|batch| &batch.events) {
            match &event.kind {
                MagicEventKind::RandomOutcome(outcome) => {
                    actual.push(Draw::Roll(outcome.draw.domain, outcome.draw.result));
                }
                MagicEventKind::RegionRandomSelection(selection)
                    if selection.game == instance.id =>
                {
                    if let Some(region) = instance.regions.get(selection.region)
                        && expects_zone(region.kind)
                    {
                        actual.extend(selection.draws.iter().filter(|draw| draw.domain > 1).map(
                            |draw| match region.kind {
                                ZoneKind::Battlefield => Draw::BlockPile(draw.domain, draw.result),
                                zone => Draw::Region(zone, draw.domain, draw.result),
                            },
                        ));
                    }
                }
                _ => {}
            }
        }
        if &actual != expected {
            return Err(ComplianceError::invalid(format!(
                "expected prescribed chance {expected:?}, observed {actual:?}"
            )));
        }
        Ok(())
    }
}
