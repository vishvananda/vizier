//! Bounded enumeration of production-offered combat/card choices.

use crate::{ActionOffer, AnalysisHandle, VisibleActionKind};

use super::SimulationError;
use super::simulation_actions::{
    Context, SimulationActionKind, SimulationDamage, SimulationTarget,
};

/// Returns false only when a valid bounded prefix omitted further subsets.
pub(super) fn card_subsets<F: FnMut(Vec<AnalysisHandle>)>(
    cards: &[AnalysisHandle],
    minimum: usize,
    maximum: usize,
    limit: usize,
    mut emit: F,
) -> bool {
    let mut emitted = 0;
    let maximum = maximum.min(cards.len());
    // Include both legal extrema before the combinatorial middle. In combat
    // this keeps all-attack available even with a small search action budget.
    let counts = std::iter::once(minimum)
        .chain((maximum > minimum).then_some(maximum))
        .chain(minimum.saturating_add(1)..maximum);
    for count in counts.filter(|count| *count <= maximum) {
        let mut indexes = (0..count).collect::<Vec<_>>();
        loop {
            if emitted == limit {
                return false;
            }
            emit(indexes.iter().map(|index| cards[*index]).collect());
            emitted += 1;
            let Some(index) = (0..count)
                .rev()
                .find(|index| indexes[*index] < cards.len() - count + index)
            else {
                break;
            };
            indexes[index] += 1;
            for next in index + 1..count {
                indexes[next] = indexes[next - 1] + 1;
            }
        }
    }
    true
}

pub(super) fn choices(
    context: &Context,
    offer: &ActionOffer,
    limit: usize,
    output: &mut Vec<SimulationActionKind>,
) -> Result<bool, SimulationError> {
    match offer.kind {
        VisibleActionKind::DeclareAttackers => {
            let preview = offer
                .preview
                .as_ref()
                .ok_or(SimulationError::UnsupportedProfile)?;
            let defender = *offer
                .player_candidates
                .first()
                .ok_or(SimulationError::InvalidAction)?;
            // More than one thing to attack is a profile this enumeration
            // does not describe; a creature that must attack is not.
            if offer.player_candidates.len() != 1
                || preview
                    .attacks
                    .iter()
                    .any(|attack| attack.defender != defender)
            {
                return Err(SimulationError::UnsupportedProfile);
            }
            // A creature that attacks each combat if able is in every legal
            // declaration, so it is held out of the subsets and added back
            // to each. Enumerating over it instead would offer declarations
            // production refuses, and refusing the position outright -- what
            // this did before -- loses every board holding such a creature.
            let (required, optional): (Vec<_>, Vec<_>) =
                preview.attacks.iter().partition(|attack| attack.required);
            let mut fixed = required
                .iter()
                .map(|attack| context.handle(attack.attacker))
                .collect::<Result<Vec<_>, _>>()?;
            fixed.sort_unstable();
            fixed.dedup();
            let mut cards = optional
                .iter()
                .map(|attack| context.handle(attack.attacker))
                .collect::<Result<Vec<_>, _>>()?;
            cards.sort();
            cards.dedup();
            let classes = classes_of(context, &cards);
            let issued = super::simulation_attack_defenders::issued(context, offer)?;
            let total_limit = output.len().saturating_add(limit);
            let mut defenders_complete = true;
            let subsets_complete = class_subsets(&classes, limit, |attackers| {
                let mut declared = fixed.clone();
                declared.extend(attackers);
                declared.sort_unstable();
                declared.dedup();
                let from = output.len();
                defenders_complete &= super::simulation_attack_defenders::append(
                    &declared,
                    defender,
                    &issued,
                    total_limit,
                    output,
                );
                if preview.limits.judges_attack() {
                    retain_within_limits(context, preview, defender, from, output);
                }
            });
            Ok(subsets_complete && defenders_complete)
        }
        VisibleActionKind::DeclareBlockers => blocks(context, offer, limit, output),
        VisibleActionKind::AssignCombatDamage => damage(context, offer, limit, output),
        _ => Err(SimulationError::InvalidAction),
    }
}

/// Drops the declarations from `from` on that pass a stated attack limit.
fn retain_within_limits(
    context: &Context,
    preview: &crate::VisibleActionPreview,
    defender: vizier_core::PlayerId,
    from: usize,
    output: &mut Vec<SimulationActionKind>,
) {
    for kind in output.split_off(from) {
        if let SimulationActionKind::Attack {
            attackers,
            attacker_defenders,
            ..
        } = &kind
            && !super::simulation_attack_defenders::within_limits(
                context,
                preview,
                attackers,
                defender,
                attacker_defenders,
            )
        {
            continue;
        }
        output.push(kind);
    }
}

/// `cards` grouped into the classes the rules cannot tell apart, each
/// class in handle order and the classes by their first handle; a card
/// with no class is one of its own.
fn classes_of(context: &Context, cards: &[AnalysisHandle]) -> Vec<Vec<AnalysisHandle>> {
    let mut classes: Vec<(Option<vizier_core::Hash256>, Vec<AnalysisHandle>)> = Vec::new();
    for card in cards {
        let class = context.classes.get(card).copied();
        match classes
            .iter_mut()
            .find(|(key, _)| key.is_some() && *key == class)
        {
            Some((_, members)) => members.push(*card),
            None => classes.push((class, vec![*card])),
        }
    }
    classes.into_iter().map(|(_, members)| members).collect()
}

/// Every distinct way to declare from `classes`, taking the first members
/// of each class: none, all, then by number declared descending, since on
/// a wide board the large declarations are the ones that decide. Returns
/// false only when a valid bounded prefix omitted further declarations.
pub(super) fn class_subsets<F: FnMut(Vec<AnalysisHandle>)>(
    classes: &[Vec<AnalysisHandle>],
    limit: usize,
    mut emit: F,
) -> bool {
    let total: usize = classes.iter().map(Vec::len).sum();
    let mut emitted = 0;
    let mut declare = |counts: &[usize]| -> bool {
        if emitted == limit {
            return false;
        }
        let mut declared = classes
            .iter()
            .zip(counts)
            .flat_map(|(members, count)| members[..*count].iter().copied())
            .collect::<Vec<_>>();
        declared.sort_unstable();
        emit(declared);
        emitted += 1;
        true
    };
    let none = vec![0; classes.len()];
    if !declare(&none) {
        return false;
    }
    if total == 0 {
        return true;
    }
    let all = classes.iter().map(Vec::len).collect::<Vec<_>>();
    if !declare(&all) {
        return false;
    }
    let capacities = classes.iter().map(Vec::len).collect::<Vec<_>>();
    let mut counts = none;
    for size in (1..total).rev() {
        if !distribute(&capacities, 0, size, &mut counts, &mut declare) {
            return false;
        }
    }
    true
}

fn blocks(
    context: &Context,
    offer: &ActionOffer,
    limit: usize,
    output: &mut Vec<SimulationActionKind>,
) -> Result<bool, SimulationError> {
    let preview = offer
        .preview
        .as_ref()
        .ok_or(SimulationError::UnsupportedProfile)?;
    let mut options = Vec::new();
    for block in &preview.blocks {
        if block.capacity > 1 || (block.capacity == 0 && !block.groups.is_empty()) {
            return Err(SimulationError::UnsupportedProfile);
        }
        // The preview supplies each blocker's minimum contribution among
        // maximal legal declarations. Prune by that minimum, not its largest
        // unconstrained group weight: other blockers may need that group.
        let required = block.required_count != 0;
        let blocker = context.handle(block.blocker)?;
        let mut attackers = Vec::new();
        for group in &block.groups {
            if group.members.len() > 1 {
                return Err(SimulationError::UnsupportedProfile);
            }
            if group.requirement_count < block.required_count {
                continue;
            }
            attackers.push(context.handle(group.attacker)?);
        }
        attackers.sort();
        attackers.dedup();
        options.push(BlockOption {
            blocker,
            attackers: std::borrow::Cow::Owned(attackers),
            required,
            class: context.classes.get(&blocker).copied(),
        });
    }
    options.sort_by_key(|option| option.blocker);
    // The attackers, biggest first, each with its class: a reply's prefix
    // covers what matters most, and attackers the rules cannot tell apart
    // are blocked by count rather than by name.
    let power_of = context
        .view
        .battlefield
        .iter()
        .filter_map(|permanent| {
            Some((
                context.handle(permanent.handle).ok()?,
                permanent.power.unwrap_or(0),
            ))
        })
        .collect::<std::collections::BTreeMap<_, _>>();
    let mut attackers = options
        .iter()
        .flat_map(|option| option.attackers.iter().copied())
        .collect::<Vec<_>>();
    attackers.sort_unstable();
    attackers.dedup();
    let mut attackers = attackers
        .into_iter()
        .map(|attacker| Attacker {
            handle: attacker,
            class: context.classes.get(&attacker).copied(),
            power: power_of.get(&attacker).copied().unwrap_or(0),
        })
        .collect::<Vec<_>>();
    attackers.sort_by_key(|attacker| (std::cmp::Reverse(attacker.power), attacker.handle));
    Ok(block_assignments(
        &options,
        &attackers,
        limit,
        |assignments| {
            // Each blocker stands once in an assignment.
            if preview.limits.admits_blockers(assignments.len()) {
                output.push(SimulationActionKind::Block(assignments));
            }
        },
    ))
}

/// An attacker a block declaration may name, with its class and power.
pub(super) struct Attacker {
    pub(super) handle: AnalysisHandle,
    pub(super) class: Option<vizier_core::Hash256>,
    pub(super) power: i64,
}

/// One potential blocker: the attackers it may block, and whether a block
/// requirement leaves it no choice about blocking at all.
pub(super) struct BlockOption<'a> {
    pub(super) blocker: AnalysisHandle,
    pub(super) attackers: std::borrow::Cow<'a, [AnalysisHandle]>,
    pub(super) required: bool,
    /// The blocker's permanent class; `None` for one the rules can tell
    /// from every other.
    pub(super) class: Option<vizier_core::Hash256>,
}

/// Blockers the rules cannot tell apart with the same attackers to block
/// and the same requirement: interchangeable in a declaration.
struct BlockClass<'a> {
    class: Option<vizier_core::Hash256>,
    members: smallvec::SmallVec<[AnalysisHandle; 8]>,
    attackers: &'a [AnalysisHandle],
    required: bool,
}

fn block_classes<'a>(options: &'a [BlockOption<'a>]) -> smallvec::SmallVec<[BlockClass<'a>; 8]> {
    let mut classes: smallvec::SmallVec<[BlockClass<'a>; 8]> = smallvec::SmallVec::new();
    for option in options {
        let same = classes.iter_mut().find(|existing| {
            existing.class.is_some()
                && existing.class == option.class
                && existing.attackers == option.attackers.as_ref()
                && existing.required == option.required
        });
        match same {
            Some(existing) => existing.members.push(option.blocker),
            None => {
                let mut members = smallvec::SmallVec::new();
                members.push(option.blocker);
                classes.push(BlockClass {
                    class: option.class,
                    members,
                    attackers: option.attackers.as_ref(),
                    required: option.required,
                });
            }
        }
    }
    classes
}

/// Every distinct block declaration from `options`, blockers and attackers
/// the rules cannot tell apart taken by count: an attacker's block is a
/// pattern of how many of each blocker class block it, attackers of one
/// class carry patterns in a fixed order so a permutation of them is not
/// declared twice, and a class's first blockers are the ones declared.
/// The order: no block when nothing requires one, a maximal spread, then
/// every declaration by number of blockers ascending and, within that,
/// the most even placements first, the biggest attackers taking theirs
/// first: a wide board's prefix then holds the single blocks and the
/// small multiple blocks a defender chooses among, with the spread
/// standing for blocking everything, before the mass blocks it never
/// would. Each declaration is built once. Returns false only when a
/// valid bounded prefix omitted further declarations.
pub(super) fn block_assignments<F: FnMut(Vec<(AnalysisHandle, AnalysisHandle)>)>(
    options: &[BlockOption<'_>],
    attackers: &[Attacker],
    limit: usize,
    mut emit: F,
) -> bool {
    let _span = crate::state::profile::span("block_assignments");
    let classes = block_classes(options);
    let mut emitted = 0;
    let mut push = |assignments: Vec<(AnalysisHandle, AnalysisHandle)>| {
        if emitted == limit {
            return false;
        }
        emit(assignments);
        emitted += 1;
        true
    };
    if classes.iter().all(|class| !class.required) && !push(Vec::new()) {
        return false;
    }
    // A maximal spread block uses only production-offered pairs. It is a
    // search seed, not a substitute for production assignment validation.
    // Its pairs are in the order every declaration here is built in, class
    // by class, so the enumeration recognizes it when it reaches it.
    let mut covered = smallvec::SmallVec::<[AnalysisHandle; 16]>::new();
    let mut spread = Vec::with_capacity(attackers.len().min(options.len()));
    for class in &classes {
        for member in &class.members {
            let attacker = attackers
                .iter()
                .map(|attacker| attacker.handle)
                .find(|attacker| class.attackers.contains(attacker) && !covered.contains(attacker))
                .or_else(|| {
                    class
                        .required
                        .then(|| class.attackers.first().copied())
                        .flatten()
                });
            if let Some(attacker) = attacker {
                if !covered.contains(&attacker) {
                    covered.push(attacker);
                }
                spread.push((*member, attacker));
            }
        }
    }
    if !push(spread.clone()) {
        return false;
    }
    // Attackers by class, in the order given: the first of a class carries
    // the largest pattern.
    let mut groups: smallvec::SmallVec<[smallvec::SmallVec<[usize; 8]>; 8]> =
        smallvec::SmallVec::new();
    let mut keys: smallvec::SmallVec<[Option<vizier_core::Hash256>; 8]> =
        smallvec::SmallVec::new();
    for (index, attacker) in attackers.iter().enumerate() {
        if let Some(group) = keys
            .iter()
            .position(|key| key.is_some() && *key == attacker.class)
        {
            groups[group].push(index);
        } else {
            keys.push(attacker.class);
            let mut g = smallvec::SmallVec::new();
            g.push(index);
            groups.push(g);
        }
    }
    let members: smallvec::SmallVec<[usize; 16]> = groups.iter().flatten().copied().collect();
    let group_starts: smallvec::SmallVec<[bool; 16]> = groups
        .iter()
        .flat_map(|group| group.iter().enumerate().map(|(index, _)| index == 0))
        .collect();
    let most: usize = classes.iter().map(|class| class.members.len()).sum();
    let least: usize = classes
        .iter()
        .filter(|class| class.required)
        .map(|class| class.members.len())
        .sum();
    let num_classes = classes.len();
    let mut patterns: smallvec::SmallVec<[smallvec::SmallVec<[usize; 8]>; 16]> =
        (0..attackers.len())
            .map(|_| smallvec::smallvec![0_usize; num_classes])
            .collect();
    let mut scratch: smallvec::SmallVec<[Scratch; 16]> = (0..attackers.len())
        .map(|_| Scratch {
            pattern: smallvec::smallvec![0; num_classes],
            allowed: smallvec::smallvec![0; num_classes],
        })
        .collect();
    let mut taken: smallvec::SmallVec<[usize; 8]> = smallvec::smallvec![0; num_classes];
    let mut declare = |patterns: &[smallvec::SmallVec<[usize; 8]>]| -> bool {
        taken.fill(0);
        // Class by class, so the pairs come in one order whatever the
        // patterns: the spread is then a plain comparison away.
        let mut assignments = Vec::with_capacity(most);
        for (class, blockers) in classes.iter().enumerate() {
            for (attacker, pattern) in attackers.iter().zip(patterns) {
                let start = taken[class];
                taken[class] += pattern[class];
                assignments.extend(
                    blockers.members[start..taken[class]]
                        .iter()
                        .map(|blocker| (*blocker, attacker.handle)),
                );
            }
        }
        if assignments.is_empty() || assignments == spread {
            return true;
        }
        push(assignments)
    };
    let mut budget: smallvec::SmallVec<[usize; 8]> = smallvec::SmallVec::with_capacity(num_classes);
    for total in least.max(1)..=most {
        budget.clear();
        budget.extend(classes.iter().map(|class| class.members.len()));
        let placed = place_patterns(
            &Placement {
                classes: &classes,
                attackers,
                members: &members,
                group_starts: &group_starts,
            },
            0,
            total,
            &mut budget,
            &mut patterns,
            &mut scratch,
            &mut declare,
        );
        if !placed {
            return false;
        }
    }
    true
}

/// What a placement of block patterns is drawn from.
struct Placement<'a> {
    classes: &'a [BlockClass<'a>],
    attackers: &'a [Attacker],
    /// Attacker indexes grouped by class, each group contiguous.
    members: &'a [usize],
    /// Whether the member at that position starts its class.
    group_starts: &'a [bool],
}

/// One placement level's working space, kept across the levels it revisits.
struct Scratch {
    pattern: smallvec::SmallVec<[usize; 8]>,
    allowed: smallvec::SmallVec<[usize; 8]>,
}

/// Every way `placement.members[at..]` can carry patterns using `remaining`
/// blockers from `budget`, each pattern no larger than the pattern before
/// it in its class, the most even placements first; false as soon as
/// `declare` declines one.
fn place_patterns(
    placement: &Placement<'_>,
    at: usize,
    remaining: usize,
    budget: &mut [usize],
    patterns: &mut [smallvec::SmallVec<[usize; 8]>],
    scratch: &mut [Scratch],
    declare: &mut impl FnMut(&[smallvec::SmallVec<[usize; 8]>]) -> bool,
) -> bool {
    if at == placement.members.len() {
        let required_left = placement
            .classes
            .iter()
            .zip(budget.iter())
            .any(|(class, left)| class.required && *left > 0);
        return remaining > 0 || required_left || declare(patterns);
    }
    let attacker = placement.members[at];
    let handle = placement.attackers[attacker].handle;
    let starts = placement.group_starts[at];
    let previous = if starts {
        None
    } else {
        Some(placement.members[at - 1])
    };
    let ceiling_total = previous.map_or(remaining, |previous| patterns[previous].iter().sum());
    let (level, rest) = scratch.split_at_mut(1);
    let Scratch {
        pattern: level_pattern,
        allowed: level_allowed,
    } = &mut level[0];
    for (class, blockers) in placement.classes.iter().enumerate() {
        level_allowed[class] = if blockers.attackers.contains(&handle) {
            let ceiling = previous.map_or(usize::MAX, |previous| patterns[previous][class]);
            budget[class].min(ceiling)
        } else {
            0
        };
    }
    // The even share first, then one blocker either side of it and so on
    // outward: the placements a defender would consider before the ones
    // that pile everything on one attacker.
    let most = ceiling_total.min(remaining);
    let left = placement.members.len() - at;
    let even = remaining.div_ceil(left).min(most);
    let sizes = (0..=most).map(|step| {
        let below = even.checked_sub(step.div_ceil(2)).filter(|_| step % 2 == 1);
        let above = (even + step / 2).min(most);
        if step == 0 {
            even
        } else if let Some(below) = below {
            below
        } else {
            above
        }
    });
    let mut tried: smallvec::SmallVec<[bool; 32]> = smallvec::smallvec![false; most + 1];
    for size in sizes {
        if std::mem::replace(&mut tried[size], true) {
            continue;
        }
        level_pattern.fill(0);
        let mut keep = |pattern: &[usize]| -> bool {
            if let Some(previous) = previous {
                // Within a class, patterns descend: the same size compares
                // by counts so a permutation is never declared twice.
                let previous = &patterns[previous];
                let previous_size: usize = previous.iter().sum();
                if pattern.iter().sum::<usize>() == previous_size && pattern > previous.as_slice() {
                    return true;
                }
            }
            patterns[attacker].copy_from_slice(pattern);
            for (class, count) in pattern.iter().enumerate() {
                budget[class] -= count;
            }
            let kept = place_patterns(
                placement,
                at + 1,
                remaining - size,
                budget,
                patterns,
                rest,
                declare,
            );
            for (class, count) in pattern.iter().enumerate() {
                budget[class] += count;
            }
            kept
        };
        if size == 0 {
            if !keep(level_pattern) {
                return false;
            }
            continue;
        }
        if !distribute(level_allowed, 0, size, level_pattern, &mut keep) {
            return false;
        }
    }
    patterns[attacker].fill(0);
    true
}

/// Every way to distribute `remaining` over `capacities[index..]`, the
/// first taking the most; false as soon as `declare` declines one.
fn distribute(
    capacities: &[usize],
    index: usize,
    remaining: usize,
    counts: &mut [usize],
    declare: &mut impl FnMut(&[usize]) -> bool,
) -> bool {
    if index == capacities.len() {
        return remaining > 0 || declare(counts);
    }
    let rest: usize = capacities[index + 1..].iter().sum();
    let most = remaining.min(capacities[index]);
    let least = remaining.saturating_sub(rest);
    if least > most {
        return true;
    }
    for count in (least..=most).rev() {
        counts[index] = count;
        if !distribute(capacities, index + 1, remaining - count, counts, declare) {
            return false;
        }
    }
    counts[index] = 0;
    true
}

fn damage(
    context: &Context,
    offer: &ActionOffer,
    limit: usize,
    output: &mut Vec<SimulationActionKind>,
) -> Result<bool, SimulationError> {
    let visible_source = offer.source.ok_or(SimulationError::InvalidAction)?;
    let source = context.handle(visible_source)?;
    let power = *context
        .combat_damage_amounts
        .get(&visible_source)
        .ok_or(SimulationError::InvalidAction)?;
    // Each recipient with the lethal damage it must take before any damage
    // tramples over to a player, as the production validator requires.
    let mut recipients = offer
        .object_candidates
        .iter()
        .map(|card| {
            let lethal = context
                .lethal_damage
                .get(card)
                .copied()
                .ok_or(SimulationError::InvalidAction)?;
            Ok((SimulationTarget::Card(context.handle(*card)?), lethal))
        })
        .collect::<Result<Vec<_>, SimulationError>>()?;
    recipients.extend(
        offer
            .player_candidates
            .iter()
            .map(|player| (SimulationTarget::Player(*player), 0)),
    );
    recipients.sort();
    if recipients.is_empty() {
        return Err(SimulationError::InvalidAction);
    }
    let mut remaining = limit;
    let mut amounts = vec![0; recipients.len()];
    Ok(distributions(
        power,
        &mut amounts,
        0,
        &mut remaining,
        &mut |amounts| {
            let tramples = recipients.iter().zip(amounts).any(|((target, _), amount)| {
                matches!(target, SimulationTarget::Player(_)) && *amount > 0
            });
            let blockers_lethal =
                recipients
                    .iter()
                    .zip(amounts)
                    .all(|((target, lethal), amount)| {
                        matches!(target, SimulationTarget::Player(_)) || amount >= lethal
                    });
            if tramples && !blockers_lethal {
                return false;
            }
            output.push(SimulationActionKind::Damage(
                recipients
                    .iter()
                    .zip(amounts)
                    .map(|((target, _), amount)| SimulationDamage {
                        source,
                        target: target.clone(),
                        amount: *amount,
                    })
                    .collect(),
            ));
            true
        },
    ))
}

/// Emits each split of `remaining_power`, counting only the splits `emit`
/// accepts against the bound. False once the bound stops enumeration.
pub(super) fn distributions<F: FnMut(&[i64]) -> bool>(
    remaining_power: i64,
    amounts: &mut [i64],
    index: usize,
    remaining: &mut usize,
    emit: &mut F,
) -> bool {
    if index + 1 == amounts.len() {
        if *remaining == 0 {
            return false;
        }
        amounts[index] = remaining_power;
        if emit(amounts) {
            *remaining -= 1;
        }
        return true;
    }
    for amount in 0..=remaining_power {
        amounts[index] = amount;
        if !distributions(
            remaining_power - amount,
            amounts,
            index + 1,
            remaining,
            emit,
        ) {
            return false;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The attackers the options name, biggest first by handle order here,
    /// each a class of its own.
    fn attackers_of(options: &[BlockOption<'_>]) -> Vec<Attacker> {
        let mut handles = options
            .iter()
            .flat_map(|option| option.attackers.iter().copied())
            .collect::<Vec<_>>();
        handles.sort_unstable();
        handles.dedup();
        handles
            .into_iter()
            .map(|handle| Attacker {
                handle,
                class: None,
                power: 0,
            })
            .collect()
    }

    #[test]
    fn simulation_bounded_attacks_include_all_and_none() {
        let cards = (1..=20).map(AnalysisHandle).collect::<Vec<_>>();
        let mut choices = Vec::new();
        assert!(!card_subsets(&cards, 0, cards.len(), 8, |set| choices.push(set)));
        assert!(choices[0].is_empty());
        assert_eq!(choices[1], cards);
        let mut larger = Vec::new();
        assert!(!card_subsets(&cards, 0, cards.len(), 16, |set| larger.push(set)));
        assert_eq!(choices, larger[..choices.len()]);
    }

    #[test]
    fn class_subsets_declare_each_distinct_count_once_largest_first() {
        let classes = vec![
            vec![AnalysisHandle(1), AnalysisHandle(2)],
            vec![AnalysisHandle(3), AnalysisHandle(4)],
            vec![AnalysisHandle(5)],
        ];
        let mut declared = Vec::new();
        assert!(class_subsets(&classes, usize::MAX, |set| declared.push(set)));
        // Three classes of two, two and one: 3 * 3 * 2 count vectors.
        assert_eq!(declared.len(), 18);
        assert!(declared[0].is_empty());
        assert_eq!(declared[1], (1..=5).map(AnalysisHandle).collect::<Vec<_>>());
        let mut sizes = declared[2..].iter().map(Vec::len).collect::<Vec<_>>();
        assert!(sizes.windows(2).all(|pair| pair[0] >= pair[1]));
        sizes.dedup();
        assert_eq!(sizes, vec![4, 3, 2, 1]);
        let mut distinct = declared.clone();
        distinct.sort();
        distinct.dedup();
        assert_eq!(distinct.len(), 18);
        // Only the first members of a class are ever declared.
        assert!(
            declared.iter().all(|set| {
                !set.contains(&AnalysisHandle(2)) || set.contains(&AnalysisHandle(1))
            })
        );
        let mut bounded = Vec::new();
        assert!(!class_subsets(&classes, 4, |set| bounded.push(set)));
        assert_eq!(bounded, declared[..4]);
        // Singleton classes are the plain subsets.
        let singles = (1..=3)
            .map(|card| vec![AnalysisHandle(card)])
            .collect::<Vec<_>>();
        let mut plain = Vec::new();
        assert!(class_subsets(&singles, usize::MAX, |set| plain.push(set)));
        assert_eq!(plain.len(), 8);
        assert!(class_subsets(&[], usize::MAX, |set| assert!(
            set.is_empty()
        )));
    }

    #[test]
    fn simulation_bounded_blocks_include_maximal_spread() {
        let attackers = (100..110).map(AnalysisHandle).collect::<Vec<_>>();
        let options = (1..=10)
            .map(|id| BlockOption {
                blocker: AnalysisHandle(id),
                attackers: std::borrow::Cow::Borrowed(&attackers),
                required: false,
                class: None,
            })
            .collect::<Vec<_>>();
        let mut choices = Vec::new();
        assert!(!block_assignments(
            &options,
            &attackers_of(&options),
            8,
            |set| choices.push(set)
        ));
        assert!(choices[0].is_empty());
        assert_eq!(choices[1].len(), 10);
        let covered = choices[1]
            .iter()
            .map(|(_, attacker)| *attacker)
            .collect::<std::collections::BTreeSet<_>>();
        assert_eq!(covered.len(), 10);
        let mut larger = Vec::new();
        assert!(!block_assignments(
            &options,
            &attackers_of(&options),
            16,
            |set| larger.push(set)
        ));
        assert_eq!(choices, larger[..choices.len()]);
    }

    #[test]
    fn interchangeable_blockers_declare_by_count_and_never_twice() {
        let class = Some(vizier_core::Hash256([7; 32]));
        let attackers = vec![AnalysisHandle(100), AnalysisHandle(101)];
        let options = (1..=3)
            .map(|id| BlockOption {
                blocker: AnalysisHandle(id),
                attackers: std::borrow::Cow::Borrowed(&attackers),
                required: false,
                class,
            })
            .collect::<Vec<_>>();
        let mut choices = Vec::new();
        assert!(block_assignments(
            &options,
            &attackers_of(&options),
            usize::MAX,
            |set| choices.push(set)
        ));
        // Three interchangeable blockers over two attackers: how many on
        // each, at most three in all: (0..=3 on the first) by (the rest or
        // fewer on the second), 10 count pairs, none included.
        assert_eq!(choices.len(), 10);
        assert!(choices[0].is_empty());
        assert_eq!(choices[1].len(), 2);
        let mut distinct = choices.clone();
        distinct.sort();
        distinct.dedup();
        assert_eq!(distinct.len(), 10);
        // The first members block first: blocker 3 never blocks alone.
        assert!(choices.iter().all(|set| {
            !set.iter().any(|(blocker, _)| *blocker == AnalysisHandle(3))
                || set.iter().any(|(blocker, _)| *blocker == AnalysisHandle(1))
        }));
        // Every distinct blocker: eight assignments of three blockers to two
        // attackers and none, plus the two-blocker and one-blocker ones.
        let distinct_options = (1..=3)
            .map(|id| BlockOption {
                blocker: AnalysisHandle(id),
                attackers: std::borrow::Cow::Borrowed(&attackers),
                required: false,
                class: None,
            })
            .collect::<Vec<_>>();
        let mut plain = Vec::new();
        assert!(block_assignments(
            &distinct_options,
            &attackers_of(&distinct_options),
            usize::MAX,
            |set| plain.push(set)
        ));
        assert_eq!(plain.len(), 27);
    }

    #[test]
    fn interchangeable_attackers_are_blocked_by_pattern_not_by_name() {
        let blockers = Some(vizier_core::Hash256([1; 32]));
        let wurms = Some(vizier_core::Hash256([2; 32]));
        let attackers = vec![
            Attacker {
                handle: AnalysisHandle(100),
                class: wurms,
                power: 6,
            },
            Attacker {
                handle: AnalysisHandle(101),
                class: wurms,
                power: 6,
            },
        ];
        let options = (1..=2)
            .map(|id| BlockOption {
                blocker: AnalysisHandle(id),
                attackers: std::borrow::Cow::Owned(vec![AnalysisHandle(100), AnalysisHandle(101)]),
                required: false,
                class: blockers,
            })
            .collect::<Vec<_>>();
        let mut choices = Vec::new();
        assert!(block_assignments(&options, &attackers, usize::MAX, |set| {
            choices.push(set);
        }));
        // Two alike blockers on two alike attackers: none, one on one,
        // one on each, two on one. Which Wurm is which never matters.
        assert_eq!(choices.len(), 4);
        assert!(choices[0].is_empty());
        assert_eq!(choices[1].len(), 2);
        let doubled = choices
            .iter()
            .find(|set| set.len() == 2 && set[0].1 == set[1].1)
            .expect("both blockers on one attacker");
        assert_eq!(doubled[0].1, AnalysisHandle(100));
    }

    #[test]
    fn simulation_bounded_blocks_never_leave_a_required_blocker_home() {
        let lured = AnalysisHandle(100);
        let options = vec![
            BlockOption {
                blocker: AnalysisHandle(1),
                attackers: std::borrow::Cow::Owned(vec![lured]),
                required: true,
                class: None,
            },
            BlockOption {
                blocker: AnalysisHandle(2),
                attackers: std::borrow::Cow::Owned(vec![lured, AnalysisHandle(101)]),
                required: false,
                class: None,
            },
        ];
        let mut choices = Vec::new();
        assert!(block_assignments(
            &options,
            &attackers_of(&options),
            64,
            |set| choices.push(set)
        ));
        assert!(
            choices
                .iter()
                .all(|set| set.contains(&(AnalysisHandle(1), lured)))
        );
        assert_eq!(choices.len(), 3);
    }
}
