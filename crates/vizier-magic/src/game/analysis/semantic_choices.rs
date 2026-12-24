//! Pending answers without engine-local decision fences. Commands are rebound
//! against the recipient projection of each independently owned hypothesis.
use vizier_core::PlayerId;

use super::simulation_actions::Context;
use super::{HypotheticalPosition, SimulationError, SimulationTarget, SimulationTransition};
use crate::state::{DecisionValue, GameInt, ModeId, VariableId};
use crate::{BoundedDecisionChoices, DecisionEnumerationError, MagicCommand, VisibleTarget};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct SemanticDecisionAnswer {
    pub player: PlayerId,
    pub kind: SemanticDecisionKind,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum SemanticDecisionKind {
    Boolean(bool),
    Scalar(DecisionValue),
    Component(vizier_content_magic::CardDefId),
    TriggerOrder(Vec<super::SemanticTriggerHandle>),
    ManaAbility(super::SemanticManaAbility),
    TappedState {
        target: crate::AnalysisHandle,
        tapped: bool,
    },
    BasicLandType(vizier_content_magic::BasicLandType),
    TextWord {
        target: crate::AnalysisHandle,
        substitution: crate::state::TextWordSubstitution,
    },
    CancelTappedState,
    CancelBasicLandType,
    CancelTextWord,
    Replacement(crate::AnalysisHandle),
    DeathReplacement(u32),
    DeclineReplacement,
    Object(crate::AnalysisHandle),
    CancelObject,
    Objects {
        kind: crate::ObjectGroupChoiceKind,
        objects: Vec<crate::AnalysisHandle>,
    },
    Proliferate {
        objects: Vec<crate::AnalysisHandle>,
        players: Vec<PlayerId>,
    },
    DiscardPlacement(Vec<crate::AnalysisHandle>),
    CancelObjects(crate::ObjectGroupChoiceKind),
    Variables(Vec<(VariableId, GameInt)>),
    Modes(Vec<ModeId>),
    Targets(Vec<SemanticTargetGroup>),
    CancelVariables,
    CancelModes,
    CancelTargets,
    Payment(SemanticPaymentAnswer),
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum SemanticPaymentAnswer {
    /// The whole payment: the sources, floating mana and sacrifices named.
    Pay(super::SimulationPaymentSelection),
    Bargain,
    Teamwork,
    Kick,
    KickSecond,
    Replicate(vizier_content_magic::AbilityDefId),
    Buyback,
    Cancel,
}

/// Group identity comes from the current production request, never its UI
/// occurrence fence. Object handles have the existing analysis binding scope.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct SemanticTargetGroup {
    pub group_id: u32,
    pub targets: Vec<SimulationTarget>,
    pub divisions: Vec<i64>,
}

impl HypotheticalPosition {
    /// Enumerate the current numeric, modal, scalar, object, target
    /// request, including forced mana-ability selection or manual payment.
    /// This adapter uses snapshot bindings. Use `into_semantic_position` for
    /// persistent live-action identities across a sequence of transitions.
    /// `complete` covers this selected domain plus cancellation only; it is
    /// neither a forced-play certificate nor full rules-action coverage. A
    /// payment is answered whole: the answers offered are a cost that needs
    /// nothing more paid as it stands, and cancel; any other payment is a
    /// caller's own [`SemanticPaymentAnswer::Pay`]. `AutoPay` is omitted.
    /// Root-game outside-game component choices use semantic definitions;
    /// other special-effect sources still require their own bindings.
    ///
    /// # Errors
    /// Rejects unsupported decisions, unmapped references and exceeded bounds.
    pub fn pending_answers(
        &self,
        limit: usize,
    ) -> Result<BoundedDecisionChoices<SemanticDecisionAnswer>, SimulationError> {
        let context = Context::new(self, self.actor())?;
        answers(&context, limit)
    }

    /// Rebind an answer to this hypothesis and execute the production command
    /// on a fork, using the same work accounting as ordinary simulation actions.
    /// Callers may couple answers only within the same information set and
    /// shared semantic bindings; equal local handles alone do not prove that.
    ///
    /// # Errors
    /// Rejects wrong authority, wrong choice kind, illegal answers or rules faults.
    pub fn fork_after_answer(
        &self,
        answer: &SemanticDecisionAnswer,
        work_budget: u32,
    ) -> Result<SimulationTransition, SimulationError> {
        if work_budget == 0 {
            return Ok(SimulationTransition::WorkLimit { work_used: 0 });
        }
        if answer.player != self.actor() {
            return Err(SimulationError::InvalidAction);
        }
        let context = Context::new(self, answer.player)?;
        let command = command(&context, answer)?;
        // An answer comes from a caller, not from this engine's own
        // enumeration, so a refusal is that caller being wrong and stays an
        // error. Only a proposal the search made itself becomes a missing
        // edge.
        match self
            .fork()
            .advance_command(answer.player, command, work_budget)?
        {
            SimulationTransition::Illegal { .. } => Err(SimulationError::InvalidAction),
            other => Ok(other),
        }
    }
}

pub(super) fn error(error: DecisionEnumerationError) -> SimulationError {
    match error {
        DecisionEnumerationError::Limit => SimulationError::WorkBudget,
        DecisionEnumerationError::InvalidRequest => SimulationError::InvalidAction,
        DecisionEnumerationError::UnsupportedDecision => SimulationError::UnsupportedProfile,
    }
}

pub(super) fn answers(
    context: &Context,
    limit: usize,
) -> Result<BoundedDecisionChoices<SemanticDecisionAnswer>, SimulationError> {
    if limit > crate::MAX_ENUMERATED_DECISION_CHOICES {
        return Err(SimulationError::WorkBudget);
    }
    let view = &context.view;
    if view.trigger_order.is_some() {
        return Err(SimulationError::UnsupportedProfile);
    }
    let domain = if view.payment.is_some() {
        super::semantic_payment_choices::answers(context, limit)?
    } else if view.proliferate.is_some() {
        super::simulation_prompt_actions::one_prompt(view)?;
        super::semantic_proliferate_choices::answers(context, limit)?
    } else if view.component.is_some() {
        if competing_selection_request(view) {
            return Err(SimulationError::InvalidAction);
        }
        super::semantic_component_choices::answers(context, limit)?
    } else if view.mana_ability.is_some() {
        if competing_selection_request(view) {
            return Err(SimulationError::InvalidAction);
        }
        super::semantic_mana_choices::answers(context, limit)?
    } else if view.tap_state.is_some() || view.basic_land_type.is_some() || view.text_word.is_some()
    {
        if competing_selection_request(view) {
            return Err(SimulationError::InvalidAction);
        }
        super::semantic_scalar_choices::answers(context, limit)?
    } else if view.object_choice.is_some() {
        if competing_selection_request(view) {
            return Err(SimulationError::InvalidAction);
        }
        super::semantic_object_choices::single_answers(context, limit)?
    } else if view.object_group.is_some() {
        if competing_selection_request(view) {
            return Err(SimulationError::InvalidAction);
        }
        super::semantic_object_choices::answers(context, limit)?
    } else if view.discard_placement.is_some() {
        if competing_selection_request(view) {
            return Err(SimulationError::InvalidAction);
        }
        super::semantic_discard_placement_choices::answers(context, limit)?
    } else if view.replacement.is_some() {
        super::semantic_replacement_choices::answers(context, limit)?
    } else if view.value_choice.is_some() {
        if competing_selection_request(view) {
            return Err(SimulationError::InvalidAction);
        }
        super::semantic_value_choices::answers(context, limit)?
    } else if let Some(request) = &view.decision {
        if request.authority != view.viewer || competing_selection_request(view) {
            return Err(SimulationError::InvalidAction);
        }
        // Canonicalize candidate order before taking a prefix; projection-local
        // handle order must not pick different prefixes in different worlds.
        request.bounded_selections(0).map_err(error)?;
        let mut request = request.clone();
        for group in &mut request.groups {
            let mut candidates = group
                .candidates
                .iter()
                .map(|target| Ok((target_key(context, *target)?, *target)))
                .collect::<Result<Vec<_>, SimulationError>>()?;
            candidates.sort_by(|left, right| left.0.cmp(&right.0));
            group.candidates = candidates.into_iter().map(|(_, target)| target).collect();
        }
        let selections = request
            .bounded_selections(limit.saturating_sub(usize::from(request.cancelable)))
            .map_err(error)?;
        let mut choices = Vec::new();
        if request.cancelable && limit > 0 {
            choices.push(SemanticDecisionKind::CancelTargets);
        }
        for groups in selections.choices {
            let groups = groups
                .into_iter()
                .map(|group| {
                    Ok(SemanticTargetGroup {
                        group_id: group.group_id,
                        divisions: group.divisions,
                        targets: group
                            .targets
                            .into_iter()
                            .map(|target| target_key(context, target))
                            .collect::<Result<_, _>>()?,
                    })
                })
                .collect::<Result<Vec<_>, SimulationError>>()?;
            choices.push(SemanticDecisionKind::Targets(groups));
        }
        BoundedDecisionChoices {
            choices,
            complete: selections.complete && (!request.cancelable || limit > 0),
        }
    } else {
        let commands = view.bounded_choice_commands(limit).map_err(error)?;
        let choices = commands
            .choices
            .into_iter()
            .map(|command| match command {
                MagicCommand::ChooseVariables { variables, .. } => {
                    Ok(SemanticDecisionKind::Variables(
                        variables
                            .into_iter()
                            .map(|choice| (choice.variable, choice.value))
                            .collect(),
                    ))
                }
                MagicCommand::ChooseModes { modes, .. } => Ok(SemanticDecisionKind::Modes(modes)),
                MagicCommand::DecisionCancellation { .. } if view.variable.is_some() => {
                    Ok(SemanticDecisionKind::CancelVariables)
                }
                MagicCommand::DecisionCancellation { .. } if view.mode.is_some() => {
                    Ok(SemanticDecisionKind::CancelModes)
                }
                _ => Err(SimulationError::UnsupportedProfile),
            })
            .collect::<Result<_, _>>()?;
        BoundedDecisionChoices {
            choices,
            complete: commands.complete,
        }
    };
    Ok(BoundedDecisionChoices {
        complete: domain.complete,
        choices: domain
            .choices
            .into_iter()
            .map(|kind| SemanticDecisionAnswer {
                player: view.viewer,
                kind,
            })
            .collect(),
    })
}

fn competing_selection_request(view: &crate::MagicView) -> bool {
    view.variable.is_some()
        || view.mode.is_some()
        || view.payment.is_some()
        || view.damage_order.is_some()
        || view.replacement.is_some()
        || [
            view.proliferate.is_some(),
            view.mana_ability.is_some(),
            view.component.is_some(),
            view.object_group.is_some(),
            view.decision.is_some(),
            view.object_choice.is_some(),
            view.tap_state.is_some(),
            view.basic_land_type.is_some(),
            view.text_word.is_some(),
            view.value_choice.is_some(),
            view.discard_placement.is_some(),
        ]
        .into_iter()
        .filter(|present| *present)
        .count()
            > 1
        || view.trigger_order.is_some()
}

fn target_key(
    context: &Context,
    target: VisibleTarget,
) -> Result<SimulationTarget, SimulationError> {
    match target {
        VisibleTarget::Player(player) => Ok(SimulationTarget::Player(player)),
        VisibleTarget::Handle(handle) => Ok(SimulationTarget::Card(context.handle(handle)?)),
        VisibleTarget::Team(_) => Err(SimulationError::UnsupportedProfile),
    }
}

pub(super) fn command(
    context: &Context,
    answer: &SemanticDecisionAnswer,
) -> Result<MagicCommand, SimulationError> {
    if answer.player != context.view.viewer {
        return Err(SimulationError::InvalidAction);
    }
    validate_answer_size(&answer.kind)?;
    match &answer.kind {
        SemanticDecisionKind::Boolean(value) => {
            super::semantic_value_choices::command(context, *value)
        }
        SemanticDecisionKind::Scalar(value) => {
            super::semantic_value_choices::command_value(context, *value)
        }
        SemanticDecisionKind::Component(definition) => {
            super::semantic_component_choices::command(context, *definition)
        }
        SemanticDecisionKind::TriggerOrder(_) => Err(SimulationError::UnsupportedProfile),
        SemanticDecisionKind::Replacement(_)
        | SemanticDecisionKind::DeathReplacement(_)
        | SemanticDecisionKind::DeclineReplacement => {
            super::semantic_replacement_choices::command(context, answer)
        }
        SemanticDecisionKind::ManaAbility(activation) => {
            super::semantic_mana_choices::command(context, activation)
        }
        SemanticDecisionKind::TappedState { .. }
        | SemanticDecisionKind::BasicLandType(_)
        | SemanticDecisionKind::TextWord { .. }
        | SemanticDecisionKind::CancelTappedState
        | SemanticDecisionKind::CancelBasicLandType
        | SemanticDecisionKind::CancelTextWord => {
            super::semantic_scalar_choices::command(context, answer)
        }
        SemanticDecisionKind::Object(_) | SemanticDecisionKind::CancelObject => {
            super::semantic_object_choices::single_command(context, answer)
        }
        SemanticDecisionKind::Objects { .. } | SemanticDecisionKind::CancelObjects(_) => {
            super::semantic_object_choices::command(context, answer)
        }
        SemanticDecisionKind::Proliferate { objects, players } => {
            super::semantic_proliferate_choices::command(context, answer.player, objects, players)
        }
        SemanticDecisionKind::DiscardPlacement(cards) => {
            super::semantic_discard_placement_choices::command(context, cards)
        }
        SemanticDecisionKind::Payment(payment) => {
            super::semantic_payment_choices::command(context, payment)
        }
        SemanticDecisionKind::Variables(values) => {
            let request = context
                .view
                .variable
                .as_ref()
                .ok_or(SimulationError::InvalidAction)?;
            if request.authority != answer.player {
                return Err(SimulationError::InvalidAction);
            }
            Ok(MagicCommand::ChooseVariables {
                decision_id: request.id,
                decision_revision: request.revision,
                variables: values
                    .iter()
                    .map(|(variable, value)| crate::VariableSelection {
                        variable: *variable,
                        value: *value,
                    })
                    .collect(),
            })
        }
        SemanticDecisionKind::Modes(modes) => {
            let request = context
                .view
                .mode
                .as_ref()
                .ok_or(SimulationError::InvalidAction)?;
            if request.authority != answer.player {
                return Err(SimulationError::InvalidAction);
            }
            if request.minimum != 1 || request.maximum != 1 {
                return Err(SimulationError::UnsupportedProfile);
            }
            Ok(MagicCommand::ChooseModes {
                decision_id: request.id,
                decision_revision: request.revision,
                modes: modes.clone(),
            })
        }
        SemanticDecisionKind::Targets(groups) => {
            let request = context
                .view
                .decision
                .as_ref()
                .ok_or(SimulationError::InvalidAction)?;
            if request.authority != answer.player {
                return Err(SimulationError::InvalidAction);
            }
            let groups = groups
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
                                    Ok(crate::Target::Object(context.object(*handle)?))
                                }
                            })
                            .collect::<Result<_, SimulationError>>()?,
                    })
                })
                .collect::<Result<_, SimulationError>>()?;
            Ok(MagicCommand::ChooseTargets {
                decision_id: request.id,
                decision_revision: request.revision,
                groups,
            })
        }
        SemanticDecisionKind::CancelTargets => {
            let request = context
                .view
                .decision
                .as_ref()
                .ok_or(SimulationError::InvalidAction)?;
            if request.authority != answer.player || !request.cancelable {
                return Err(SimulationError::InvalidAction);
            }
            Ok(MagicCommand::DecisionCancellation {
                decision_id: request.id,
                decision_revision: request.revision,
            })
        }
        SemanticDecisionKind::CancelVariables | SemanticDecisionKind::CancelModes => {
            let (authority, id, revision, cancelable) =
                if matches!(answer.kind, SemanticDecisionKind::CancelVariables) {
                    let request = context
                        .view
                        .variable
                        .as_ref()
                        .ok_or(SimulationError::InvalidAction)?;
                    (
                        request.authority,
                        request.id,
                        request.revision,
                        request.cancelable,
                    )
                } else {
                    let request = context
                        .view
                        .mode
                        .as_ref()
                        .ok_or(SimulationError::InvalidAction)?;
                    (
                        request.authority,
                        request.id,
                        request.revision,
                        request.cancelable,
                    )
                };
            if authority != answer.player || !cancelable {
                return Err(SimulationError::InvalidAction);
            }
            Ok(MagicCommand::DecisionCancellation {
                decision_id: id,
                decision_revision: revision,
            })
        }
    }
}

fn validate_answer_size(kind: &SemanticDecisionKind) -> Result<(), SimulationError> {
    let excess = match kind {
        SemanticDecisionKind::Objects { objects, .. } => {
            objects.len() > crate::MAX_ENUMERATED_OBJECT_POSITIONS
        }
        SemanticDecisionKind::DiscardPlacement(cards) => {
            cards.len() > crate::MAX_ENUMERATED_OBJECT_POSITIONS
        }
        SemanticDecisionKind::Variables(values) => {
            values.len() > crate::MAX_ENUMERATED_DECISION_VARIABLES
        }
        SemanticDecisionKind::Modes(modes) => modes.len() > crate::MAX_ENUMERATED_DECISION_MODES,
        SemanticDecisionKind::Targets(groups) => {
            groups.len() > crate::MAX_ENUMERATED_TARGET_GROUPS
                || groups
                    .iter()
                    .map(|group| group.targets.len())
                    .fold(0usize, usize::saturating_add)
                    > crate::MAX_ENUMERATED_TARGET_POSITIONS
                || groups
                    .iter()
                    .any(|group| group.divisions.len() > group.targets.len())
        }
        _ => false,
    };
    if excess {
        Err(SimulationError::WorkBudget)
    } else {
        Ok(())
    }
}

#[cfg(test)]
#[path = "semantic_choices_tests.rs"]
mod tests;
