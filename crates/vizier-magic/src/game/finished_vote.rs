//! One trigger per watching ability, before the vote's own effects (CR 603.2).
//! Only relationships needed by the observer survive the instruction. In
//! particular no object ID, unrevealed answer, or turn history is retained.
#![forbid(clippy::wildcard_enum_match_arm)]

use std::collections::{BTreeMap, BTreeSet};

use super::{EngineFault, MagicEngine, triggers::ObservedTrigger};
use crate::state::{
    MagicEventKind, ObjectReference, ObjectRole, RuleTag, TypedValue, VoteChoice, ZoneKind,
};
use vizier_content_magic::{AbilityDefinition, TriggerEventKind, completed_vote::Comparison};
use vizier_core::PlayerId;
use vizier_engine::voting::Voting;
use vizier_rules::{Program, Register};

pub(super) fn observes(ability: &AbilityDefinition) -> bool {
    ability
        .trigger
        .as_ref()
        .is_some_and(|trigger| trigger.event == TriggerEventKind::FinishVoting)
}

const fn marker(role: Comparison) -> RuleTag {
    match role {
        Comparison::Shared => RuleTag(70_546),
        Comparison::Different => RuleTag(70_547),
    }
}

/// Intern alternatives in this vote only. An abstention supplies no choice,
/// even when it was one of a player's additional ballots.
#[derive(Default)]
struct Record(BTreeMap<PlayerId, BTreeSet<usize>>);

impl Record {
    fn reveal(ballots: &Voting<PlayerId, VoteChoice>) -> Result<Self, EngineFault> {
        let mut result = Self::default();
        for (&voter, answer) in ballots.ballots() {
            let choice = answer.ok_or(EngineFault::InvalidInFlightChoices)?;
            match choice {
                VoteChoice::Abstain => continue,
                VoteChoice::Hidden => return Err(EngineFault::InvalidInFlightChoices),
                VoteChoice::Color(_) | VoteChoice::Object(_) | VoteChoice::Option(_) => {}
            }
            let slot = ballots
                .alternatives()
                .iter()
                .position(|alt| alt == choice)
                .ok_or(EngineFault::InvalidInFlightChoices)?;
            result.0.entry(voter).or_default().insert(slot);
        }
        Ok(result)
    }

    fn members(
        &self,
        controller: PlayerId,
        role: Comparison,
    ) -> impl Iterator<Item = PlayerId> + '_ {
        let own = self.0.get(&controller);
        self.0.iter().filter_map(move |(&player, choices)| {
            let qualifies = match role {
                Comparison::Shared => own.is_some_and(|set| !choices.is_disjoint(set)),
                Comparison::Different => own.is_none_or(|set| !choices.is_subset(set)),
            };
            qualifies.then_some(player)
        })
    }

    fn capture(&self, controller: PlayerId, program: &Program) -> Vec<TypedValue> {
        let mut values = Vec::new();
        for role in Comparison::ALL {
            if role.parameter(program).is_some() {
                values.push(TypedValue::Rule(marker(role)));
                values.extend(self.members(controller, role).map(TypedValue::Player));
            }
        }
        values
    }
}

pub(super) fn collect(
    engine: &MagicEngine,
    ballots: &Voting<PlayerId, VoteChoice>,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    if ballots.ballots().next().is_none() {
        return Ok(Vec::new());
    }
    let query = engine.rules_query();
    let battlefield = query.location(ZoneKind::Battlefield, None);
    let mut observed = Vec::new();
    let mut revealed = None;
    for &source in query.battlefield_ability_sources(battlefield) {
        let Some(object) = query.object(source) else {
            continue;
        };
        let ObjectRole::Permanent(permanent) = &object.role else {
            continue;
        };
        if permanent.phased_out {
            continue;
        }
        let current = query
            .current_characteristics_shared(source)
            .map_err(|_| EngineFault::Characteristics)?;
        for ability in super::combat_trigger_definitions::current_instances(
            query,
            source,
            TriggerEventKind::FinishVoting,
            &current.abilities,
        )? {
            let controller = current.controller.ok_or(EngineFault::TriggerPlayer)?;
            let program = ability
                .programs
                .resolution
                .and_then(|id| engine.pack.catalog().program(id))
                .ok_or(EngineFault::AbilityProgram)?;
            if revealed.is_none() {
                revealed = Some(Record::reveal(ballots)?);
            }
            let record = revealed
                .as_ref()
                .ok_or(EngineFault::InvalidInFlightChoices)?;
            observed.push(ObservedTrigger {
                address: query.address(),
                source: ObjectReference::Live(source),
                ability: ability.clone(),
                controller,
                caused_by: engine.state.next_event,
                captured: record.capture(controller, program),
            });
        }
    }
    super::triggers::enqueue_triggers(&engine.state, observed)
}

/// The program fixes the marker sequence. Each group is a sorted set, but a
/// player may belong to both. An empty declared set still carries its marker.
fn read<'a>(
    program: &Program,
    mut values: &'a [TypedValue],
    input: Option<Register>,
) -> Option<&'a [TypedValue]> {
    let mut result = None;
    for role in Comparison::ALL {
        let Some(parameter) = role.parameter(program) else {
            continue;
        };
        let (header, rest) = values.split_first()?;
        if *header != TypedValue::Rule(marker(role)) {
            return None;
        }
        let mut previous = None;
        let mut len = 0;
        for value in rest {
            let TypedValue::Player(player) = value else {
                break;
            };
            if previous.is_some_and(|known| known >= *player) {
                return None;
            }
            previous = Some(*player);
            len += 1;
        }
        if input == Some(parameter) {
            result = Some(&rest[..len]);
        }
        values = &rest[len..];
    }
    if !values.is_empty() {
        return None;
    }
    if input.is_none() { Some(&[]) } else { result }
}

pub(super) fn valid(program: &Program, values: &[TypedValue]) -> bool {
    read(program, values, None).is_some()
}

/// A controller cannot have voted outside their own choices. If any voter
/// shares a choice with them, the controller also shares that choice.
pub(super) fn coherent(
    catalog: &vizier_content_magic::DefinitionCatalog,
    ability: &AbilityDefinition,
    controller: PlayerId,
    values: &[TypedValue],
) -> bool {
    let Some(program) = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
    else {
        return false;
    };
    Comparison::ALL.into_iter().all(|role| {
        role.parameter(program).is_none_or(|parameter| {
            read(program, values, Some(parameter)).is_some_and(|group| {
                let own = group.contains(&TypedValue::Player(controller));
                match role {
                    Comparison::Shared => group.is_empty() || own,
                    Comparison::Different => !own,
                }
            })
        })
    })
}

pub(super) fn input(
    program: &Program,
    parameter: Register,
    values: &[TypedValue],
) -> Option<Vec<PlayerId>> {
    read(program, values, Some(parameter))?
        .iter()
        .map(|value| {
            if let TypedValue::Player(player) = value {
                Some(*player)
            } else {
                None
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: PlayerId = PlayerId(1);
    const B: PlayerId = PlayerId(2);
    const C: PlayerId = PlayerId(3);
    const D: PlayerId = PlayerId(4);

    #[test]
    fn shared_and_different_voters_are_independent_sets_for_one_vote() {
        use VoteChoice::{Abstain, Option as Named};
        let cast = [
            (A, Named(0)),
            (A, Named(1)),
            (B, Named(1)),
            (B, Named(2)),
            (B, Named(2)),
            (C, Named(0)),
            (C, Abstain),
            (D, Abstain),
        ];
        let mut ballots = Voting::new(
            cast.iter().map(|(player, _)| *player).collect(),
            vec![Named(0), Named(1), Named(2), Abstain],
        )
        .unwrap();
        assert!(Record::reveal(&ballots).is_err());
        for (voter, answer) in cast {
            ballots.cast(&voter, answer).unwrap();
        }
        let revealed = Record::reveal(&ballots).unwrap();
        let members = |controller, role| revealed.members(controller, role).collect::<Vec<_>>();
        assert_eq!(members(A, Comparison::Shared), [A, B, C]);
        assert_eq!(members(A, Comparison::Different), [B]);
        assert_eq!(members(B, Comparison::Shared), [A, B]);
        assert_eq!(members(B, Comparison::Different), [A, C]);
        assert!(members(D, Comparison::Shared).is_empty());
        assert_eq!(members(D, Comparison::Different), [A, B, C]);

        let mut next = Voting::new(vec![A, B], vec![Named(2)]).unwrap();
        next.cast(&A, Named(2)).unwrap();
        next.cast(&B, Named(2)).unwrap();
        let next = Record::reveal(&next).unwrap();
        assert_eq!(next.members(A, Comparison::Different).count(), 0);
        assert_eq!(members(A, Comparison::Different), [B]);
    }

    #[test]
    fn concealed_ballots_cannot_produce_a_vote_receipt() {
        let mut ballots = Voting::new(vec![A], vec![VoteChoice::Hidden]).unwrap();
        ballots.cast(&A, VoteChoice::Hidden).unwrap();
        assert!(Record::reveal(&ballots).is_err());
    }
}
