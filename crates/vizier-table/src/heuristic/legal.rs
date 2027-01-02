//! An answer of the right form to any prompt, without judgement.

use std::collections::{BTreeMap, BTreeSet};

use magic_table_proto::decision::{
    AmountAssignment, ArrangeBucketPick, AttackPick, BlockPick, CombatDamageSourceSpec,
    SourceDamageSplit, TargetRelationRule, TargetSlotPick,
};
use magic_table_proto::{
    AmountReceiverSpec, AnswerSpec, ArrangeBucketSpec, AttackTargetRef, AttackerConstraint,
    AttackerSpec, BlockerSpec, ChoiceId, DecisionPrompt, LookedCard, ManaAnswer, ManaTapStep,
    ModeOption, ObjHandle, PromptSpec, SeatId, SeatObservation, SelectionConstraint, TargetOption,
    TargetRef, TargetSlotSpec, ValueDomain, ValuePick,
};

const fn size(value: u32) -> usize {
    value as usize
}

/// `items` from the place `shift` on, around the end.
fn turned<T>(items: &[T], shift: usize) -> impl Iterator<Item = &T> {
    let start = if items.is_empty() {
        0
    } else {
        shift % items.len()
    };
    items[start..].iter().chain(&items[..start])
}

/// An answer within the limits that the prompt tells. Another `shift` gives
/// another answer where the prompt has one.
pub(super) fn answer(
    prompt: &DecisionPrompt,
    observation: Option<&SeatObservation>,
    shift: usize,
) -> AnswerSpec {
    match &prompt.spec {
        PromptSpec::SelectAction { options } => AnswerSpec::Choose {
            choice_id: turned(options, shift).next().map_or_else(
                || ChoiceId(String::new()),
                |option| option.choice_id.clone(),
            ),
        },
        PromptSpec::SelectModes {
            modes,
            min_total,
            budget,
            ..
        } => AnswerSpec::Modes {
            picks: modes_within(modes, size(*min_total), *budget, shift),
        },
        PromptSpec::ChooseNumber { variables } => AnswerSpec::Numbers {
            values: variables
                .iter()
                .map(|variable| {
                    let more = i32::try_from(shift).unwrap_or(i32::MAX);
                    let (low, high) = (variable.min, variable.max.max(variable.min));
                    let value = match (variable.suggested, shift) {
                        (Some(value), 0) => value,
                        _ => low.saturating_add(more),
                    };
                    value.clamp(low, high)
                })
                .collect(),
        },
        PromptSpec::SelectTargets { slots, relations } => {
            let place = |slot: &TargetSlotSpec, option: &TargetOption| {
                let count = slot.candidates.len().max(1);
                let at = slot
                    .candidates
                    .iter()
                    .position(|candidate| candidate == option)
                    .unwrap_or(0);
                let own = option.target
                    == TargetRef::Player {
                        seat: prompt.affected_seat,
                    };
                let turned = (at + count - shift % count) % count;
                -i32::try_from(turned).unwrap_or(i32::MAX) - if own { 10_000 } else { 0 }
            };
            targets(slots, relations, observation, |slot| slot.min, place)
        }
        PromptSpec::AssignAmounts {
            receivers,
            min_total,
            ..
        } => amounts(receivers, *min_total, shift),
        PromptSpec::PayMana {
            can_confirm_auto,
            pip_options,
            sources,
            ..
        } => {
            let pip = turned(pip_options, shift).next();
            let source = turned(sources, shift).next();
            AnswerSpec::Mana(match (pip, source) {
                (Some(pip), _) if !can_confirm_auto => ManaAnswer::ChoosePip {
                    choice_id: pip.choice_id.clone(),
                },
                (None, Some(source)) if !can_confirm_auto => ManaAnswer::ActivateSources {
                    steps: vec![ManaTapStep {
                        source_handle: source.source_handle,
                        ability_ordinal: source.ability_ordinal,
                        chosen_color: source.produces.first().cloned(),
                    }],
                },
                _ => ManaAnswer::ConfirmAuto,
            })
        }
        PromptSpec::SelectObjects {
            candidates,
            constraint,
            fail_to_find_allowed,
        } => {
            // Only the engine knows what an unlisted constraint adds up to,
            // so take one more object each time.
            let (start, count) = match constraint {
                SelectionConstraint::Count { min, .. } => (shift, size(*min)),
                SelectionConstraint::Aggregate { .. }
                | SelectionConstraint::EngineValidated { .. } => {
                    (0, usize::from(!fail_to_find_allowed) + shift)
                }
            };
            AnswerSpec::Objects {
                choice_ids: turned(candidates, start)
                    .take(count)
                    .map(|candidate| candidate.choice_id.clone())
                    .collect(),
            }
        }
        PromptSpec::ArrangeCards {
            cards,
            buckets,
            partition_all,
        } => arranged(cards, buckets, *partition_all, shift),
        PromptSpec::OrderObjects { items, .. } => AnswerSpec::Order {
            choice_ids: turned(items, shift)
                .map(|item| item.choice_id.clone())
                .collect(),
        },
        PromptSpec::DeclareAttackers { attackers, .. } => AnswerSpec::Attackers {
            attacks: attackers
                .iter()
                .filter(|attacker| shift == 0 && attacker.must_attack)
                .filter_map(|attacker| {
                    Some(AttackPick {
                        attacker: attacker.attacker,
                        target: attack_targets(attacker).next()?,
                    })
                })
                .collect(),
            bands: Vec::new(),
        },
        PromptSpec::DeclareBlockers {
            blockers,
            attacker_constraints,
        } => blocks(
            blockers,
            attacker_constraints,
            |_| 1,
            |blocker, open| {
                let blocks = blocker.must_block && shift != 1;
                blocks.then(|| turned(open, shift).next().copied())?
            },
        ),
        PromptSpec::AssignCombatDamage { sources } => AnswerSpec::CombatDamage {
            sources: sources.iter().map(split).collect(),
        },
        PromptSpec::ChooseValue {
            domain, options, ..
        } => AnswerSpec::Value {
            choice: turned(options, shift).next().map_or_else(
                || ValuePick::Text {
                    value: any_value(*domain).to_owned(),
                },
                |option| ValuePick::ChoiceId {
                    choice_id: option.choice_id.clone(),
                },
            ),
        },
        PromptSpec::MatchControl {
            control_kind,
            details,
        } => AnswerSpec::MatchControl {
            details: match (control_kind.as_str(), details.get("current_main")) {
                // Keep the main deck between the games of a match.
                ("deck_partition", Some(main)) => serde_json::json!({ "main": main }),
                ("reply_loop_shortcut", _) => serde_json::json!({ "accepted": true }),
                _ => details.clone(),
            },
        },
    }
}

pub(super) fn modes_within(
    modes: &[ModeOption],
    count: usize,
    budget: Option<u32>,
    shift: usize,
) -> Vec<ChoiceId> {
    let mut spent = 0_u32;
    let mut picks = Vec::new();
    let offered = turned(modes, shift)
        .flat_map(|mode| (0..size(mode.max_picks).min(count)).map(move |_| mode));
    for mode in offered {
        let cost = spent.saturating_add(mode.weight.unwrap_or(0));
        if picks.len() < count && budget.is_none_or(|budget| cost <= budget) {
            spent = cost;
            picks.push(mode.choice_id.clone());
        }
    }
    picks
}

/// Gives each receiver its least amount, and what the total still lacks to
/// the first ones with room.
fn amounts(receivers: &[AmountReceiverSpec], min_total: u32, shift: usize) -> AnswerSpec {
    let least: u32 = receivers.iter().map(|receiver| receiver.min).sum();
    let mut left = min_total.saturating_sub(least);
    let mut assignments: Vec<_> = turned(receivers, shift)
        .map(|receiver| {
            let more = left.min(receiver.max.saturating_sub(receiver.min));
            left -= more;
            AmountAssignment {
                choice_id: receiver.choice_id.clone(),
                amount: receiver.min + more,
            }
        })
        .collect();
    let start = shift.checked_rem(receivers.len()).unwrap_or(0);
    assignments.rotate_right(start);
    AnswerSpec::Amounts { assignments }
}

fn arranged(
    cards: &[LookedCard],
    buckets: &[ArrangeBucketSpec],
    partition_all: bool,
    shift: usize,
) -> AnswerSpec {
    let mut left = turned(cards, shift).map(|card| card.handle);
    let mut picks: Vec<_> = buckets
        .iter()
        .map(|bucket| ArrangeBucketPick {
            bucket_id: bucket.bucket_id.clone(),
            cards: left.by_ref().take(size(bucket.min)).collect(),
        })
        .collect();
    if partition_all {
        for (pick, bucket) in picks.iter_mut().zip(buckets) {
            let room = size(bucket.max).saturating_sub(pick.cards.len());
            pick.cards.extend(left.by_ref().take(room));
        }
    }
    AnswerSpec::Arrange { buckets: picks }
}

/// Lethal damage to each receiver in order, and the rest to the last one that
/// can take it.
fn split(source: &CombatDamageSourceSpec) -> SourceDamageSplit {
    let mut amounts: Vec<u32> = source.receivers.iter().map(|to| to.min).collect();
    let mut left = source
        .total_damage
        .saturating_sub(amounts.iter().copied().sum());
    for (amount, receiver) in amounts.iter_mut().zip(&source.receivers) {
        let lethal = receiver.lethal_hint.unwrap_or(receiver.min);
        let more = lethal.min(receiver.max).saturating_sub(*amount).min(left);
        *amount += more;
        left -= more;
    }
    for (amount, receiver) in amounts.iter_mut().zip(&source.receivers).rev() {
        let more = receiver.max.saturating_sub(*amount).min(left);
        *amount += more;
        left -= more;
    }
    SourceDamageSplit {
        source: source.source,
        assignments: source
            .receivers
            .iter()
            .map(|receiver| receiver.target)
            .zip(amounts)
            .collect(),
    }
}

const fn any_value(domain: ValueDomain) -> &'static str {
    match domain {
        ValueDomain::Color | ValueDomain::ManaColor => "W",
        ValueDomain::BasicLandType | ValueDomain::CardName => "Island",
        ValueDomain::CreatureType => "Human",
        ValueDomain::CardType => "Creature",
        ValueDomain::CounterType => "+1/+1",
        ValueDomain::DungeonRoom | ValueDomain::PileIndex => "0",
        ValueDomain::OddOrEven => "odd",
        ValueDomain::CoinCall => "heads",
    }
}

/// What a creature may attack: only the targets it must attack, if it has
/// any.
pub(super) fn attack_targets(attacker: &AttackerSpec) -> impl Iterator<Item = AttackTargetRef> {
    let forced = attacker.targets.iter().any(|to| to.must_attack_target);
    attacker
        .targets
        .iter()
        .filter(move |to| to.must_attack_target || !forced)
        .map(|to| to.target)
}

/// One attacker for each blocker for which `choose` finds one among those
/// that more creatures can block. An attacker that stays with fewer blockers
/// than the prompt or `least` wants is not blocked at all.
pub(super) fn blocks(
    blockers: &[BlockerSpec],
    constraints: &[AttackerConstraint],
    least: impl Fn(ObjHandle) -> u32,
    choose: impl Fn(&BlockerSpec, &[ObjHandle]) -> Option<ObjHandle>,
) -> AnswerSpec {
    let constraint = |attacker: ObjHandle| {
        let of_attacker = |constraint: &&AttackerConstraint| constraint.attacker == attacker;
        constraints.iter().find(of_attacker)
    };
    let mut count: BTreeMap<ObjHandle, u32> = BTreeMap::new();
    let mut blocks = Vec::new();
    for blocker in blockers {
        let mut open = blocker.valid_attackers.clone();
        open.retain(|attacker| {
            let most = constraint(*attacker).and_then(|constraint| constraint.max_blockers);
            count.get(attacker).copied().unwrap_or(0) < most.unwrap_or(u32::MAX)
        });
        if let Some(attacker) = choose(blocker, &open) {
            *count.entry(attacker).or_default() += 1;
            blocks.push(BlockPick {
                blocker: blocker.blocker,
                attackers: vec![attacker],
            });
        }
    }
    blocks.retain(|block| {
        block.attackers.iter().all(|attacker| {
            let listed = constraint(*attacker).map_or(1, |it| it.min_blockers_if_blocked);
            count[attacker] >= listed.max(least(*attacker))
        })
    });
    AnswerSpec::Blockers { blocks }
}

/// Fills each slot with the `wanted` number of its candidates that `rank`
/// puts highest and the prompt's relations allow together.
pub(super) fn targets(
    slots: &[TargetSlotSpec],
    relations: &[TargetRelationRule],
    observation: Option<&SeatObservation>,
    wanted: impl Fn(&TargetSlotSpec) -> u32,
    rank: impl Fn(&TargetSlotSpec, &TargetOption) -> i32,
) -> AnswerSpec {
    let mut chosen: Vec<(u16, TargetRef)> = Vec::new();
    let picks = slots
        .iter()
        .map(|slot| {
            let id = slot.slot_id;
            let apart = |other: u16| {
                relations.iter().any(|relation| match relation {
                    TargetRelationRule::DistinctAcrossSlots { slots } => {
                        slots.contains(&id) && slots.contains(&other)
                    }
                    TargetRelationRule::OnePerController { .. }
                    | TargetRelationRule::EngineValidated { .. } => false,
                })
            };
            let one_each = relations.iter().any(|relation| {
                matches!(relation, TargetRelationRule::OnePerController { slot_id } if *slot_id == id)
            });
            let mut candidates: Vec<_> = slot.candidates.iter().collect();
            candidates.sort_by_key(|option| std::cmp::Reverse(rank(slot, option)));
            let mut controllers: BTreeSet<SeatId> = BTreeSet::new();
            let mut picks = Vec::new();
            for option in candidates {
                let taken = chosen
                    .iter()
                    .any(|&(other, target)| target == option.target && (other == id || apart(other)));
                if picks.len() >= size(wanted(slot)) || taken {
                    continue;
                }
                if one_each
                    && let Some(seat) = controller(observation, option.target)
                    && !controllers.insert(seat)
                {
                    continue;
                }
                chosen.push((id, option.target));
                picks.push(option.choice_id.clone());
            }
            TargetSlotPick { slot_id: id, picks }
        })
        .collect();
    AnswerSpec::Targets { slots: picks }
}

fn controller(observation: Option<&SeatObservation>, target: TargetRef) -> Option<SeatId> {
    let handle = match target {
        TargetRef::Player { seat } => return Some(seat),
        TargetRef::Object { handle } => handle,
    };
    let observation = observation?;
    let permanents = observation
        .players
        .iter()
        .flat_map(|player| &player.battlefield)
        .map(|permanent| (permanent.handle, permanent.controller));
    let stack = observation
        .stack
        .iter()
        .map(|item| (item.handle, item.controller));
    permanents
        .chain(stack)
        .find(|&(object, _)| object == handle)
        .map(|(_, controller)| controller)
}
