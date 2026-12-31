//! CR 509.1c: maximize requirements across a complete legal declaration.
//! Menace and blocking capacities couple the choices of different blockers.
//! Search stops at the first improvement on the submitted declaration, with
//! independent capacity bounds pruning branches that cannot improve it.

use crate::game::MagicEngine;
use crate::game::combat_companion::{self, Declared, Need};
use crate::state::{CombatState, ZoneKind};
use std::collections::{BTreeMap, BTreeSet};
use vizier_core::{ObjectId, PlayerId};

struct Group {
    members: Vec<ObjectId>,
    minimum: usize,
    maximum: Option<usize>,
    required: usize,
    /// The requirements that a second blocker of this group meets.
    pair: usize,
    /// The requirements of this group that one described blocker meets, as
    /// indexes into `Search::met`.
    described: std::ops::Range<usize>,
}

#[derive(Clone, Copy)]
struct Edge {
    group: usize,
    requirements: usize,
    /// The index into `Search::matches`.
    matches: usize,
}

struct Blocker {
    object: ObjectId,
    edges: Vec<Edge>,
    capacity: usize,
    companions: usize,
    /// What the block needs of the other blockers (rule 509.1b).
    needs: Vec<Need>,
    /// Requirements that any one block by this creature meets.
    any: usize,
}

struct Search {
    groups: Vec<Group>,
    blockers: Vec<Blocker>,
    counts: Vec<usize>,
    upper: Vec<usize>,
    submitted: usize,
    contributions: Vec<usize>,
    limit: Option<(usize, usize)>,
    /// The most creatures that can block in this combat (rule 509.1b).
    most_blockers: usize,
    other_active: usize,
    other_minimum: usize,
    /// The blockers of the other defending players.
    other_blockers: Vec<ObjectId>,
    /// The blockers that the declaration under search takes.
    selected: Vec<bool>,
    /// The described requirements that each edge meets.
    matches: Vec<Vec<usize>>,
    /// The chosen blockers that meet each described requirement.
    met: Vec<usize>,
    /// What the blockers from each index on can add by requirements of their
    /// own, without the requirements that several blockers share.
    own: Vec<usize>,
    /// The shared requirements, of a group or a description, that no chosen
    /// blocker meets yet and that some blocker can meet.
    pending: usize,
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
    let attacks = crate::game::combat_blocker_count::AttackIndex::new(combat);
    let mut seen = BTreeSet::new();
    combat
        .attackers
        .iter()
        .filter(|attack| attack.defending_player == player)
        .filter_map(|attack| {
            if !seen.insert(attack.attacker) {
                return None;
            }
            let (_, members) = attacks.get(attack.attacker)?;
            seen.extend(members.iter().copied());
            let minimum = members
                .iter()
                .map(|member| crate::game::combat_blocker_count::minimum(engine, *member, player))
                .max()
                .unwrap_or(1);
            let maximum = members
                .iter()
                .filter_map(|member| crate::game::combat_blocker_count::maximum(engine, *member))
                .min();
            Some(Group {
                required: super::required_block_count(engine, members),
                pair: super::two_blocker_count(engine, members),
                members: members.to_vec(),
                minimum,
                maximum,
                described: 0..0,
            })
        })
        .collect()
}

fn problem(engine: &MagicEngine, player: PlayerId, combat: &CombatState) -> Search {
    let mut groups = groups(engine, player, combat);
    let mut described = Vec::new();
    for group in &mut groups {
        let start = described.len();
        described.extend(
            super::described::requirements(engine, &group.members)
                .into_iter()
                .filter(|requirement| !requirement.each),
        );
        group.described = start..described.len();
    }
    let mut matches: Vec<Vec<usize>> = Vec::new();
    // The requirements that the submitted declaration meets.
    let mut declared = BTreeSet::new();
    let oracle = engine.block_oracle();
    let mut blockers = Vec::new();
    let assignments = combat
        .blockers
        .iter()
        .map(|assignment| (assignment.blocker, assignment))
        .collect::<BTreeMap<_, _>>();
    let paired = groups
        .iter()
        .filter(|group| {
            combat
                .blockers
                .iter()
                .filter(|assignment| assignment.attackers.contains(&group.members[0]))
                .take(2)
                .count()
                == 2
        })
        .map(|group| group.pair)
        .sum::<usize>();
    let blocked = combat
        .blockers
        .iter()
        .filter(|assignment| assignment.controller == player)
        .flat_map(|assignment| assignment.attackers.iter().copied())
        .collect::<BTreeSet<_>>();
    let mut submitted = groups
        .iter()
        .filter(|group| blocked.contains(&group.members[0]))
        .map(|group| group.required)
        .sum::<usize>()
        + paired;
    for blocker in engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .filter(|blocker| engine.can_block(*blocker, player))
    {
        let assignment = assignments.get(&blocker);
        let any = super::any_block_requirement_count(engine, blocker);
        if assignment.is_some_and(|assignment| !assignment.attackers.is_empty()) {
            submitted += any;
        }
        let mut edges = Vec::new();
        for (group, facts) in groups.iter().enumerate() {
            let requirements = super::requirement_count(engine, blocker, &facts.members);
            let meets = facts
                .described
                .clone()
                .filter(|index| described[*index].describes(engine, blocker))
                .collect::<Vec<_>>();
            if assignment.is_some_and(|assignment| assignment.attackers.contains(&facts.members[0]))
            {
                submitted += requirements;
                declared.extend(meets.iter().copied());
            }
            // A requirement never obliges the defender to pay a blocking cost.
            if facts
                .members
                .iter()
                .any(|member| oracle.can_block(blocker, *member))
                && engine.block_is_free(blocker, &facts.members)
            {
                edges.push(Edge {
                    group,
                    requirements,
                    matches: matches.len(),
                });
                matches.push(meets);
            }
        }
        edges.sort_unstable_by_key(|edge| {
            std::cmp::Reverse(
                edge.requirements
                    + groups[edge.group].required
                    + groups[edge.group].pair
                    + matches[edge.matches].len(),
            )
        });
        blockers.push(Blocker {
            object: blocker,
            capacity: engine.block_capacity(blocker).min(edges.len()),
            companions: minimum_companions(engine, blocker),
            needs: combat_companion::needs(engine, blocker, Declared::Block),
            any,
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
        let once = if blockers[index].capacity == 0 {
            0
        } else {
            blockers[index].any
        };
        upper[index] = upper[index + 1]
            + once
            + blockers[index]
                .edges
                .iter()
                .take(blockers[index].capacity)
                .map(|edge| {
                    edge.requirements
                        + groups[edge.group].required
                        + groups[edge.group].pair
                        + matches[edge.matches].len()
                })
                .sum::<usize>();
    }
    // A shared requirement scores once, so this bound ends a search at once
    // when no open choice can add to the submitted declaration.
    let mut own = vec![0; blockers.len() + 1];
    for index in (0..blockers.len()).rev() {
        let creature = &blockers[index];
        let mut edges = creature
            .edges
            .iter()
            .map(|edge| edge.requirements)
            .collect::<Vec<_>>();
        edges.sort_unstable_by(|a, b| b.cmp(a));
        own[index] = own[index + 1]
            + if creature.capacity == 0 {
                0
            } else {
                creature.any
            }
            + edges.iter().take(creature.capacity).sum::<usize>();
    }
    let open_groups = blockers
        .iter()
        .flat_map(|blocker| blocker.edges.iter().map(|edge| edge.group))
        .collect::<BTreeSet<_>>();
    let open_described = blockers
        .iter()
        .flat_map(|blocker| &blocker.edges)
        .flat_map(|edge| matches[edge.matches].iter().copied())
        .collect::<BTreeSet<_>>();
    let pending = open_groups
        .iter()
        .map(|group| {
            let second = if available[*group] >= 2 {
                groups[*group].pair
            } else {
                0
            };
            groups[*group].required + second
        })
        .sum::<usize>()
        + open_described.len();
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
        submitted: submitted + declared.len(),
        limit: None,
        // A rule that cannot be read does not limit the blockers here; the
        // declaration check reads it again.
        most_blockers: crate::game::attack_cap::Caps::read(engine)
            .and_then(|caps| caps.blockers)
            .unwrap_or(usize::MAX),
        other_active: others.len(),
        other_minimum: minimum,
        other_blockers: others.iter().map(|assignment| assignment.blocker).collect(),
        selected: Vec::new(),
        matches,
        met: vec![0; described.len()],
        own,
        pending,
    }
}

pub(super) fn satisfied(engine: &MagicEngine, player: PlayerId, combat: &CombatState) -> bool {
    let mut search = problem(engine, player, combat);
    if search.other_minimum == 0
        && search.most_blockers == usize::MAX
        && search.groups.iter().all(|group| {
            group.minimum <= 1
                && group.maximum.is_none()
                && group.required == 0
                && group.pair == 0
                && group.described.is_empty()
        })
        && search
            .blockers
            .iter()
            .all(|blocker| blocker.companions == 0 && blocker.needs.is_empty())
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
        let open = self.upper[blocker].min(self.own[blocker] + self.pending);
        if score + open <= self.submitted {
            return false;
        }
        if score > self.submitted
            && active >= minimum
            && self.accompanied()
            && self.groups.iter().zip(&self.counts).all(|(group, count)| {
                crate::game::combat_blocker_count::count_allowed(*count, group.minimum)
            })
        {
            // Omitting every remaining blocker already gives a legal witness.
            return true;
        }
        if blocker == self.blockers.len() {
            return active >= minimum
                && self.accompanied()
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
        // A blocker that blocks nothing yet needs a free place under the limit.
        if remaining != 0
            && (remaining < self.blockers[blocker].capacity || active < self.most_blockers)
        {
            for index in start..self.blockers[blocker].edges.len() {
                let edge = self.blockers[blocker].edges[index];
                if self.groups[edge.group]
                    .maximum
                    .is_some_and(|maximum| self.counts[edge.group] >= maximum)
                {
                    continue;
                }
                let bonus = match self.counts[edge.group] {
                    0 => self.groups[edge.group].required,
                    1 => self.groups[edge.group].pair,
                    _ => 0,
                };
                // The first group of this blocker meets its own requirement.
                let once = if remaining == self.blockers[blocker].capacity {
                    self.blockers[blocker].any
                } else {
                    0
                };
                // The first matching blocker meets a described requirement.
                let mut described = 0;
                for requirement in &self.matches[edge.matches] {
                    described += usize::from(self.met[*requirement] == 0);
                    self.met[*requirement] += 1;
                }
                let settled = bonus + described;
                self.pending -= settled;
                let contribution = edge.requirements
                    + self.groups[edge.group].required
                    + self.groups[edge.group].pair
                    + once
                    + self.matches[edge.matches].len();
                self.counts[edge.group] += 1;
                self.contributions[blocker] += contribution;
                let better = self.assign_groups(
                    blocker,
                    index + 1,
                    remaining - 1,
                    score + edge.requirements + bonus + once + described,
                    active,
                    minimum,
                );
                self.counts[edge.group] -= 1;
                self.contributions[blocker] -= contribution;
                for requirement in &self.matches[edge.matches] {
                    self.met[*requirement] -= 1;
                }
                self.pending += settled;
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
        self.select(blocker, selected);
        let better =
            self.better_declaration(blocker + 1, score, active + usize::from(selected), minimum);
        self.select(blocker, false);
        better
    }

    fn select(&mut self, blocker: usize, selected: bool) {
        self.selected.resize(self.blockers.len(), false);
        self.selected[blocker] = selected;
    }

    /// Whether each taken blocker has the companions that it needs.
    fn accompanied(&self) -> bool {
        let taken = |index: &usize| self.selected.get(*index) == Some(&true);
        (0..self.blockers.len()).filter(taken).all(|index| {
            let blocker = &self.blockers[index];
            blocker.needs.is_empty() || {
                let others = (0..self.blockers.len())
                    .filter(|other| *other != index && taken(other))
                    .map(|other| self.blockers[other].object)
                    .chain(self.other_blockers.iter().copied())
                    .collect::<Vec<_>>();
                combat_companion::met(&blocker.needs, others.iter())
            }
        })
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
                        matches: 0,
                    })
                    .collect::<Vec<_>>();
                edges.sort_unstable_by_key(|edge| std::cmp::Reverse(edge.requirements));
                Blocker {
                    object: ObjectId::from_parts(u32::try_from(index).expect("test index"), 1),
                    edges,
                    capacity: *capacity,
                    companions: 0,
                    needs: Vec::new(),
                    any: 0,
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
                    pair: 0,
                    described: 0..0,
                })
                .collect(),
            contributions: vec![0; blockers.len()],
            blockers,
            counts: vec![0; groups],
            own: upper.clone(),
            pending: 0,
            upper,
            submitted: 0,
            limit: None,
            most_blockers: usize::MAX,
            other_active: 0,
            other_minimum: 0,
            other_blockers: Vec::new(),
            selected: Vec::new(),
            matches: vec![Vec::new()],
            met: Vec::new(),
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
