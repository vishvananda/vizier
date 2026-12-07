//! CR 509.1c: maximize requirements across a complete legal declaration.
//! Menace and blocking capacities couple the choices of different blockers.
//! Search stops at the first improvement on the submitted declaration, with
//! independent capacity bounds pruning branches that cannot improve it.

use crate::game::MagicEngine;
use crate::state::{CombatState, ZoneKind};
use std::collections::{BTreeMap, BTreeSet};
use vizier_core::{ObjectId, PlayerId};

struct Group {
    members: Vec<ObjectId>,
    minimum: usize,
    maximum: Option<usize>,
    required: usize,
}

#[derive(Clone, Copy)]
struct Edge {
    group: usize,
    requirements: usize,
}

struct Blocker {
    object: ObjectId,
    edges: Vec<Edge>,
    capacity: usize,
    companions: usize,
}

struct Search {
    groups: Vec<Group>,
    blockers: Vec<Blocker>,
    counts: Vec<usize>,
    upper: Vec<usize>,
    submitted: usize,
    contributions: Vec<usize>,
    limit: Option<(usize, usize)>,
    other_active: usize,
    other_minimum: usize,
}

pub(super) fn minimum_companions(engine: &MagicEngine, blocker: ObjectId) -> usize {
    engine
        .static_restrictions(blocker)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|restriction| {
            if let vizier_content_magic::StaticRestriction::CantBlockUnlessOtherCreaturesBlock {
                minimum,
            } = restriction
            {
                Some(usize::from(minimum))
            } else {
                None
            }
        })
        .max()
        .unwrap_or(0)
}

fn groups(engine: &MagicEngine, player: PlayerId, combat: &CombatState) -> Vec<Group> {
    let mut seen = BTreeSet::new();
    combat
        .attackers
        .iter()
        .filter(|attack| attack.defending_player == player)
        .filter_map(|attack| {
            if !seen.insert(attack.attacker) {
                return None;
            }
            let members = crate::game::combat::band_members(combat, attack.attacker);
            seen.extend(members.iter().copied());
            let minimum = members
                .iter()
                .map(|member| crate::game::combat_blocker_count::minimum(engine, *member))
                .max()
                .unwrap_or(1);
            let maximum = members
                .iter()
                .filter_map(|member| crate::game::combat_blocker_count::maximum(engine, *member))
                .min();
            Some(Group {
                required: super::required_block_count(engine, &members),
                members,
                minimum,
                maximum,
            })
        })
        .collect()
}

fn problem(engine: &MagicEngine, player: PlayerId, combat: &CombatState) -> Search {
    let groups = groups(engine, player, combat);
    let oracle = engine.block_oracle();
    let mut blockers = Vec::new();
    let mut submitted = groups
        .iter()
        .filter(|group| {
            combat.blockers.iter().any(|assignment| {
                assignment.controller == player && assignment.attackers.contains(&group.members[0])
            })
        })
        .map(|group| group.required)
        .sum::<usize>();
    for blocker in engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .filter(|blocker| engine.can_block(*blocker, player))
    {
        let assignment = combat
            .blockers
            .iter()
            .find(|assignment| assignment.blocker == blocker);
        let mut edges = Vec::new();
        for (group, facts) in groups.iter().enumerate() {
            let requirements = super::requirement_count(engine, blocker, &facts.members);
            if assignment.is_some_and(|assignment| assignment.attackers.contains(&facts.members[0]))
            {
                submitted += requirements;
            }
            // A requirement never obliges the defender to pay a blocking cost.
            if facts.members.iter().any(|member| {
                oracle.can_block(blocker, *member)
                    && engine.block_cost(&[crate::game::BlockAssignment {
                        blocker,
                        attacker: *member,
                    }]) == 0
            }) {
                edges.push(Edge {
                    group,
                    requirements,
                });
            }
        }
        edges.sort_unstable_by_key(|edge| {
            std::cmp::Reverse(edge.requirements + groups[edge.group].required)
        });
        blockers.push(Blocker {
            object: blocker,
            capacity: engine.block_capacity(blocker).min(edges.len()),
            companions: minimum_companions(engine, blocker),
            edges,
        });
    }
    // Groups with fewer eligible creatures than their minimum cannot be blocked.
    let available = (0..groups.len())
        .map(|group| {
            blockers
                .iter()
                .filter(|blocker| {
                    blocker.capacity != 0 && blocker.edges.iter().any(|edge| edge.group == group)
                })
                .count()
        })
        .collect::<Vec<_>>();
    for blocker in &mut blockers {
        blocker.edges.retain(|edge| {
            available[edge.group] >= groups[edge.group].minimum
                && groups[edge.group]
                    .maximum
                    .is_none_or(|maximum| maximum >= groups[edge.group].minimum)
        });
        blocker.capacity = blocker.capacity.min(blocker.edges.len());
    }
    let mut upper = vec![0; blockers.len() + 1];
    for index in (0..blockers.len()).rev() {
        upper[index] = upper[index + 1]
            + blockers[index]
                .edges
                .iter()
                .take(blockers[index].capacity)
                .map(|edge| edge.requirements + groups[edge.group].required)
                .sum::<usize>();
    }
    let others = combat
        .blockers
        .iter()
        .filter(|assignment| assignment.controller != player)
        .collect::<Vec<_>>();
    let minimum = others
        .iter()
        .map(|assignment| minimum_companions(engine, assignment.blocker) + 1)
        .max()
        .unwrap_or(0);
    Search {
        counts: vec![0; groups.len()],
        contributions: vec![0; blockers.len()],
        groups,
        blockers,
        upper,
        submitted,
        limit: None,
        other_active: others.len(),
        other_minimum: minimum,
    }
}

pub(super) fn satisfied(engine: &MagicEngine, player: PlayerId, combat: &CombatState) -> bool {
    let mut search = problem(engine, player, combat);
    if search.other_minimum == 0
        && search
            .groups
            .iter()
            .all(|group| group.minimum <= 1 && group.maximum.is_none() && group.required == 0)
        && search
            .blockers
            .iter()
            .all(|blocker| blocker.companions == 0)
    {
        // With no coupled restrictions, the independent capacity bound is
        // attainable. Ordinary Lure boards need no combinatorial search.
        return search.submitted >= search.upper[0];
    }
    !search.better_declaration(0, 0, search.other_active, search.other_minimum)
}

/// The minimum each blocker contributes among maximal legal declarations.
/// This is a lower bound suitable for independent preview pruning, even when
/// no individual blocker can satisfy its unconstrained local maximum.
pub(super) fn preview_minima(
    engine: &MagicEngine,
    combat: &CombatState,
) -> BTreeMap<ObjectId, usize> {
    let mut result = BTreeMap::new();
    for player in combat
        .defending_players
        .iter()
        .copied()
        .collect::<BTreeSet<_>>()
    {
        let mut search = problem(engine, player, combat);
        let maximum = search.maximum();
        if maximum == 0 {
            continue;
        }
        for index in 0..search.blockers.len() {
            let minimum = search.minimum_contribution(index, maximum);
            result.insert(search.blockers[index].object, minimum);
        }
    }
    result
}

impl Search {
    fn reaches(&mut self, target: usize) -> bool {
        if target == 0 {
            return true;
        }
        self.submitted = target - 1;
        self.better_declaration(0, 0, self.other_active, self.other_minimum)
    }

    fn maximum(&mut self) -> usize {
        let mut low = 0;
        let mut high = self.upper[0];
        while low < high {
            let middle = low + (high - low).div_ceil(2);
            if self.reaches(middle) {
                low = middle;
            } else {
                high = middle - 1;
            }
        }
        low
    }

    fn minimum_contribution(&mut self, blocker: usize, maximum: usize) -> usize {
        let mut low = 0;
        let mut high = self.upper[blocker] - self.upper[blocker + 1];
        while low < high {
            let middle = low + (high - low) / 2;
            self.limit = Some((blocker, middle));
            if self.reaches(maximum) {
                high = middle;
            } else {
                low = middle + 1;
            }
        }
        self.limit = None;
        low
    }

    fn better_declaration(
        &mut self,
        blocker: usize,
        score: usize,
        active: usize,
        minimum: usize,
    ) -> bool {
        if score + self.upper[blocker] <= self.submitted {
            return false;
        }
        if score > self.submitted
            && active >= minimum
            && self.groups.iter().zip(&self.counts).all(|(group, count)| {
                crate::game::combat_blocker_count::count_allowed(*count, group.minimum)
            })
        {
            // Omitting every remaining blocker already gives a legal witness.
            return true;
        }
        if blocker == self.blockers.len() {
            return active >= minimum
                && self.groups.iter().zip(&self.counts).all(|(group, count)| {
                    crate::game::combat_blocker_count::count_allowed(*count, group.minimum)
                });
        }
        self.assign_groups(
            blocker,
            0,
            self.blockers[blocker].capacity,
            score,
            active,
            minimum,
        )
    }

    fn assign_groups(
        &mut self,
        blocker: usize,
        start: usize,
        remaining: usize,
        score: usize,
        active: usize,
        minimum: usize,
    ) -> bool {
        if self.limit.is_some_and(|(limited, maximum)| {
            limited == blocker && self.contributions[blocker] > maximum
        }) {
            return false;
        }
        // Explore high-scoring choices first, without materializing all subsets.
        if remaining != 0 {
            for index in start..self.blockers[blocker].edges.len() {
                let edge = self.blockers[blocker].edges[index];
                if self.groups[edge.group]
                    .maximum
                    .is_some_and(|maximum| self.counts[edge.group] >= maximum)
                {
                    continue;
                }
                let bonus = if self.counts[edge.group] == 0 {
                    self.groups[edge.group].required
                } else {
                    0
                };
                let contribution = edge.requirements + self.groups[edge.group].required;
                self.counts[edge.group] += 1;
                self.contributions[blocker] += contribution;
                let better = self.assign_groups(
                    blocker,
                    index + 1,
                    remaining - 1,
                    score + edge.requirements + bonus,
                    active,
                    minimum,
                );
                self.counts[edge.group] -= 1;
                self.contributions[blocker] -= contribution;
                if better {
                    return true;
                }
            }
        }
        let selected = remaining < self.blockers[blocker].capacity;
        let minimum = if selected {
            minimum.max(self.blockers[blocker].companions + 1)
        } else {
            minimum
        };
        self.better_declaration(blocker + 1, score, active + usize::from(selected), minimum)
    }
}

#[cfg(test)]
#[path = "minimum_group_tests.rs"]
mod minimum_group_tests;

#[cfg(test)]
#[path = "required_attacker_tests.rs"]
mod required_attacker_tests;

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    pub(in crate::game::forced_blocking::requirements) fn search(
        edges: &[&[(usize, usize)]],
        capacities: &[usize],
        groups: usize,
    ) -> Search {
        let blockers = edges
            .iter()
            .zip(capacities)
            .enumerate()
            .map(|(index, (edges, capacity))| {
                let mut edges = edges
                    .iter()
                    .map(|(group, requirements)| Edge {
                        group: *group,
                        requirements: *requirements,
                    })
                    .collect::<Vec<_>>();
                edges.sort_unstable_by_key(|edge| std::cmp::Reverse(edge.requirements));
                Blocker {
                    object: ObjectId::from_parts(u32::try_from(index).expect("test index"), 1),
                    edges,
                    capacity: *capacity,
                    companions: 0,
                }
            })
            .collect::<Vec<_>>();
        let mut upper = vec![0; blockers.len() + 1];
        for index in (0..blockers.len()).rev() {
            upper[index] = upper[index + 1]
                + blockers[index]
                    .edges
                    .iter()
                    .take(blockers[index].capacity)
                    .map(|edge| edge.requirements)
                    .sum::<usize>();
        }
        Search {
            groups: (0..groups)
                .map(|_| Group {
                    members: Vec::new(),
                    minimum: 2,
                    maximum: None,
                    required: 0,
                })
                .collect(),
            contributions: vec![0; blockers.len()],
            blockers,
            counts: vec![0; groups],
            upper,
            submitted: 0,
            limit: None,
            other_active: 0,
            other_minimum: 0,
        }
    }

    pub(in crate::game::forced_blocking) fn supporting_blockers_and_capacity_preserve_global_maxima()
     {
        super::minimum_group_tests::three_blocker_minimum_preserves_maximal_legal_requirements();
        super::required_attacker_tests::attacker_requirement_scores_once_and_competing_attackers_share_capacity();
        super::required_attacker_tests::attacker_requirement_respects_menace_capacity_and_lure();
        let mut support = search(&[&[(0, 1)], &[(0, 0)]], &[1, 1], 1);
        assert_eq!(
            support.maximum(),
            1,
            "a zero-weight blocker can enable a requirement"
        );
        assert_eq!(support.minimum_contribution(0, 1), 1);
        assert_eq!(support.minimum_contribution(1, 1), 0);
        let edges: &[&[(usize, usize)]] = &[&[(0, 1)], &[(0, 1), (1, 1)], &[(1, 1)]];
        let mut competing = search(edges, &[1, 1, 1], 2);
        assert_eq!(
            competing.maximum(),
            2,
            "a shared blocker cannot support both menace groups"
        );
        assert_eq!(competing.minimum_contribution(0, 2), 0);
        assert_eq!(competing.minimum_contribution(1, 2), 1);
        assert_eq!(competing.minimum_contribution(2, 2), 0);
        let mut additional = search(edges, &[1, 2, 1], 2);
        assert_eq!(
            additional.maximum(),
            4,
            "additional capacity can satisfy both groups"
        );
        assert_eq!(additional.minimum_contribution(1, 4), 2);
    }
}
