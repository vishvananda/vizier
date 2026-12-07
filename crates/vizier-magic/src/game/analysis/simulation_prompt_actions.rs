//! Answers to the production prompts other than priority offers, payments
//! and card groups: targets, variables, modes, single objects, mana-ability
//! selection, scalar choices, damage interception, replacement and trigger
//! order. Enumeration reuses the production owners the semantic layer uses.

use vizier_core::PlayerId;

use super::simulation_actions::Context;
use super::{SemanticDecisionKind, SimulationError};
use crate::{MagicCommand, MagicView, SimulationAction, SimulationActionKind, SimulationTarget};

/// Enumerates the open prompt's answers into `kinds`, returning whether the
/// enumeration was complete, or `None` when no prompt this module answers
/// is open.
pub(super) fn answers(
    context: &Context,
    player: PlayerId,
    limit: usize,
    kinds: &mut Vec<SimulationActionKind>,
) -> Result<Option<bool>, SimulationError> {
    let mut complete = true;
    if let Some(choice) = &context.view.decision {
        if choice.authority != player {
            return Err(SimulationError::InvalidAction);
        }
        match choice.groups.as_slice() {
            [group]
                if group.minimum == 1
                    && group.maximum == 1
                    && !group.ordered
                    && !group.allow_repeated
                    && group.division_total.is_none() =>
            {
                // Targets of one class are one answer, whichever is named.
                let mut seen = std::collections::BTreeSet::new();
                let pruned = pruned_targets(context, player, group);
                for target in group
                    .candidates
                    .iter()
                    .filter(|target| !pruned.contains(target))
                {
                    let target = simulation_target(context, *target)?;
                    if target_class(context, &target).is_none_or(|class| seen.insert(class)) {
                        kinds.push(SimulationActionKind::ChooseTarget(target));
                    }
                }
            }
            _ => {
                // Several groups, or a group taking several targets, such as
                // Fireball's "any number of targets". Candidates are put in
                // handle order first, so every world enumerates the same
                // prefix of the same selections.
                choice
                    .bounded_selections(0)
                    .map_err(super::semantic_choices::error)?;
                let mut request = choice.clone();
                for group in &mut request.groups {
                    let pruned = pruned_targets(context, player, group)
                        .into_iter()
                        .copied()
                        .collect::<Vec<_>>();
                    group.candidates.retain(|target| !pruned.contains(target));
                    for partition in &mut group.candidate_partitions {
                        partition.retain(|target| group.candidates.contains(target));
                    }
                    group
                        .candidate_partitions
                        .retain(|partition| !partition.is_empty());
                    if !group.allow_repeated {
                        group.maximum = group
                            .maximum
                            .min(u32::try_from(group.candidates.len()).unwrap_or(u32::MAX));
                    }
                    let mut candidates = group
                        .candidates
                        .iter()
                        .map(|target| Ok((simulation_target(context, *target)?, *target)))
                        .collect::<Result<Vec<_>, SimulationError>>()?;
                    candidates.sort_by(|left, right| left.0.cmp(&right.0));
                    group.candidates = candidates.into_iter().map(|(_, target)| target).collect();
                }
                let selections = request
                    .bounded_selections(limit.min(crate::MAX_ENUMERATED_DECISION_CHOICES))
                    .map_err(super::semantic_choices::error)?;
                complete &= selections.complete;
                // Selections that differ only in which permanent of a class
                // they name are one answer.
                let mut seen = std::collections::BTreeSet::new();
                for groups in selections.choices {
                    let groups = groups
                        .into_iter()
                        .map(|group| {
                            Ok(super::SemanticTargetGroup {
                                group_id: group.group_id,
                                divisions: group.divisions,
                                targets: group
                                    .targets
                                    .into_iter()
                                    .map(|target| simulation_target(context, target))
                                    .collect::<Result<_, _>>()?,
                            })
                        })
                        .collect::<Result<Vec<_>, SimulationError>>()?;
                    let classes = groups
                        .iter()
                        .zip(&request.groups)
                        .map(|(chosen, request)| {
                            let mut named = chosen
                                .targets
                                .iter()
                                .enumerate()
                                .map(|(index, target)| {
                                    (
                                        target_class(context, target).map_or_else(
                                            || TargetClass::Target(target.clone()),
                                            TargetClass::Class,
                                        ),
                                        chosen.divisions.get(index).copied(),
                                    )
                                })
                                .collect::<Vec<_>>();
                            if !request.ordered {
                                named.sort();
                            }
                            (chosen.group_id, named)
                        })
                        .collect::<Vec<_>>();
                    if !seen.insert(classes) {
                        continue;
                    }
                    kinds.push(SimulationActionKind::ChooseTargets(groups));
                }
            }
        }
        if choice.cancelable {
            kinds.push(SimulationActionKind::CancelTarget);
        }
    } else if let Some(found) = prompt_answers(context, player, limit, kinds)? {
        complete &= found;
    } else {
        return Ok(None);
    }
    Ok(Some(complete))
}

/// A target by what the rules can tell of it: its class when it is a
/// permanent with one, or itself.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum TargetClass {
    Class(vizier_core::Hash256),
    Target(SimulationTarget),
}

fn target_class(context: &Context, target: &SimulationTarget) -> Option<vizier_core::Hash256> {
    match target {
        SimulationTarget::Card(handle) => context.classes.get(handle).copied(),
        SimulationTarget::Player(_) => None,
    }
}

fn prompt_answers(
    context: &Context,
    player: PlayerId,
    limit: usize,
    kinds: &mut Vec<SimulationActionKind>,
) -> Result<Option<bool>, SimulationError> {
    let mut complete = true;
    if context.view.variable.is_some() || context.view.mode.is_some() {
        one_prompt(&context.view)?;
        let commands = context
            .view
            .bounded_choice_commands(limit.min(crate::MAX_ENUMERATED_DECISION_CHOICES))
            .map_err(super::semantic_choices::error)?;
        complete &= commands.complete;
        for command in commands.choices {
            kinds.push(match command {
                MagicCommand::ChooseVariables { variables, .. } => {
                    SimulationActionKind::ChooseVariables(
                        variables
                            .into_iter()
                            .map(|choice| (choice.variable, choice.value))
                            .collect(),
                    )
                }
                MagicCommand::ChooseModes { modes, .. } => SimulationActionKind::ChooseModes(modes),
                MagicCommand::DecisionCancellation { .. } => SimulationActionKind::CancelChoice,
                _ => return Err(SimulationError::UnsupportedProfile),
            });
        }
    } else if let Some(choice) = &context.view.venture {
        one_prompt(&context.view)?;
        complete &= choice.options.len() <= limit;
        kinds.extend(
            choice
                .options
                .iter()
                .take(limit)
                .copied()
                .map(SimulationActionKind::ChooseVenture),
        );
    } else if context.view.proliferate.is_some() {
        one_prompt(&context.view)?;
        let answers = super::semantic_proliferate_choices::answers(context, limit)?;
        complete &= answers.complete;
        for answer in answers.choices {
            let SemanticDecisionKind::Proliferate { objects, players } = answer else {
                return Err(SimulationError::InvalidAction);
            };
            kinds.push(SimulationActionKind::ChooseProliferate { objects, players });
        }
    } else if context.view.object_choice.is_some() {
        one_prompt(&context.view)?;
        let answers = super::semantic_object_choices::single_answers(context, limit)?;
        complete &= answers.complete;
        for answer in answers.choices {
            kinds.push(match answer {
                SemanticDecisionKind::Object(object) => SimulationActionKind::ChooseObject(object),
                SemanticDecisionKind::CancelObject => SimulationActionKind::CancelChoice,
                _ => return Err(SimulationError::UnsupportedProfile),
            });
        }
    } else if context.view.component.is_some() {
        one_prompt(&context.view)?;
        let answers = super::semantic_component_choices::answers(context, limit)?;
        complete &= answers.complete;
        for answer in answers.choices {
            let SemanticDecisionKind::Component(definition) = answer else {
                return Err(SimulationError::UnsupportedProfile);
            };
            kinds.push(SimulationActionKind::ChooseComponent(definition));
        }
    } else if context.view.mana_ability.is_some() {
        one_prompt(&context.view)?;
        let answers = super::semantic_mana_choices::answers(context, limit)?;
        complete &= answers.complete;
        for answer in answers.choices {
            let SemanticDecisionKind::ManaAbility(ability) = answer else {
                return Err(SimulationError::UnsupportedProfile);
            };
            kinds.push(SimulationActionKind::ChooseManaAbility {
                source: ability.source,
                ordinal: ability.ordinal,
                mana: ability.mana,
            });
        }
    } else if context.view.value_choice.is_some() {
        one_prompt(&context.view)?;
        let answers = super::semantic_value_choices::answers(context, limit)?;
        complete &= answers.complete;
        for answer in answers.choices {
            kinds.push(match answer {
                SemanticDecisionKind::Boolean(value) => SimulationActionKind::ChooseBoolean(value),
                SemanticDecisionKind::Scalar(value) => SimulationActionKind::ChooseScalar(value),
                _ => return Err(SimulationError::UnsupportedProfile),
            });
        }
    } else if context.view.tap_state.is_some()
        || context.view.basic_land_type.is_some()
        || context.view.text_word.is_some()
    {
        one_prompt(&context.view)?;
        let answers = super::semantic_scalar_choices::answers(context, limit)?;
        complete &= answers.complete;
        for answer in answers.choices {
            kinds.push(match answer {
                SemanticDecisionKind::TappedState { target, tapped } => {
                    SimulationActionKind::ChooseTappedState { target, tapped }
                }
                SemanticDecisionKind::BasicLandType(land_type) => {
                    SimulationActionKind::ChooseBasicLandType(land_type)
                }
                SemanticDecisionKind::TextWord {
                    target,
                    substitution,
                } => SimulationActionKind::ChooseTextWord {
                    target,
                    substitution,
                },
                SemanticDecisionKind::CancelTappedState
                | SemanticDecisionKind::CancelBasicLandType
                | SemanticDecisionKind::CancelTextWord => SimulationActionKind::CancelChoice,
                _ => return Err(SimulationError::UnsupportedProfile),
            });
        }
    } else if context.view.discard_placement.is_some() {
        one_prompt(&context.view)?;
        let answers = super::semantic_discard_placement_choices::answers(context, limit)?;
        complete &= answers.complete;
        for answer in answers.choices {
            let SemanticDecisionKind::DiscardPlacement(cards) = answer else {
                return Err(SimulationError::UnsupportedProfile);
            };
            kinds.push(SimulationActionKind::ChooseDiscardPlacement(cards));
        }
    } else if let Some(request) = &context.view.damage_order {
        one_prompt(&context.view)?;
        if request.authority != player {
            return Err(SimulationError::InvalidAction);
        }
        kinds.extend(
            request
                .options
                .iter()
                .map(|option| SimulationActionKind::ChooseDamageInterception(option.id)),
        );
    } else if let Some(request) = &context.view.replacement {
        one_prompt(&context.view)?;
        if request.authority != player {
            return Err(SimulationError::InvalidAction);
        }
        let decline = usize::from(!request.mandatory_order());
        if decline == 1 && limit > 0 {
            kinds.push(SimulationActionKind::ChooseReplacement(0));
        }
        kinds.extend(
            request
                .options
                .iter()
                .take(limit.saturating_sub(decline))
                .map(|option| SimulationActionKind::ChooseReplacement(option.id)),
        );
        complete &= limit >= request.options.len() + decline;
        if request.cancelable {
            kinds.push(SimulationActionKind::CancelChoice);
        }
    } else if let Some(request) = &context.view.trigger_order {
        one_prompt(&context.view)?;
        if request.authority != player {
            return Err(SimulationError::InvalidAction);
        }
        let bound = limit.min(crate::MAX_ENUMERATED_DECISION_CHOICES);
        if context.trigger_classes.len() == request.candidates.len() {
            // Triggers of one class resolve alike: an order is a sequence
            // of classes, each taking the class's next occurrence. Two
            // Lifetaps watching four Forests tap offered 24 orders of what
            // is one.
            request
                .bounded_orders(0)
                .map_err(super::semantic_choices::error)?;
            let mut groups: Vec<(vizier_core::Hash256, Vec<u32>)> = Vec::new();
            for (candidate, class) in request.candidates.iter().zip(&context.trigger_classes) {
                match groups.iter_mut().find(|(seen, _)| seen == class) {
                    Some((_, ids)) => ids.push(candidate.id),
                    None => groups.push((*class, vec![candidate.id])),
                }
            }
            let mut taken = vec![0; groups.len()];
            let mut order = Vec::with_capacity(request.candidates.len());
            let mut orders = Vec::new();
            complete &= class_orders(&groups, &mut taken, &mut order, bound, &mut orders);
            kinds.extend(orders.into_iter().map(SimulationActionKind::OrderTriggers));
        } else {
            let orders = request
                .bounded_orders(bound)
                .map_err(super::semantic_choices::error)?;
            complete &= orders.complete;
            kinds.extend(
                orders
                    .choices
                    .into_iter()
                    .map(SimulationActionKind::OrderTriggers),
            );
        }
    } else {
        return Ok(None);
    }
    Ok(Some(complete))
}

/// Every distinct order of the classes in `groups`, each class taking its
/// occurrences in turn, at most `bound` of them; false if the bound cut it.
fn class_orders(
    groups: &[(vizier_core::Hash256, Vec<u32>)],
    taken: &mut [usize],
    order: &mut Vec<u32>,
    bound: usize,
    orders: &mut Vec<Vec<u32>>,
) -> bool {
    if groups
        .iter()
        .zip(taken.iter())
        .all(|((_, ids), taken)| *taken == ids.len())
    {
        if orders.len() == bound {
            return false;
        }
        orders.push(order.clone());
        return true;
    }
    for index in 0..groups.len() {
        let ids = &groups[index].1;
        if taken[index] == ids.len() {
            continue;
        }
        order.push(ids[taken[index]]);
        taken[index] += 1;
        let within = class_orders(groups, taken, order, bound, orders);
        taken[index] -= 1;
        order.pop();
        if !within {
            return false;
        }
    }
    true
}

fn open_prompts(view: &MagicView) -> usize {
    [
        view.proliferate.is_some(),
        view.venture.is_some(),
        view.payment.is_some(),
        view.decision.is_some(),
        view.object_group.is_some(),
        view.variable.is_some(),
        view.mode.is_some(),
        view.object_choice.is_some(),
        view.mana_ability.is_some(),
        view.tap_state.is_some(),
        view.basic_land_type.is_some(),
        view.text_word.is_some(),
        view.value_choice.is_some(),
        view.damage_order.is_some(),
        view.replacement.is_some(),
        view.trigger_order.is_some(),
        view.component.is_some(),
        view.discard_placement.is_some(),
    ]
    .into_iter()
    .filter(|open| *open)
    .count()
}

/// Two prompts at once would need an order the enumerators do not define.
pub(super) fn one_prompt(view: &MagicView) -> Result<(), SimulationError> {
    if open_prompts(view) == 1 {
        Ok(())
    } else {
        Err(SimulationError::UnsupportedProfile)
    }
}

/// The cancelable prompt `CancelChoice` names, if one is open.
fn cancelable_prompt(
    view: &MagicView,
) -> Option<(vizier_core::DecisionId, vizier_core::StateRevision)> {
    let variable = view
        .variable
        .as_ref()
        .filter(|request| request.cancelable && request.authority == view.viewer)
        .map(|request| (request.id, request.revision));
    let mode = view
        .mode
        .as_ref()
        .filter(|request| request.cancelable && request.authority == view.viewer)
        .map(|request| (request.id, request.revision));
    let object = view
        .object_choice
        .as_ref()
        .filter(|request| request.cancelable && request.authority == view.viewer)
        .map(|request| (request.id, request.revision));
    let group = view
        .object_group
        .as_ref()
        .filter(|request| request.cancelable && request.authority == view.viewer)
        .map(|request| (request.id, request.revision));
    let tap_state = view
        .tap_state
        .as_ref()
        .filter(|request| request.cancelable && request.authority == view.viewer)
        .map(|request| (request.id, request.revision));
    let land_type = view
        .basic_land_type
        .as_ref()
        .filter(|request| request.cancelable && request.authority == view.viewer)
        .map(|request| (request.id, request.revision));
    let text_word = view
        .text_word
        .as_ref()
        .filter(|request| request.cancelable && request.authority == view.viewer)
        .map(|request| (request.id, request.revision));
    let replacement = view
        .replacement
        .as_ref()
        .filter(|request| request.cancelable && request.authority == view.viewer)
        .map(|request| (request.id, request.revision));
    variable
        .or(mode)
        .or(object)
        .or(group)
        .or(tap_state)
        .or(land_type)
        .or(text_word)
        .or(replacement)
}

/// The command for an answer this module enumerates, or `None` for any
/// other action.
pub(super) fn command(
    context: &Context,
    action: &SimulationAction,
) -> Result<Option<MagicCommand>, SimulationError> {
    if let Some(command) = choice_command(context, action)? {
        return Ok(Some(command));
    }
    order_command(context, action)
}

fn choice_command(
    context: &Context,
    action: &SimulationAction,
) -> Result<Option<MagicCommand>, SimulationError> {
    let object = |handle| context.object(handle);
    Ok(Some(match &action.kind {
        SimulationActionKind::ChooseVenture(option) => {
            let choice = context
                .view
                .venture
                .as_ref()
                .filter(|choice| {
                    choice.authority == action.player && choice.options.contains(option)
                })
                .ok_or(SimulationError::InvalidAction)?;
            MagicCommand::ChooseVenture {
                decision_id: choice.id,
                decision_revision: choice.revision,
                option: *option,
            }
        }
        SimulationActionKind::ChooseProliferate { objects, players } => {
            super::semantic_proliferate_choices::command(context, action.player, objects, players)?
        }
        SimulationActionKind::ChooseDiscardPlacement(cards) => {
            super::semantic_discard_placement_choices::command(context, cards)?
        }
        SimulationActionKind::ChooseTargets(groups) => {
            let choice = context
                .view
                .decision
                .as_ref()
                .filter(|choice| choice.authority == action.player)
                .ok_or(SimulationError::InvalidAction)?;
            MagicCommand::ChooseTargets {
                decision_id: choice.id,
                decision_revision: choice.revision,
                groups: groups
                    .iter()
                    .map(|group| {
                        Ok(crate::TargetSelection {
                            group_id: group.group_id,
                            divisions: group.divisions.clone(),
                            targets: group
                                .targets
                                .iter()
                                .map(|target| match target {
                                    SimulationTarget::Player(player) => {
                                        Ok(crate::Target::Player(*player))
                                    }
                                    SimulationTarget::Card(handle) => {
                                        Ok(crate::Target::Object(object(*handle)?))
                                    }
                                })
                                .collect::<Result<_, SimulationError>>()?,
                        })
                    })
                    .collect::<Result<_, SimulationError>>()?,
            }
        }
        SimulationActionKind::ChooseVariables(values) => {
            let request = context
                .view
                .variable
                .as_ref()
                .filter(|request| request.authority == action.player)
                .ok_or(SimulationError::InvalidAction)?;
            MagicCommand::ChooseVariables {
                decision_id: request.id,
                decision_revision: request.revision,
                variables: values
                    .iter()
                    .map(|(variable, value)| crate::VariableSelection {
                        variable: *variable,
                        value: *value,
                    })
                    .collect(),
            }
        }
        SimulationActionKind::ChooseModes(modes) => {
            let request = context
                .view
                .mode
                .as_ref()
                .filter(|request| request.authority == action.player)
                .ok_or(SimulationError::InvalidAction)?;
            MagicCommand::ChooseModes {
                decision_id: request.id,
                decision_revision: request.revision,
                modes: modes.clone(),
            }
        }
        SimulationActionKind::ChooseBoolean(value) => {
            super::semantic_value_choices::command(context, *value)?
        }
        SimulationActionKind::ChooseScalar(value) => {
            super::semantic_value_choices::command_value(context, *value)?
        }
        SimulationActionKind::ChooseObject(handle) => {
            let request = context
                .view
                .object_choice
                .as_ref()
                .filter(|request| request.authority == action.player)
                .ok_or(SimulationError::InvalidAction)?;
            MagicCommand::ChooseObject {
                decision_id: request.id,
                decision_revision: request.revision,
                object: object(*handle)?,
            }
        }
        SimulationActionKind::ChooseComponent(definition) => {
            super::semantic_component_choices::command(context, *definition)?
        }
        SimulationActionKind::ChooseManaAbility {
            source,
            ordinal,
            mana,
        } => super::semantic_mana_choices::command(
            context,
            &super::SemanticManaAbility {
                source: *source,
                ordinal: *ordinal,
                mana: *mana,
            },
        )?,
        _ => return Ok(None),
    }))
}

fn order_command(
    context: &Context,
    action: &SimulationAction,
) -> Result<Option<MagicCommand>, SimulationError> {
    Ok(Some(match &action.kind {
        SimulationActionKind::ChooseTappedState { target, tapped } => scalar_command(
            context,
            action.player,
            SemanticDecisionKind::TappedState {
                target: *target,
                tapped: *tapped,
            },
        )?,
        SimulationActionKind::ChooseBasicLandType(land_type) => scalar_command(
            context,
            action.player,
            SemanticDecisionKind::BasicLandType(*land_type),
        )?,
        SimulationActionKind::ChooseTextWord {
            target,
            substitution,
        } => scalar_command(
            context,
            action.player,
            SemanticDecisionKind::TextWord {
                target: *target,
                substitution: *substitution,
            },
        )?,
        SimulationActionKind::ChooseDamageInterception(option) => {
            let request = context
                .view
                .damage_order
                .as_ref()
                .filter(|request| {
                    request.authority == action.player
                        && (*option == 0 || request.options.iter().any(|offer| offer.id == *option))
                })
                .ok_or(SimulationError::InvalidAction)?;
            MagicCommand::ChooseDamageInterception {
                decision_id: request.id,
                decision_revision: request.revision,
                option: *option,
            }
        }
        SimulationActionKind::ChooseReplacement(option) => {
            let request = context
                .view
                .replacement
                .as_ref()
                .filter(|request| {
                    request.authority == action.player
                        && ((*option == 0 && !request.mandatory_order())
                            || request.options.iter().any(|offer| offer.id == *option))
                })
                .ok_or(SimulationError::InvalidAction)?;
            MagicCommand::ChooseReplacement {
                decision_id: request.id,
                decision_revision: request.revision,
                option: *option,
            }
        }
        SimulationActionKind::OrderTriggers(order) => {
            let request = context
                .view
                .trigger_order
                .as_ref()
                .filter(|request| request.authority == action.player)
                .ok_or(SimulationError::InvalidAction)?;
            MagicCommand::ChooseTriggerOrder {
                decision_id: request.id,
                decision_revision: request.revision,
                order: order.clone(),
            }
        }
        SimulationActionKind::CancelChoice => {
            let (decision_id, decision_revision) =
                cancelable_prompt(&context.view).ok_or(SimulationError::InvalidAction)?;
            MagicCommand::DecisionCancellation {
                decision_id,
                decision_revision,
            }
        }
        _ => return Ok(None),
    }))
}

fn simulation_target(
    context: &Context,
    target: crate::VisibleTarget,
) -> Result<SimulationTarget, SimulationError> {
    match target {
        crate::VisibleTarget::Player(player) => Ok(SimulationTarget::Player(player)),
        crate::VisibleTarget::Handle(handle) => Ok(SimulationTarget::Card(context.handle(handle)?)),
        crate::VisibleTarget::Team(_) => Err(SimulationError::UnsupportedProfile),
    }
}

fn scalar_command(
    context: &Context,
    player: PlayerId,
    kind: SemanticDecisionKind,
) -> Result<MagicCommand, SimulationError> {
    super::semantic_scalar_choices::command(
        context,
        &super::SemanticDecisionAnswer { player, kind },
    )
}

/// The candidates of `group` an ability plainly wastes on: those `player`
/// controls when it harms its target, the opponents' when it helps it. None
/// when that would leave too few candidates, or when `player` chooses for
/// another player's ability.
fn pruned_targets<'a>(
    context: &Context,
    player: PlayerId,
    group: &'a crate::TargetGroupRequest,
) -> Vec<&'a crate::VisibleTarget> {
    use super::simulation_target_outcome::TargetOutcome;
    let wasted_on_own = match context.target_outcomes.get(&group.id) {
        Some(TargetOutcome::Harms) => true,
        Some(TargetOutcome::Helps) => false,
        Some(TargetOutcome::Either) | None => return Vec::new(),
    };
    if context
        .view
        .decision
        .as_ref()
        .is_some_and(|decision| decision.subject != player)
    {
        return Vec::new();
    }
    let controller = |target: &crate::VisibleTarget| match target {
        crate::VisibleTarget::Player(target) => Some(*target),
        crate::VisibleTarget::Handle(handle) => context
            .view
            .battlefield
            .iter()
            .find(|card| card.handle == *handle)
            .map(|card| card.controller)
            .or_else(|| {
                context
                    .view
                    .stack
                    .iter()
                    .find(|item| item.handle == *handle)
                    .map(|item| item.controller)
            }),
        crate::VisibleTarget::Team(_) => None,
    };
    let pruned: Vec<_> = group
        .candidates
        .iter()
        .filter(|target| {
            controller(target).is_some_and(|controller| (controller == player) == wasted_on_own)
        })
        .collect();
    let left = group.candidates.len() - pruned.len();
    if left == 0 || left < usize::try_from(group.minimum).unwrap_or(usize::MAX) {
        Vec::new()
    } else {
        pruned
    }
}
