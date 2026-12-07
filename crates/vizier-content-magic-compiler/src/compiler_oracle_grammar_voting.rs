//! Decode controller-ordered ballots and bind each supported payoff to its option.

use oracle_ir_grammar::model::ir;
use vizier_rules::{RegionKind, VoteDomain};

use crate::compiler_voting::{VotingOutcome, VotingSelection, VotingSpec};
use crate::{EffectPrimitive, EffectRecipient, EffectSpec, NumberExpr, ResolutionNumberExpression};

use super::{Lowered, Source, is_source_entry, single_operation, target_move, tokens, unannounced};
use ir::{
    Ballot, Condition, EventZone, Expr, Instruction, KeywordAction, MovementDestination,
    ObjectFilter as Filter, ObjectKind, ObjectRef, ObjectSet, Operation, PlayerRef,
    PlayerRef::AbilityController, PlayerSet, PlayerSet::One, VoteOption, ZoneScope,
};

pub(super) fn lower(
    event: Option<&ir::EventSpec>,
    announcement: &ir::Announcement,
    body: &ir::Program,
    source: Source<'_>,
) -> Option<Lowered> {
    if !unannounced(announcement) || event.is_some_and(|event| !is_source_entry(event)) {
        return None;
    }
    let (first, payoffs) = body.instructions.split_first()?;
    let ballot = controller_ordered_ballot(first)?;
    match ballot {
        Ballot::Words(words) => {
            let [first, second] = words.as_slice() else {
                return None;
            };
            let domain = VoteDomain::Named(vec![
                first.to_ascii_lowercase(),
                second.to_ascii_lowercase(),
            ]);
            let (outcome, per_ballot) = match majority_payoff(first, second, payoffs) {
                Some(outcome) => (outcome, false),
                None => (per_ballot_payoff(first, second, payoffs, source)?, true),
            };
            crate::compiler_voting::binding(
                VotingSpec {
                    domain,
                    selection: None,
                    outcome,
                },
                event.is_some(),
                per_ballot,
            )
        }
        Ballot::Objects(_) | Ballot::GraveyardCards(_) => {
            let (selection, destination) = move_winners(ballot, payoffs)?;
            crate::compiler_voting::binding(
                VotingSpec {
                    domain: VoteDomain::Objects,
                    selection: Some(selection),
                    outcome: VotingOutcome::Move(destination),
                },
                event.is_some(),
                false,
            )
        }
        Ballot::Colors(colors) => {
            let spec = color_protection(colors, payoffs)?;
            crate::compiler_voting::binding(spec, event.is_some(), false)
        }
        Ballot::Players(_) | Ballot::UpToOne(_) => None,
    }
}

fn color_protection(colors: &[ir::ManaColor], payoffs: &[Instruction]) -> Option<VotingSpec> {
    let [
        Instruction::Effect {
            operation:
                Operation::CreateContinuousEffect {
                    source: ObjectRef::Source,
                    affected: ir::EffectSubjects::Objects(ObjectSet::One(ObjectRef::Source)),
                    changes,
                    duration: ir::Duration::Indefinite,
                    evaluation: ir::EffectEvaluation::Snapshot,
                },
            ..
        },
    ] = payoffs
    else {
        return None;
    };
    let [ir::Change::GrantKeyword(ir::Keyword::Protection(quality))] = changes.as_slice() else {
        return None;
    };
    if !matches!(quality.as_ref(), ir::Protection::EachWinningColor) {
        return None;
    }
    let mut mask = 0;
    for color in colors {
        let bit = super::color(color)?.runtime_bit();
        if bit == 0 || mask & bit != 0 {
            return None;
        }
        mask |= bit;
    }
    Some(VotingSpec {
        domain: VoteDomain::Colors(mask),
        selection: None,
        outcome: VotingOutcome::Protection,
    })
}

fn controller_ordered_ballot(instruction: &Instruction) -> Option<&Ballot> {
    let Instruction::ForEachPlayer {
        players: PlayerSet::All,
        binding,
        starting_with: Some(AbilityController),
        in_chosen_direction: false,
        body,
    } = instruction
    else {
        return None;
    };
    let Operation::Vote {
        actor: One(PlayerRef::Bound(voter)),
        ballot,
        secret: false,
    } = single_operation(body)?
    else {
        return None;
    };
    (voter.0 == binding.0).then_some(ballot)
}

fn majority_payoff(first: &str, second: &str, payoffs: &[Instruction]) -> Option<VotingOutcome> {
    let [first_branch, second_branch] = payoffs else {
        return None;
    };
    let Operation::Keyword {
        actor: One(AbilityController),
        action: KeywordAction::TakeExtraTurn { times: None },
    } = majority_branch(first_branch, first, false)?
    else {
        return None;
    };
    let Operation::Draw {
        players: One(AbilityController),
        amount: Expr::Constant(count),
    } = majority_branch(second_branch, second, true)?
    else {
        return None;
    };
    let count = super::spell_program::bounded_count(*count)?;
    Some(VotingOutcome::Branches {
        first: vec![EffectSpec::GrantExtraTurn],
        second: vec![EffectSpec::Primitive(EffectPrimitive::Draw {
            count: NumberExpr::Constant(i64::from(count)),
            recipient: EffectRecipient::AbilityController,
        })],
    })
}

fn majority_branch<'a>(
    instruction: &'a Instruction,
    word: &str,
    ties: bool,
) -> Option<&'a Operation> {
    let Instruction::If {
        condition:
            Condition::MostVotes {
                option: VoteOption::Word(option),
                tied,
            },
        then,
        otherwise,
    } = instruction
    else {
        return None;
    };
    if *tied != ties || !option.eq_ignore_ascii_case(word) || !otherwise.instructions.is_empty() {
        return None;
    }
    single_operation(then)
}

fn per_ballot_payoff(
    first: &str,
    second: &str,
    payoffs: &[Instruction],
    source: Source<'_>,
) -> Option<VotingOutcome> {
    if let Some(outcome) = extra_turns_and_control(first, second, payoffs) {
        return Some(outcome);
    }
    let [
        Instruction::Effect {
            operation: first_effect,
            ..
        },
        Instruction::Effect {
            operation: second_effect,
            ..
        },
    ] = payoffs
    else {
        return None;
    };
    if let Some(outcome) = opponent_resources(first, second, first_effect, second_effect) {
        return Some(outcome);
    }
    Some(VotingOutcome::PerVote {
        first: vec![per_vote_effect(first, first_effect, source)?],
        second: vec![per_vote_effect(second, second_effect, source)?],
    })
}

fn extra_turns_and_control(
    first: &str,
    second: &str,
    payoffs: &[Instruction],
) -> Option<VotingOutcome> {
    let [
        Instruction::Effect {
            operation:
                Operation::Keyword {
                    actor: One(AbilityController),
                    action: KeywordAction::TakeExtraTurn { times: Some(turns) },
                },
            ..
        },
        Instruction::ForEachPlayer {
            players:
                PlayerSet::Matching {
                    binding: tested,
                    condition,
                },
            binding: voter,
            starting_with: None,
            in_chosen_direction: false,
            body,
        },
        Instruction::Effect {
            operation:
                Operation::CreateContinuousEffect {
                    affected: ir::EffectSubjects::Objects(ObjectSet::Selected(selected)),
                    changes,
                    duration: ir::Duration::Indefinite,
                    evaluation: ir::EffectEvaluation::Snapshot,
                    source: ObjectRef::Source,
                },
            ..
        },
        Instruction::Effect {
            operation:
                Operation::Move {
                    objects: ObjectSet::One(ObjectRef::Source),
                    destination:
                        MovementDestination::Exile {
                            arrival,
                            visibility: ir::ExileVisibility::FaceUp,
                        },
                    qualifiers,
                },
            ..
        },
    ] = payoffs
    else {
        return None;
    };
    if !votes(turns, first)
        || !matches!(condition.as_ref(), Condition::VotedFor {
            player: PlayerRef::Bound(player), option: VoteOption::Word(option),
        } if player.0 == tested.0 && option.eq_ignore_ascii_case(second))
        || !matches!(
            changes.as_slice(),
            [ir::Change::SetController(AbilityController)]
        )
        || !qualifiers.is_empty()
        || !arrival.states.is_empty()
        || !arrival.counters.is_empty()
    {
        return None;
    }
    let [
        Instruction::Effect {
            operation:
                Operation::ChooseObjects {
                    player: AbilityController,
                    objects,
                    count: ir::Count::AsManyAsCan(Expr::Constant(1)),
                    constraints,
                },
            result,
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if result.0 != selected.0
        || !constraints.is_empty()
        || !matches!(objects.battlefield_filter(), Some(Filter::OwnedBy(One(PlayerRef::Bound(owner)))) if owner.0 == voter.0)
    {
        return None;
    }
    Some(VotingOutcome::VoterTurnsControl {
        selection: VotingSelection {
            region: RegionKind::Battlefield,
            types: Vec::new(),
            excluded: Vec::new(),
            not_controller: false,
        },
        exile_source: true,
    })
}

fn per_vote_effect(word: &str, operation: &Operation, source: Source<'_>) -> Option<EffectSpec> {
    if let Operation::PutCounters { placements } = operation {
        let [
            ir::CounterPlacement {
                kind,
                recipients: ir::Recipients::Objects(ObjectSet::One(ObjectRef::Source)),
                amount,
                selection: None,
            },
        ] = placements.as_slice()
        else {
            return None;
        };
        return Some(EffectSpec::ChangeSourceCounters {
            counter: super::permanents::counter(kind)?,
            amount: ResolutionNumberExpression::Constant(vote_multiple(amount, word)?),
            maximum: None,
        });
    }
    if let Operation::GainLife {
        players: One(AbilityController),
        amount,
    } = operation
    {
        return Some(EffectSpec::Primitive(EffectPrimitive::LifeGain {
            amount: NumberExpr::Constant(vote_multiple(amount, word)?),
            recipient: EffectRecipient::AbilityController,
        }));
    }
    let (
        ir::TokenSpec {
            amount,
            words: ir::TokenWords::CreatingEffect,
            recipe: ir::TokenRecipe::Defined(definition),
        },
        false,
    ) = tokens::token_batch(operation)?
    else {
        return None;
    };
    let token = tokens::creature(definition, source.clause)?;
    Some(EffectSpec::CreateToken {
        count: ResolutionNumberExpression::Constant(vote_multiple(amount, word)?),
        token,
    })
}

fn votes(amount: &Expr, word: &str) -> bool {
    matches!(amount, Expr::Votes(VoteOption::Word(option)) if option.eq_ignore_ascii_case(word))
}

fn vote_multiple(amount: &Expr, word: &str) -> Option<i64> {
    if votes(amount, word) {
        return Some(1);
    }
    let Expr::Multiply(left, right) = amount else {
        return None;
    };
    let ((Expr::Constant(count), ballot) | (ballot, Expr::Constant(count))) =
        (left.as_ref(), right.as_ref())
    else {
        return None;
    };
    (votes(ballot, word) && super::spell_program::bounded_count(*count).is_some()).then_some(*count)
}

fn opponent_resources(
    first: &str,
    second: &str,
    sacrifice: &Operation,
    discard: &Operation,
) -> Option<VotingOutcome> {
    let Operation::Sacrifice {
        players: PlayerSet::OpponentsOf(AbilityController),
        objects,
        choose: Some(ir::Count::AsManyAsCan(amount)),
    } = sacrifice
    else {
        return None;
    };
    let Operation::Discard {
        players: PlayerSet::OpponentsOf(AbilityController),
        amount: discarded,
        random: false,
    } = discard
    else {
        return None;
    };
    if !votes(amount, first) || !votes(discarded, second) {
        return None;
    }
    Some(VotingOutcome::OpponentResources {
        selection: VotingSelection {
            region: RegionKind::Battlefield,
            types: vec![target_move::type_filter(objects.battlefield_filter()?)?],
            excluded: Vec::new(),
            not_controller: false,
        },
    })
}

fn move_winners(ballot: &Ballot, payoffs: &[Instruction]) -> Option<(VotingSelection, RegionKind)> {
    let [
        Instruction::Effect {
            operation:
                Operation::Move {
                    objects,
                    destination,
                    qualifiers,
                },
            ..
        },
    ] = payoffs
    else {
        return None;
    };
    if !qualifiers.is_empty() {
        return None;
    }
    match (ballot, objects, destination) {
        (
            Ballot::Objects(candidates),
            objects,
            MovementDestination::Exile {
                visibility: ir::ExileVisibility::FaceUp,
                arrival,
            },
        ) if arrival.counters.is_empty()
            && arrival.states.is_empty()
            && matches!(
                objects.battlefield_filter(),
                Some(Filter::State(ir::ObjectState::MostVotes))
            ) =>
        {
            let Filter::AllOf(filters) = candidates.battlefield_filter()? else {
                return None;
            };
            let ([
                Filter::Not(excluded),
                Filter::ControlledBy(PlayerSet::OthersThan(AbilityController)),
            ]
            | [
                Filter::ControlledBy(PlayerSet::OthersThan(AbilityController)),
                Filter::Not(excluded),
            ]) = filters.as_slice()
            else {
                return None;
            };
            Some((
                VotingSelection {
                    region: RegionKind::Battlefield,
                    types: Vec::new(),
                    excluded: vec![target_move::type_filter(excluded)?],
                    not_controller: true,
                },
                RegionKind::Exile,
            ))
        }
        (
            Ballot::GraveyardCards(Filter::AllOf(filters)),
            ObjectSet::Zone {
                scope:
                    ZoneScope::Players {
                        players: PlayerSet::All,
                        zone: EventZone::Graveyard,
                    },
                kind: ObjectKind::Card,
                filter: Filter::State(ir::ObjectState::MostVotes),
            },
            MovementDestination::OwnersHand(arrival),
        ) if arrival.counters.is_empty() && arrival.states.is_empty() => {
            let ([types @ Filter::AnyOf(_), Filter::InZone(zone)]
            | [Filter::InZone(zone), types @ Filter::AnyOf(_)]) = filters.as_slice()
            else {
                return None;
            };
            if !matches!(
                zone,
                ZoneScope::Players {
                    players: One(AbilityController),
                    zone: EventZone::Graveyard
                }
            ) {
                return None;
            }
            Some((
                VotingSelection {
                    region: RegionKind::Graveyard,
                    types: target_move::permanent_type_alternatives(types)?,
                    excluded: Vec::new(),
                    not_controller: false,
                },
                RegionKind::Hand,
            ))
        }
        _ => None,
    }
}
