//! Ordering on the first creation by a player this turn. The uncommitted
//! plan and its replay both take the choices from the count-rule cursor.
//! Declining leaves the original event intact. Once it happens, the turn
//! fact belongs to the creator, even if the attachment changes hands.
#![forbid(clippy::wildcard_enum_match_arm)]

use super::{
    Applicable, BoundaryPlan, CountRules, EngineFault, InFlightAction, InFlightSubject, MagicEngine,
    MagicEventKind, ObjectId, ObjectReference, ObjectRole, PendingOrder, PendingReplacementOption,
    PlayerId, Question, RuleReplacementProposal, RuleReplacementSelection,
    RulesQuery, choice_of, options, order_answers, satisfies, stands,
};
use crate::game::evaluator::RuntimeQueries as _;
use crate::state::{HistoryFactKind, PlayerTally};
use vizier_content_magic::PermanentType;
use vizier_rules::{CountChange, CountEvent};

fn creator(event: &MagicEventKind) -> Option<PlayerId> {
    let MagicEventKind::ObjectCreated { object, .. } = event else {
        return None;
    };
    let ObjectRole::Permanent(permanent) = &object.role else {
        return None;
    };
    matches!(
        object.representation.card_like().map(|card| &card.substrate),
        Some(crate::state::CardSubstrate::Token { .. })
    ).then_some(permanent.base_controller)
}

fn available(query: RulesQuery<'_>, player: PlayerId, rule: &Applicable) -> bool {
    let CountChange::MayCopyAttached { creature } = rule.change else {
        return false;
    };
    if rule.controller != player {
        return false;
    }
    let Some(host) = query.attached_object(rule.source) else {
        return false;
    };
    query.object(host).is_some_and(|object| {
        matches!(&object.role, ObjectRole::Permanent(permanent) if !permanent.phased_out)
    }) && (!creature || query.object_has_permanent_type(
        &ObjectReference::Live(host),
        PermanentType::Creature,
    ) == Some(true))
}

/// Do not read the history or allocate a candidate list on the ordinary path.
fn question(rules: &CountRules, query: RulesQuery<'_>, player: PlayerId) -> Option<Question> {
    if !rules.rules.iter().any(|rule| available(query, player, rule))
        || crate::game::turn_history::this_turn(query).any(|fact| {
            matches!(fact, HistoryFactKind::Tallied {
                player: who,
                tally: PlayerTally::TokenCreated,
                ..
            } if *who == player)
        })
    {
        return None;
    }
    let mut sources = Vec::new();
    for rule in &rules.rules {
        let candidate = rule.event == CountEvent::Tokens
            && stands(query, rule.by, rule.controller, Some(player));
        if (candidate || available(query, player, rule))
            && !sources.iter().any(|(source, _)| *source == rule.source)
        {
            sources.push((rule.source, rule.change));
        }
    }
    Some(Question { chooser: player, sources })
}

fn asks(question: &Question) -> bool {
    question.sources.iter().any(|(_, change)| matches!(change, CountChange::MayCopyAttached { .. }))
}

/// If a single mandatory change remains, the planner can apply it itself.
fn wait(question: &Question) -> bool {
    asks(question) || question.sources.len() > 1
}

fn filtered(rules: &CountRules, source: ObjectId) -> Option<&Applicable> {
    rules.rules.iter().find(|rule| {
        rule.source == source && rule.event == CountEvent::Tokens && rule.predicate.is_some()
    })
}

/// Rebuild the next question after the creator chose one rule (616.1f).
/// A decline is available only when all remaining changes are optional.
fn apply(
    rules: &CountRules,
    question: &mut Question,
    answer: &RuleReplacementSelection,
) -> Result<(), EngineFault> {
    if !answer.is_valid() {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    if let Some(option) = answer.selected {
        let index = question.sources.iter().position(|(source, change)| {
            Some(*source) == option.source && choice_of(*change) == option.kind
        }).ok_or(EngineFault::InvalidInFlightChoices)?;
        question.sources.remove(index);
    } else if asks(question) && question.sources.iter().all(|(source, change)| {
        matches!(change, CountChange::MayCopyAttached { .. }) || filtered(rules, *source).is_some()
    }) {
        question.sources.clear();
    } else {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    Ok(())
}

impl CountRules {
    /// Select the changes for this one batch. Each replacement may be
    /// applied only once (614.5), including when another rule added tokens.
    pub(in crate::game) fn order_tokens(
        &mut self,
        engine: &MagicEngine,
        player: PlayerId,
        pending: &[MagicEventKind],
    ) -> Result<(), EngineFault> {
        let mut chosen = Vec::<ObjectId>::new();
        let cursor = crate::game::life_replacement::pending(engine);
        let mut defer = false;
        if !pending.iter().any(|event| creator(event) == Some(player))
            && let Some(mut next) = question(self, engine.rules_query(), player)
        {
            for answer in order_answers(cursor).filter(|answer| {
                matches!(answer.proposal, RuleReplacementProposal::TokenCreation { player: who, .. } if who == player)
            }) {
                if !wait(&next) {
                    return Err(EngineFault::InvalidInFlightChoices);
                }
                apply(self, &mut next, answer)?;
                if let Some(source) = answer.selected.and_then(|option| option.source) {
                    chosen.push(source);
                }
            }
            defer = wait(&next);
        }
        // Until the creator answers, build the proposal after the chosen
        // replacements only. It is never committed in this intermediate form.
        self.rules.retain(|rule| {
            (rule.event != CountEvent::FirstTokens && !defer) || chosen.contains(&rule.source)
        });
        if !chosen.is_empty() {
            self.rules.sort_by_key(|rule| chosen.iter().position(|source| *source == rule.source)
                .unwrap_or(usize::MAX));
        }
        Ok(())
    }
}

pub(super) fn pending<'a>(
    rules: &CountRules,
    query: RulesQuery<'_>,
    plan: &BoundaryPlan,
    answers: &mut std::iter::Peekable<impl Iterator<Item = &'a RuleReplacementSelection>>,
    occurrence: &mut u32,
    input: Option<ObjectId>,
    groups: &[(u32, Option<ObjectId>)],
) -> Result<Option<PendingOrder>, EngineFault> {
    if !rules.rules.iter().any(|rule| rule.event == CountEvent::FirstTokens) {
        return Ok(None);
    }
    let mut seen = smallvec::SmallVec::<[PlayerId; 4]>::new();
    let events = [&plan.before, &plan.middle, &plan.post_middle, &plan.after];
    for group in events {
        for (index, event) in group.iter().enumerate() {
            let Some(player) = creator(event) else { continue };
            if seen.contains(&player) {
                continue;
            }
            seen.push(player);
            let Some(mut next) = question(rules, query, player) else { continue };
            let mut additions = Vec::new();
            while wait(&next) {
                let proposal = RuleReplacementProposal::TokenCreation {
                    player, occurrence: *occurrence, input, groups: groups.to_vec(),
                };
                let Some(answer) = answers.peek().copied().filter(|answer| answer.proposal == proposal) else {
                    break;
                };
                answers.next();
                apply(rules, &mut next, answer)?;
                if let Some(source) = answer.selected.and_then(|option| option.source)
                    && let Some(rule) = rules.rules.iter().find(|rule| rule.source == source
                        && matches!(rule.event, CountEvent::Tokens | CountEvent::FirstTokens))
                {
                    additions.extend_from_slice(&rule.tokens);
                }
                *occurrence = occurrence.checked_add(1).ok_or(EngineFault::InvalidInFlightChoices)?;
            }
            if !wait(&next) {
                continue;
            }
            // One printed batch plus any additional kinds supplied by the
            // already applied rules. A later instruction is a separate event.
            let mut samples = Vec::new();
            for event in &group[index..] {
                if creator(event) != Some(player) {
                    break;
                }
                let MagicEventKind::ObjectCreated { object, .. } = event else { break };
                let Some(crate::state::CardSubstrate::Token { definition, .. }) =
                    object.representation.card_like().map(|card| &card.substrate) else { break };
                if samples.iter().any(|(seen, _)| seen == definition) {
                    continue;
                }
                if !samples.is_empty() && !additions.contains(definition) {
                    break;
                }
                samples.push((*definition, object));
            }
            let mut applicable = Vec::new();
            for (source, change) in next.sources {
                if let Some(rule) = filtered(rules, source) {
                    let mut found = false;
                    for (_, object) in &samples {
                        if query.with_prospective_created_permanent(object, |preview, id| {
                            satisfies(preview, rule, id)
                        })? {
                            found = true;
                            break;
                        }
                    }
                    if !found {
                        continue;
                    }
                }
                applicable.push((source, change));
            }
            if !applicable.is_empty() {
                let question = Question { chooser: player, sources: applicable };
                let proposal = RuleReplacementProposal::TokenCreation {
                    player, occurrence: *occurrence, input, groups: groups.to_vec(),
                };
                return Ok(Some(PendingOrder { proposal, options: options(&question)? }));
            }
        }
    }
    Ok(None)
}

/// Evaluated effects and requests use the same uncommitted token proposal
/// as the one-shot spell and trigger planners.
pub(in crate::game) fn evaluated(
    view: &MagicEngine,
    plan: &BoundaryPlan,
    input: Option<ObjectId>,
    groups: &[(u32, Option<ObjectId>)],
) -> Result<Option<PendingOrder>, EngineFault> {
    if !view.pack.runtime_index.has_first_token_rules()
        || ![&plan.before, &plan.middle, &plan.post_middle, &plan.after]
            .into_iter().flatten().any(|event| creator(event).is_some())
    {
        return Ok(None);
    }
    let query = view.rules_query();
    let rules = CountRules::gather(query)?;
    let cursor = crate::game::life_replacement::pending(view);
    let mut answers = order_answers(cursor).peekable();
    let result = pending(&rules, query, plan, &mut answers, &mut 0, input, groups)?;
    if answers.next().is_some() {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    Ok(result)
}

pub(in crate::game) fn validate(
    engine: &MagicEngine,
    cursor: &InFlightAction,
    player: PlayerId,
    occurrence: u32,
    offered: &[PendingReplacementOption],
) -> Result<(), EngineFault> {
    let invalid = EngineFault::InvalidInFlightChoices;
    let crate::game::in_flight::InFlightStage::ReplacementChoice {
        proposal: RuleReplacementProposal::TokenCreation { input, groups, .. }, ..
    } = &cursor.stage else {
        return Err(invalid);
    };
    let object = crate::game::life_replacement::pending_stack_object(engine).ok_or(invalid)?;
    let evaluated = cursor.subject == InFlightSubject::ResolutionAbility(object)
        && engine.rules_query().is_resolving_object(object)
        && cursor.evaluation.is_some();
    let ordinary = cursor.subject == InFlightSubject::TurnBoundary
        && cursor.evaluation.is_none() && input.is_none() && groups.is_empty();
    if (!ordinary && !evaluated) || cursor.decision_player != player
    {
        return Err(invalid);
    }
    if evaluated {
        crate::game::resolution_evaluation::validate(engine, cursor)?;
    }
    let rules = CountRules::gather(engine.rules_query())?;
    let mut next = question(&rules, engine.rules_query(), player).ok_or(invalid)?;
    let mut count = 0;
    for answer in order_answers(Some(cursor)) {
        let RuleReplacementProposal::TokenCreation {
            player: who, occurrence: index, input: selected, groups: ref choices,
        } = answer.proposal else {
            return Err(invalid);
        };
        if index != count || *input != selected || groups != choices {
            return Err(invalid);
        }
        if player == who {
            apply(&rules, &mut next, answer)?;
        }
        count = count.checked_add(1).ok_or(invalid)?;
    }
    if occurrence != count || !wait(&next) || offered.is_empty()
        || next.sources.iter().any(|(source, _)| {
            filtered(&rules, *source).is_none()
                && !offered.iter().any(|option| option.source == Some(*source))
        })
    {
        return Err(invalid);
    }
    // A recipient may use another arena order. Bind by source and kind.
    for (index, option) in offered.iter().enumerate() {
        if usize::try_from(option.id).ok() != Some(index + 1)
            || option.effect.is_some()
            || offered[..index].iter().any(|other| other.source == option.source)
            || !next.sources.iter().any(|(source, change)| {
                option.source == Some(*source) && option.kind == choice_of(*change)
            })
        {
            return Err(invalid);
        }
    }
    // The predicate depends on the proposed tokens, which the cursor
    // intentionally does not serialize. Re-plan the uncommitted proposal
    // with its authenticated inputs. Never trust a filtered source or an
    // omission just because the corresponding permanent is on the field.
    if evaluated || rules.rules.iter().any(|rule| {
        rule.event == CountEvent::Tokens && rule.predicate.is_some()
    }) {
        let mut replay = engine.clone();
        let meta = cursor.meta;
        let outcome = if evaluated {
            crate::game::resolution_evaluation::token_order::resume(&mut replay, meta)
        } else {
            let paid = crate::game::life_replacement::paid(engine);
            crate::game::life_replacement::answered_again(&mut replay, meta, object, paid)
                .unwrap_or_else(|| replay.resolve_top(meta, object))
        };
        let crate::game::MagicOutcome::SuspendedReplacement(expected) = outcome else {
            return Err(invalid);
        };
        if expected.player != player || expected.options.len() != offered.len()
            || expected.options.iter().any(|item| !offered.iter().any(|option| {
                option.kind == item.kind && option.source == item.source
            }))
        {
            return Err(invalid);
        }
    }
    Ok(())
}
