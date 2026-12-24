#![forbid(clippy::wildcard_enum_match_arm)]
//! Enumerate the bounded product of each declared attacker's issued defenders.
use super::simulation_actions::Context;
use crate::{
    AnalysisHandle, SimulationActionKind, SimulationError, SimulationTarget, VisibleDefender,
};
use std::collections::BTreeMap;

pub(super) fn issued(
    context: &Context,
    offer: &crate::ActionOffer,
) -> Result<BTreeMap<AnalysisHandle, Vec<SimulationTarget>>, SimulationError> {
    let preview = offer
        .preview
        .as_ref()
        .ok_or(SimulationError::InvalidAction)?;
    preview
        .attacks
        .iter()
        .map(|attack| {
            let targets = attack
                .defender_choices
                .iter()
                .map(|target| match target {
                    VisibleDefender::Player(player) => Ok(SimulationTarget::Player(*player)),
                    VisibleDefender::Planeswalker(handle) | VisibleDefender::Battle(handle) => {
                        context.handle(*handle).map(SimulationTarget::Card)
                    }
                })
                .collect::<Result<Vec<_>, _>>()?;
            Ok((context.handle(attack.attacker)?, targets))
        })
        .collect()
}

/// Whether the declaration keeps the attack limits that the offer states.
/// The preview names view handles; the declaration names analysis handles.
pub(super) fn within_limits(
    context: &Context,
    preview: &crate::VisibleActionPreview,
    attackers: &[AnalysisHandle],
    defender: vizier_core::PlayerId,
    attacker_defenders: &[(AnalysisHandle, SimulationTarget)],
) -> bool {
    if !preview.limits.judges_attack() {
        return true;
    }
    let shown = preview
        .attacks
        .iter()
        .flat_map(|option| {
            std::iter::once((option.attacker, VisibleDefender::Player(defender))).chain(
                option
                    .defender_choices
                    .iter()
                    .filter_map(|target| match target {
                        VisibleDefender::Planeswalker(handle) | VisibleDefender::Battle(handle) => {
                            Some((*handle, *target))
                        }
                        VisibleDefender::Player(_) => None,
                    }),
            )
        })
        .filter_map(|(handle, shown)| Some((context.handle(handle).ok()?, (handle, shown))))
        .collect::<BTreeMap<_, _>>();
    let chosen = attacker_defenders
        .iter()
        .map(|(attacker, target)| (*attacker, target))
        .collect::<BTreeMap<_, _>>();
    let declared = attackers
        .iter()
        .map(|attacker| {
            let target = match chosen.get(attacker) {
                Some(SimulationTarget::Player(player)) => VisibleDefender::Player(*player),
                Some(SimulationTarget::Card(handle)) => shown.get(handle)?.1,
                None => VisibleDefender::Player(defender),
            };
            Some((shown.get(attacker)?.0, target))
        })
        .collect::<Option<Vec<_>>>();
    declared.is_some_and(|declared| preview.admits_attack(&declared))
}

pub(super) fn append(
    attackers: &[AnalysisHandle],
    defender: vizier_core::PlayerId,
    issued: &BTreeMap<AnalysisHandle, Vec<SimulationTarget>>,
    limit: usize,
    output: &mut Vec<SimulationActionKind>,
) -> bool {
    let targets = attackers
        .iter()
        .map(|attacker| {
            issued
                .get(attacker)
                .cloned()
                .unwrap_or_else(|| vec![SimulationTarget::Player(defender)])
        })
        .collect::<Vec<_>>();
    if targets.iter().any(Vec::is_empty) {
        return true;
    }
    let mut indices = vec![0; targets.len()];
    loop {
        if output.len() >= limit {
            return false;
        }
        let choices = attackers
            .iter()
            .zip(&targets)
            .zip(&indices)
            .map(|((attacker, choices), index)| (*attacker, choices[*index].clone()))
            .collect::<Vec<_>>();
        let choices = if choices
            .iter()
            .all(|(_, target)| *target == SimulationTarget::Player(defender))
        {
            Vec::new()
        } else {
            choices
        };
        output.push(SimulationActionKind::Attack {
            attackers: attackers.to_vec(),
            defender,
            attacker_defenders: choices,
        });
        let Some(index) = (0..indices.len())
            .rev()
            .find(|index| indices[*index] + 1 < targets[*index].len())
        else {
            break;
        };
        indices[index] += 1;
        indices[index + 1..].fill(0);
    }
    true
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    pub(crate) fn independent_defenders_include_mixed_attacks_and_respect_the_limit() {
        let a = AnalysisHandle(1);
        let b = AnalysisHandle(2);
        let walker = AnalysisHandle(3);
        let player = vizier_core::PlayerId(2);
        let issued = BTreeMap::from([
            (
                a,
                vec![
                    SimulationTarget::Player(player),
                    SimulationTarget::Card(walker),
                ],
            ),
            (
                b,
                vec![
                    SimulationTarget::Player(player),
                    SimulationTarget::Card(walker),
                ],
            ),
        ]);
        let mut output = Vec::new();
        assert!(append(&[a, b], player, &issued, 4, &mut output));
        assert_eq!(output.len(), 4);
        assert!(
            matches!(&output[2], SimulationActionKind::Attack { attacker_defenders, .. } if attacker_defenders == &vec![(a,SimulationTarget::Card(walker)),(b,SimulationTarget::Player(player))])
        );
        output.clear();
        assert!(!append(&[a, b], player, &issued, 2, &mut output));
        assert_eq!(output.len(), 2);
    }
}
