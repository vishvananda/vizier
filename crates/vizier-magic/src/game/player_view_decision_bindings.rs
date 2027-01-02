#![forbid(clippy::wildcard_enum_match_arm)]
//! Bind chooser-visible options to their recipient-graph continuations.
//! Prompt and label strings are presentation, never option identities.

#[path = "player_view_component_bindings.rs"]
mod component;
#[path = "player_view_destruction_protection.rs"]
mod destruction_protection;

#[path = "player_view_voting_bindings.rs"]
mod voting;
use std::collections::BTreeSet;

use crate::game::resolution_evaluation::creature_types;
use crate::game::{TargetGroupRelation, draw_return_choice};
use crate::{
    MagicView, ObjectGroupChoiceKind, PlayerViewError, ReplacementChoiceKind,
    SemanticDamageOrderSubject, SemanticDecisionControl, SemanticObjectReference,
    SemanticPendingSubject, SemanticReferenceGraph, SemanticReferenceTarget,
    VisibleReplacementOption, VisibleTarget,
};

use PlayerViewError::InconsistentFact as Wrong;

#[path = "player_view_clash_bindings.rs"]
mod clash;
#[path = "player_view_payment_bindings.rs"]
mod payment;
#[path = "player_view_public_devour_wait.rs"]
mod public_devour_wait;
#[path = "player_view_library_pile_bindings.rs"]
mod public_library_piles;
#[path = "player_view_public_object_wait.rs"]
mod public_object_wait;
#[path = "player_view_public_revealed_wait.rs"]
mod public_revealed_wait;
pub(super) fn validate_pinned_wait(
    view: &MagicView,
    graph: &SemanticReferenceGraph,
    pack: &crate::CardPack,
) -> Result<(), PlayerViewError> {
    if view.trigger_order.is_none()
        && graph.pending_trigger_order.is_some()
        && !crate::game::loss_replacement::public_order(graph, Some(pack))
    {
        return Err(Wrong("decision.trigger_order.public_loss"));
    }
    if graph.pending_value_choice.is_some()
        && view.value_choice.is_none()
        && !creature_types::pinned(graph, pack)
    {
        return Err(Wrong("decision.value_choice.public_wait"));
    }
    if graph
        .pending_object_group
        .as_ref()
        .is_some_and(|group| group.kind == ObjectGroupChoiceKind::PlayerOrPlaneswalker)
        && !graph.valid_damage_recipient(pack)
    {
        return Err(Wrong("decision.object_group.damage_recipient"));
    }
    validate_bidding(view, graph, pack)?;
    public_devour_wait::validate_pinned(graph, pack)?;
    validate_entry_color_options(view, graph, pack)?;
    public_object_wait::validate_pinned(graph, pack)?;
    public_revealed_wait::validate_pinned(graph, pack)?;
    if creature_types::piles::permitted(graph) && !creature_types::piles::pinned(graph, pack) {
        return Err(Wrong("decision.object_group.public_types"));
    }
    draw_return_choice::validate_pinned(graph, pack)?;
    public_library_piles::validate_pinned(view, graph, pack)?;
    if graph.pending_object_group.as_ref().is_some_and(|group| {
        // 903.9b asks while an object resolves and has its own checks.
        group.kind == ObjectGroupChoiceKind::FaceUpHost
            || group.kind == ObjectGroupChoiceKind::CommanderReturn
                && group.subject == SemanticPendingSubject::TurnBoundary
    }) && !public_boundary_group(graph)
    {
        return Err(Wrong("decision.object_group.commander_return"));
    }
    validate_exile_object_wait(graph, pack)?;
    validate_exile_face_wait(graph, pack)?;
    validate_optional_sacrifice_or_damage(graph, pack)?;
    validate_batch_optional_payments(graph, pack)
}

fn validate_bidding(
    view: &MagicView,
    graph: &SemanticReferenceGraph,
    pack: &crate::CardPack,
) -> Result<(), PlayerViewError> {
    use vizier_rules::{ActionKind, Operation};
    let Some(progress) = &graph.bidding else {
        return Ok(());
    };
    graph
        .validate_bidding()
        .map_err(|_| Wrong("decision.bidding.history"))?;
    let pending = graph
        .pending_variables
        .as_ref()
        .ok_or(Wrong("decision.bidding.variable"))?;
    let SemanticPendingSubject::ResolutionAbility(handle) = pending.subject else {
        return Err(Wrong("decision.bidding.subject"));
    };
    let program = graph
        .stack
        .iter()
        .find(|row| row.object == handle)
        .and_then(|row| row.spell.as_ref())
        .and_then(|spell| spell.representation.card_definition())
        .and_then(|card| pack.spell_ability_definition(card))
        .and_then(|ability| ability.programs.resolution)
        .and_then(|id| pack.catalog().program(id))
        .ok_or(Wrong("decision.bidding.program"))?;
    if !program.operations.windows(2).any(|pair| {
        matches!(pair, [
        Operation::ConstBool { out, value },
        Operation::ApplyAction { kind: ActionKind::ConductBidding, inputs, .. }
    ] if *value == progress.fixed_zero && inputs.get(1) == Some(out))
    }) {
        return Err(Wrong("decision.bidding.opening"));
    }
    if let Some(visible) = &view.variable
        && visible.cancelable != (pending.variables[0].minimum.get() > 0)
    {
        return Err(Wrong("decision.bidding.pass"));
    }
    Ok(())
}

/// Bind both prompts to the declarations of the entering spell. Only
/// the chooser sees an unfinished answer to one unordered question.
fn validate_entry_color_options(
    view: &MagicView,
    graph: &SemanticReferenceGraph,
    pack: &crate::CardPack,
) -> Result<(), PlayerViewError> {
    use crate::cardpack::EntryValueChoice;
    use crate::game::entry_values;
    use crate::state::TypedValue;
    let Some(pending) = &graph.pending_entry_values else {
        return Ok(());
    };
    if pending.land_play || pending.effect_entry || pending.land_copy.is_some() {
        return Ok(());
    }
    let Some(card) = graph
        .stack
        .iter()
        .find(|entry| entry.object == pending.spell)
        .and_then(|entry| entry.spell.as_ref()?.representation.known())
    else {
        return Ok(());
    };
    let Some(face) = pack.catalog().face(card.face.face) else {
        return Err(Wrong("decision.entry.face"));
    };
    let declarations = pack.entry_value_choices(&face.abilities);
    let [
        first @ EntryValueChoice::ColorPair { second: false },
        second @ EntryValueChoice::ColorPair { second: true },
    ] = declarations.as_slice()
    else {
        return Ok(());
    };
    let wrong = Wrong("decision.entry.colors");
    let Some(prompt) = &view.mode else {
        return if pending.chosen.is_empty()
            && graph
                .decision_control
                .is_some_and(|control| control.authority != graph.viewer)
        {
            Ok(())
        } else {
            Err(wrong)
        };
    };
    let kind = match pending.chosen.as_slice() {
        [] => entry_values::answer_kind(first, None),
        [Some(crate::SemanticEntryValue::Color(color))] => {
            entry_values::answer_kind(second, Some(&TypedValue::Color(*color)))
        }
        [..] => None,
    };
    let Some(kind) = kind else {
        return Err(wrong);
    };
    if prompt.subject != pending.decision_player
        || prompt.minimum != 1
        || prompt.maximum != 1
        || prompt.allow_repetition
        || prompt.budget.is_some()
        || prompt.cancelable
        || prompt.modes != entry_values::color_modes_for(kind)
    {
        return Err(wrong);
    }
    Ok(())
}

fn validate_optional_sacrifice_or_damage(
    graph: &SemanticReferenceGraph,
    pack: &crate::CardPack,
) -> Result<(), PlayerViewError> {
    let Some(pending) = &graph.pending_object_group else {
        return Ok(());
    };
    let expected = pending.kind == ObjectGroupChoiceKind::SacrificePermanents
        && pending.minimum == 0
        && matches!(pending.subject, SemanticPendingSubject::ResolutionAbility(handle)
            if [
                vizier_rules::ActionKind::AnyPlayerMaySacrificePermanentsOrTakeDamage,
                vizier_rules::ActionKind::BatchOptionalSacrificeOrDamage,
            ]
            .into_iter()
            .any(|action| has_resolution_action(graph, pack, handle, action)));
    if pending.optional_sacrifice_or_damage != expected {
        return Err(Wrong("decision.object_group.optional_sacrifice_or_damage"));
    }
    Ok(())
}

fn has_resolution_action(
    graph: &SemanticReferenceGraph,
    pack: &crate::CardPack,
    handle: crate::AnalysisHandle,
    action: vizier_rules::ActionKind,
) -> bool {
    graph
        .stack
        .iter()
        .find(|entry| entry.object == handle)
        .and_then(|entry| entry.references.triggered.as_ref())
        .and_then(|trigger| pack.catalog().ability(trigger.definition))
        .and_then(|ability| ability.programs.resolution)
        .and_then(|program| pack.catalog().program(program))
        .is_some_and(|program| crate::game::program_action::contains(&program.operations, action))
}

fn validate_batch_optional_payments(
    graph: &SemanticReferenceGraph,
    pack: &crate::CardPack,
) -> Result<(), PlayerViewError> {
    use crate::BatchPaymentElection;
    use vizier_rules::ActionKind::BatchOptionalSacrificeOrDamage;

    let wrong = Wrong("decision.batch_optional_payments");
    let answers = &graph.pending_batch_optional_payment_answers;
    let batch_group = graph.pending_object_group.as_ref().is_some_and(|group| {
        group.optional_sacrifice_or_damage
            && matches!(group.subject, SemanticPendingSubject::ResolutionAbility(handle)
                if has_resolution_action(graph, pack, handle, BatchOptionalSacrificeOrDamage))
    });
    let batch_damage_payer = graph.pending_damage_order.as_ref().and_then(|damage| {
        let SemanticDamageOrderSubject::AbilityPayment { ability, payer, .. } = &damage.subject
        else {
            return None;
        };
        has_resolution_action(graph, pack, *ability, BatchOptionalSacrificeOrDamage)
            .then_some(*payer)
    });
    if answers.is_empty() {
        return if batch_damage_payer.is_none() {
            Ok(())
        } else {
            Err(wrong)
        };
    }
    if graph
        .decision_control
        .is_none_or(|control| control.authority != graph.viewer)
        || (!batch_group && batch_damage_payer.is_none())
        || batch_damage_payer.is_some_and(|payer| {
            answers
                .iter()
                .find(|answer| answer.election == BatchPaymentElection::Damage)
                .is_none_or(|answer| answer.player != payer)
        })
    {
        return Err(wrong);
    }

    let mut players = BTreeSet::new();
    let mut reserved = BTreeSet::new();
    for answer in answers {
        if !players.insert(answer.player)
            || !graph.players.iter().any(|row| row.id == answer.player)
        {
            return Err(wrong);
        }
        match &answer.election {
            BatchPaymentElection::Decline | BatchPaymentElection::Damage => {}
            BatchPaymentElection::Sacrifice(objects) => {
                if objects.is_empty()
                    || objects.iter().any(|handle| {
                        !reserved.insert(*handle)
                            || !graph.battlefield.iter().any(|row| row.handle == *handle)
                    })
                {
                    return Err(wrong);
                }
            }
        }
    }
    Ok(())
}

pub(super) fn validate(
    view: &MagicView,
    graph: &SemanticReferenceGraph,
) -> Result<(), PlayerViewError> {
    clash::validate(view, graph)?;
    public_library_piles::validate(view, graph)?;
    voting::validate(view, graph)?;
    validate_prior_group_subjects(graph)?;
    validate_continuation_kind(view, graph)?;
    validate_announcement_options(view, graph)?;
    validate_object_choice(view, graph)?;
    validate_object_group(view, graph)?;
    validate_mana_ability(view, graph)?;
    payment::validate(view, graph)?;
    validate_resolution_options(view, graph)?;
    validate_trigger_order(view, graph)?;
    match (&view.venture, &graph.pending_venture) {
        (None, None) => {}
        (None, Some(pending))
            if graph.decision_control.is_some_and(|control| {
                control.subject == pending.decision_player && control.authority != graph.viewer
            }) => {}
        (Some(visible), Some(pending))
            if visible.subject == pending.decision_player
                && visible.authority == graph.viewer
                && visible.options == pending.options => {}
        (Some(_) | None, Some(_)) | (Some(_), None) => {
            return Err(Wrong("decision.venture.options"));
        }
    }
    validate_proliferate(view, graph)?;
    validate_text_word(view, graph)?;
    validate_tap_state(view, graph)
}

fn validate_prior_group_subjects(graph: &SemanticReferenceGraph) -> Result<(), PlayerViewError> {
    let mut priors = graph
        .pending_object_group
        .iter()
        .flat_map(|choice| &choice.prior)
        .chain(
            graph
                .pending_discard_placement
                .iter()
                .flat_map(|choice| &choice.prior),
        );
    if priors.any(|choice| {
        !graph
            .players
            .iter()
            .any(|player| player.id == choice.decision_player)
    }) {
        return Err(Wrong("decision.object_group.prior_player"));
    }
    Ok(())
}

fn validate_continuation_kind(
    view: &MagicView,
    graph: &SemanticReferenceGraph,
) -> Result<(), PlayerViewError> {
    let (visible, matched) = if view.variable.is_some() {
        (true, graph.pending_variables.is_some())
    } else if view.mode.is_some() {
        (
            true,
            graph.pending_modes.is_some() || graph.pending_entry_values.is_some(),
        )
    } else if view.decision.is_some() {
        (
            true,
            graph.pending_targets.is_some()
                || graph.pending_entry_values.is_some()
                || graph.pending_public_library_piles.is_some()
                || graph
                    .pending_clash
                    .as_ref()
                    .is_some_and(|choice| choice.opponent.is_none()),
        )
    } else if view.object_choice.is_some() {
        (
            true,
            graph.pending_object_choice.is_some()
                || graph.pending_constrained_untap.is_some()
                || graph.pending_legend_rule.is_some(),
        )
    } else if view.value_choice.is_some() {
        (
            true,
            graph.pending_voting.is_some()
                || graph.pending_entry_values.is_some()
                || graph.pending_public_library_piles.is_some()
                || graph.pending_value_choice.is_some()
                || graph.pending_coin_flip.is_some(),
        )
    } else if view.tap_state.is_some() {
        (
            true,
            graph.pending_tap_state.is_some() || graph.pending_optional_untap.is_some(),
        )
    } else if view.basic_land_type.is_some() {
        (true, graph.pending_entry_values.is_some())
    } else if view.venture.is_some() {
        (true, graph.pending_venture.is_some())
    } else if view.proliferate.is_some() {
        (true, graph.pending_proliferate.is_some())
    } else if view.text_word.is_some() {
        (true, graph.pending_text_word.is_some())
    } else if view.mana_ability.is_some() {
        (true, graph.pending_mana_ability_choice.is_some())
    } else if view.damage_order.is_some() {
        (true, graph.pending_damage_order.is_some())
    } else if view.replacement.is_some() {
        (
            true,
            graph.pending_draw_replacement.is_some()
                || graph.pending_turn_replacement.is_some()
                || graph.pending_life_gain_replacement.is_some()
                || graph.pending_death_replacement.is_some()
                || graph.pending_destruction_protection.is_some(),
        )
    } else if view.object_group.is_some() {
        (
            true,
            graph.pending_voting.is_some()
                || graph.pending_public_library_piles.is_some()
                || graph.pending_object_group.is_some()
                || graph
                    .pending_clash
                    .as_ref()
                    .is_some_and(|choice| choice.opponent.is_some())
                || graph.pending_opening_bottom.is_some()
                || graph.pending_cleanup_discard.is_some(),
        )
    } else if view.component.is_some() {
        (true, graph.pending_component_choice.is_some())
    } else if view.trigger_order.is_some() {
        (true, graph.pending_trigger_order.is_some())
    } else if view.discard_placement.is_some() {
        (true, graph.pending_discard_placement.is_some())
    } else if view.payment.is_some() {
        (true, graph.pending_payment.is_some())
    } else {
        (false, true)
    };
    let control = super::super::visible_decision(view)?.map(|scope| SemanticDecisionControl {
        subject: scope.subject,
        authority: scope.authority,
    });
    if control.is_some_and(|control| Some(control) != graph.decision_control) {
        return Err(Wrong("decision.control"));
    }
    let public_wait = !visible && permitted_public_wait(graph);
    if !matched
        || graph.pending_continuation_count() != u8::from(visible || public_wait)
        || (!visible
            && graph
                .decision_control
                .is_some_and(|control| control.authority == view.viewer))
    {
        crate::fault_capture::note_subject(|| {
            format!(
                "recipient continuation mismatch: visible={visible}, matched={matched}, count={}, public_wait={public_wait}; view object={}, group={}, payment={}, variable={}, mode={}, target={}; graph object={}, group={}, payment={}, variable={}, mode={}, target={}",
                graph.pending_continuation_count(),
                view.object_choice.is_some(),
                view.object_group.is_some(),
                view.payment.is_some(),
                view.variable.is_some(),
                view.mode.is_some(),
                view.decision.is_some(),
                graph.pending_object_choice.is_some(),
                graph.pending_object_group.is_some(),
                graph.pending_payment.is_some(),
                graph.pending_variables.is_some(),
                graph.pending_modes.is_some(),
                graph.pending_targets.is_some(),
            )
        });
        return Err(Wrong("decision.continuation"));
    }
    Ok(())
}

fn permitted_public_wait(graph: &SemanticReferenceGraph) -> bool {
    graph
        .decision_control
        .is_some_and(|control| control.authority != graph.viewer)
        && (crate::game::dredge::public_wait(graph)
            || crate::game::loss_replacement::public_order(graph, None)
            || graph.bidding.is_some()
            || graph.pending_venture.is_some()
            || graph.pending_object_group.as_ref().is_some_and(|pending| {
                pending.resource_payment.is_some() && pending.candidates.is_empty()
            })
            || public_devour_wait::permitted(graph)
            || public_boundary_group(graph)
            || graph.damage_recipient_player().is_some()
            || commander_redirect_group(graph)
            || public_revealed_wait::permitted(graph)
            || public_revealed_wait::graveyard_order(graph)
            || creature_types::piles::permitted(graph)
            || draw_return_choice::permitted(graph)
            || draw_cast_wait(graph)
            || exile_face_wait(graph)
            || public_object_wait::permitted(graph)
            || creature_types::public_wait(graph)
            || graph
                .pending_entry_values
                .as_ref()
                .is_some_and(|pending| pending.chosen.is_empty())
            || graph.pending_modes.as_ref().is_some_and(|pending| {
                matches!(
                    pending.subject,
                    SemanticPendingSubject::ResolutionSpell(_)
                        | SemanticPendingSubject::ResolutionAbility(_)
                )
            }))
}

fn validate_text_word(
    view: &MagicView,
    graph: &SemanticReferenceGraph,
) -> Result<(), PlayerViewError> {
    match (&view.text_word, &graph.pending_text_word) {
        (None, None) => Ok(()),
        (Some(visible), Some(pending)) => {
            if visible.subject != pending.decision_player
                || visible.authority != graph.viewer
                || visible.cancelable
                || visible.target != pending.target.0
                || visible.domain != pending.domain
            {
                return Err(Wrong("decision.text_word.options"));
            }
            Ok(())
        }
        (Some(_), None) => Err(Wrong("decision.text_word.continuation")),
        (None, Some(_)) => Err(Wrong("decision.text_word.missing")),
    }
}

fn validate_tap_state(
    view: &MagicView,
    graph: &SemanticReferenceGraph,
) -> Result<(), PlayerViewError> {
    let pending = match (&graph.pending_tap_state, &graph.pending_optional_untap) {
        (Some(pending), None) => Some((pending.decision_player, pending.target.0, true)),
        (None, Some(pending)) => Some((pending.decision_player, pending.target.0, false)),
        (None, None) => None,
        (Some(_), Some(_)) => return Err(Wrong("decision.tap_state.continuation")),
    };
    match (&view.tap_state, pending) {
        (None, None) => Ok(()),
        (Some(visible), Some((player, target, cancelable))) => {
            if visible.subject != player
                || visible.authority != graph.viewer
                || visible.target != target
                || visible.cancelable != cancelable
            {
                return Err(Wrong("decision.tap_state.options"));
            }
            Ok(())
        }
        (Some(_), None) => Err(Wrong("decision.tap_state.continuation")),
        (None, Some(_)) => Err(Wrong("decision.tap_state.missing")),
    }
}

fn validate_trigger_order(
    view: &MagicView,
    graph: &SemanticReferenceGraph,
) -> Result<(), PlayerViewError> {
    match (&view.trigger_order, &graph.pending_trigger_order) {
        (None, None) => Ok(()),
        (Some(visible), Some(pending)) => {
            if visible.subject != pending.decision_player
                || visible.authority != graph.viewer
                || visible.candidates.len()
                    != pending
                        .queued
                        .iter()
                        .take_while(|queued| queued.controller() == pending.decision_player)
                        .count()
                || visible
                    .candidates
                    .iter()
                    .zip(&pending.queued)
                    .enumerate()
                    .any(|(index, (candidate, queued))| {
                        u32::try_from(index + 1) != Ok(candidate.id)
                            || match queued {
                                crate::SemanticQueuedTrigger::Card {
                                    source,
                                    announcement,
                                } => {
                                    candidate.ability != Some(announcement.definition)
                                        || candidate.source.is_some_and(|handle| {
                                            *source
                                                != SemanticObjectReference::Present(
                                                    crate::AnalysisHandle(handle),
                                                )
                                        })
                                }
                                crate::SemanticQueuedTrigger::Inherent(announcement) => {
                                    candidate.ability.is_some()
                                        || candidate.source.is_some()
                                        || !graph
                                            .players
                                            .iter()
                                            .any(|player| player.id == announcement.controller)
                                }
                            }
                    })
            {
                return Err(Wrong("decision.trigger_order.options"));
            }
            Ok(())
        }
        (None, Some(_)) if crate::game::loss_replacement::public_order(graph, None) => Ok(()),
        (Some(_), None) | (None, Some(_)) => Err(Wrong("decision.trigger_order.continuation")),
    }
}

fn validate_announcement_options(
    view: &MagicView,
    graph: &SemanticReferenceGraph,
) -> Result<(), PlayerViewError> {
    if let Some(decision) = &view.variable {
        let pending = graph
            .pending_variables
            .as_ref()
            .ok_or(Wrong("decision.variable.continuation"))?;
        if decision.subject != pending.decision_player || decision.variables != pending.variables {
            return Err(Wrong("decision.variable.options"));
        }
    } else if graph.pending_variables.is_some() && graph.bidding.is_none() {
        return Err(Wrong("decision.variable.missing"));
    }
    if let Some(pending) = &graph.pending_value_choice
        && !(view.value_choice.is_none()
            && graph
                .decision_control
                .is_some_and(|control| control.authority != graph.viewer)
            && creature_types::public_wait(graph))
    {
        let decision = view
            .value_choice
            .as_ref()
            .ok_or(Wrong("decision.value_choice.missing"))?;
        if decision.subject != pending.decision_player
            || decision.authority != graph.viewer
            || decision.candidates != pending.candidates
        {
            return Err(Wrong("decision.value_choice.options"));
        }
    }
    if let Some(decision) = &view.mode {
        if let Some(pending) = &graph.pending_modes {
            if decision.subject != pending.decision_player
                || decision.minimum != pending.minimum
                || decision.maximum != pending.maximum
                || decision.modes != pending.modes
            {
                return Err(Wrong("decision.mode.options"));
            }
        } else if graph.pending_entry_values.is_none() && graph.pending_clash.is_none() {
            return Err(Wrong("decision.mode.continuation"));
        }
    }
    if let Some(decision) = &view.decision {
        if let Some(pending) = &graph.pending_targets {
            validate_targets(decision, pending)?;
        } else if graph.pending_entry_values.is_none()
            && graph.pending_clash.is_none()
            && graph.pending_public_library_piles.is_none()
        {
            return Err(Wrong("decision.targets.continuation"));
        }
    } else if graph.pending_targets.is_some() {
        return Err(Wrong("decision.targets.missing"));
    }
    if let Some(decision) = &view.component {
        let pending = graph
            .pending_component_choice
            .as_ref()
            .ok_or(Wrong("decision.component.continuation"))?;
        let mut definitions = decision
            .candidates
            .iter()
            .map(|candidate| candidate.definition)
            .collect::<Vec<_>>();
        definitions.sort_unstable();
        if decision.subject != pending.decision_player
            || decision.authority != graph.viewer
            || definitions != pending.candidates
            || !component::origin_matches(graph, pending)
        {
            return Err(Wrong("decision.component.options"));
        }
    } else if graph.pending_component_choice.is_some() {
        return Err(Wrong("decision.component.missing"));
    }
    Ok(())
}

fn validate_object_choice(
    view: &MagicView,
    graph: &SemanticReferenceGraph,
) -> Result<(), PlayerViewError> {
    let choices = [
        graph
            .pending_object_choice
            .as_ref()
            .map(|choice| (choice.decision_player, choice.candidates.as_slice())),
        graph
            .pending_constrained_untap
            .as_ref()
            .map(|choice| (choice.decision_player, choice.candidates.as_slice())),
        graph
            .pending_legend_rule
            .as_ref()
            .map(|choice| (choice.decision_player, choice.candidates.as_slice())),
    ];
    let mut choices = choices.into_iter().flatten();
    let pending = choices.next();
    if choices.next().is_some() {
        return Err(Wrong("decision.object_choice.continuation"));
    }
    match (&view.object_choice, pending) {
        (None, None) => Ok(()),
        (Some(visible), Some((player, candidates))) => {
            if visible.subject != player
                || visible.authority != graph.viewer
                || !handles_match(
                    &visible.chosen,
                    graph
                        .pending_legend_rule
                        .as_ref()
                        .map_or(&[], |choice| choice.chosen.as_slice()),
                )
                || !handles_match(&visible.candidates, candidates)
            {
                return Err(Wrong("decision.object_choice.options"));
            }
            Ok(())
        }
        (Some(_), None) => Err(Wrong("decision.object_choice.continuation")),
        (None, Some(_)) if draw_cast_wait(graph) || public_object_wait::permitted(graph) => Ok(()),
        (None, Some(_)) => Err(Wrong("decision.object_choice.missing")),
    }
}

fn validate_object_group(
    view: &MagicView,
    graph: &SemanticReferenceGraph,
) -> Result<(), PlayerViewError> {
    if graph.pending_clash.is_some()
        || graph.pending_voting.is_some()
        || graph.pending_public_library_piles.is_some()
    {
        return Ok(());
    }
    let Some(visible) = &view.object_group else {
        return if graph.pending_object_group.as_ref().is_some_and(|pending| {
            !(public_devour_wait::permitted(graph)
                || ((public_boundary_group(graph)
                    || graph.damage_recipient_player().is_some()
                    || commander_redirect_group(graph))
                    && graph
                        .decision_control
                        .is_some_and(|control| control.authority != graph.viewer))
                || public_revealed_wait::permitted(graph)
                || public_revealed_wait::graveyard_order(graph)
                || creature_types::piles::permitted(graph)
                || draw_return_choice::permitted(graph)
                || (pending.resource_payment.is_some()
                    && pending.candidates.is_empty()
                    && graph
                        .decision_control
                        .is_some_and(|control| control.authority != graph.viewer)))
        }) || graph.pending_opening_bottom.is_some()
        {
            Err(Wrong("decision.object_group.missing"))
        } else {
            Ok(())
        };
    };
    if let Some(pending) = &graph.pending_object_group {
        // Spell-entry selections are mandatory. Optional resolution object
        // costs belong to an ability; CostPayment alone does not permit cancel.
        let cancelable = pending.optional_sacrifice_or_damage
            || (pending.kind == ObjectGroupChoiceKind::CostPayment
                && !pending.mandatory_payment
                && !matches!(pending.subject, SemanticPendingSubject::ResolutionSpell(_)));
        if visible.subject != pending.decision_player
            || visible.authority != graph.viewer
            || visible.kind != pending.kind
            || visible.minimum != pending.minimum
            || visible.maximum != pending.maximum
            || visible.ordered != pending.ordered
            || visible.cancelable != cancelable
            || visible.mulligan_again_available.is_some()
            || !handles_match(&visible.candidates, &pending.candidates)
            || !visible_prior_matches_graph(visible, pending)
        {
            return Err(Wrong("decision.object_group.options"));
        }
    } else if let Some(pending) = &graph.pending_opening_bottom {
        let hand = graph
            .recipient_hand
            .iter()
            .map(|card| card.handle)
            .collect::<BTreeSet<_>>();
        let candidates = pending.candidates.iter().copied().collect::<BTreeSet<_>>();
        if visible.subject != pending.decision_player
            || visible.authority != graph.viewer
            || visible.kind
                != if pending.begins_on_battlefield {
                    ObjectGroupChoiceKind::PutPermanentFromHand
                } else {
                    ObjectGroupChoiceKind::OpeningHandBottom
                }
            || visible.minimum
                != if pending.begins_on_battlefield {
                    0
                } else {
                    pending.count
                }
            || visible.maximum != pending.count
            || !visible.ordered
            || visible.cancelable
            || visible.mulligan_again_available.is_some() == pending.begins_on_battlefield
            || !visible.prior_selections.is_empty()
            || pending.candidates.windows(2).any(|pair| pair[0] >= pair[1])
            || (!pending.begins_on_battlefield && candidates != hand)
            || !candidates.is_subset(&hand)
            || visible.candidates.len() != pending.candidates.len()
            || visible.candidates.iter().copied().collect::<BTreeSet<_>>()
                != pending.candidates.iter().map(|handle| handle.0).collect()
        {
            return Err(Wrong("decision.object_group.options"));
        }
    } else if graph.pending_cleanup_discard.is_none() {
        return Err(Wrong("decision.object_group.continuation"));
    }
    Ok(())
}

fn handles_match(visible: &[u64], bound: &[crate::AnalysisHandle]) -> bool {
    visible
        .iter()
        .copied()
        .eq(bound.iter().map(|handle| handle.0))
}

/// A boundary question whose candidates every player sees: the return of a
/// commander, or the host of a permanent that was turned face up.
fn public_boundary_group(graph: &SemanticReferenceGraph) -> bool {
    commander_return_group(graph) || face_up_host_group(graph)
}

fn face_up_host_group(graph: &SemanticReferenceGraph) -> bool {
    graph.pending_object_group.as_ref().is_some_and(|group| {
        group.kind == ObjectGroupChoiceKind::FaceUpHost
            && group.subject == SemanticPendingSubject::TurnBoundary
            && group.minimum == 0
            && group.maximum == 1
            && !group.ordered
            && !group.candidates.is_empty()
            && group.source.is_none()
            && group.mode_position.is_none()
            && !group.optional_sacrifice_or_damage
            && !group.mandatory_payment
            && group.resource_payment.is_none()
            && group.combat_declaration.is_none()
            && group.prior.is_empty()
            && group.prior_placements.is_empty()
            && group.inspected.is_empty()
    })
}

/// CR 903.9b. The question of a resolving object whose commanders this viewer
/// sees. Another viewer only sees that a player decides.
fn commander_redirect_group(graph: &SemanticReferenceGraph) -> bool {
    graph.pending_object_group.as_ref().is_some_and(|group| {
        group.kind == ObjectGroupChoiceKind::CommanderReturn
            && matches!(
                group.subject,
                SemanticPendingSubject::ResolutionSpell(_)
                    | SemanticPendingSubject::ResolutionAbility(_)
            )
            && group.candidates.iter().all(|handle| {
                graph
                    .commanders
                    .iter()
                    .any(|commander| commander.object == *handle)
            })
    })
}

fn commander_return_group(graph: &SemanticReferenceGraph) -> bool {
    use crate::state::{
        Duration, TypedValue, ZoneKind,
        commander::{COMMANDER_RETURN_ARRIVAL, COMMANDER_RETURN_RULE},
    };
    let Some(group) = graph.pending_object_group.as_ref() else {
        return false;
    };
    group.kind == ObjectGroupChoiceKind::CommanderReturn
        && group.subject == SemanticPendingSubject::TurnBoundary
        && group.minimum == 0
        && !group.ordered
        && !group.candidates.is_empty()
        && usize::try_from(group.maximum).ok() == Some(group.candidates.len())
        && group.source.is_none()
        && group.mode_position.is_none()
        && !group.optional_sacrifice_or_damage
        && !group.mandatory_payment
        && group.resource_payment.is_none()
        && group.combat_declaration.is_none()
        && group.prior.is_empty()
        && group.prior_placements.is_empty()
        && group.inspected.is_empty()
        && group
            .candidates
            .iter()
            .copied()
            .collect::<BTreeSet<_>>()
            .len()
            == group.candidates.len()
        && group.candidates.iter().all(|handle| {
            graph
                .commanders
                .iter()
                .any(|commander| commander.object == *handle && commander.component_index == 0)
                && graph.zones.iter().any(|zone| {
                    graph.locations.regions.iter().any(|region| {
                        region.handle == zone.location.region
                            && matches!(
                                region.configuration.kind,
                                ZoneKind::Graveyard | ZoneKind::Exile
                            )
                    }) && zone.cards.iter().any(|card| {
                        card.handle == *handle
                            && card.owner == group.decision_player
                            && card.designations.iter().any(|row| {
                                row.kind == COMMANDER_RETURN_ARRIVAL
                                    && row.slot == 0
                                    && row.value == TypedValue::Bool(false)
                                    && row.duration == Duration::Permanent
                                    && row.source
                                        == crate::SemanticCostSource::Rule(COMMANDER_RETURN_RULE)
                            })
                    })
                })
        })
}

fn validate_mana_ability(
    view: &MagicView,
    graph: &SemanticReferenceGraph,
) -> Result<(), PlayerViewError> {
    match (&view.mana_ability, &graph.pending_mana_ability_choice) {
        (None, None) => Ok(()),
        (Some(visible), Some(pending)) => {
            if visible.subject != pending.decision_player
                || visible.authority != graph.viewer
                || visible.sources.len() != pending.candidates.len()
                || visible
                    .sources
                    .iter()
                    .zip(&pending.candidates)
                    .enumerate()
                    .any(|(index, (source, bound))| {
                        let id = u64::try_from(index)
                            .ok()
                            .and_then(|index| index.checked_add(1))
                            .and_then(|ordinal| {
                                visible
                                    .revision
                                    .0
                                    .checked_mul(1_000_000)?
                                    .checked_add(ordinal)
                            });
                        id != Some(source.id)
                            || source.source != Some(bound.source.0)
                            || source.effect_handle.is_some()
                            || source.special_source.is_some()
                            || source.ability_ordinal != bound.ability_ordinal
                            || source.mana_kind != bound.mana_kind
                    })
            {
                return Err(Wrong("decision.mana_ability.options"));
            }
            Ok(())
        }
        (Some(_), None) => Err(Wrong("decision.mana_ability.continuation")),
        (None, Some(_)) => Err(Wrong("decision.mana_ability.missing")),
    }
}

fn visible_prior_matches_graph(
    visible: &crate::VisibleObjectGroupDecision,
    pending: &crate::SemanticPendingObjectGroup,
) -> bool {
    // The client shows only earlier public choices in the current stage;
    // the root retains every earlier choice needed to resume resolution.
    let mut prior = pending.prior.iter();
    visible.prior_selections.iter().all(|selection| {
        prior.by_ref().any(|bound| {
            selection.player == bound.decision_player
                && handles_match(&selection.objects, &bound.selected)
        })
    })
}

fn validate_death_replacement(
    decision: &crate::VisibleReplacementDecision,
    graph: &SemanticReferenceGraph,
    pending: &crate::SemanticPendingDeathReplacement,
) -> Result<(), PlayerViewError> {
    use crate::SemanticDeathOption;
    let permanent = |handle| graph.battlefield.iter().any(|row| row.handle == handle);
    if decision.subject != pending.decision_player
        || decision.options.len() != pending.options.len()
        || !permanent(pending.target)
        || pending.stack_object.is_some_and(|stack_object| {
            graph
                .stack
                .last()
                .is_none_or(|row| row.object != stack_object)
        })
        || pending
            .prior_objects
            .iter()
            .any(|&object| !permanent(object))
        || pending.prior.iter().any(|answer| !permanent(answer.target))
    {
        return Err(Wrong("decision.replacement.death"));
    }
    for (index, (visible, expected)) in decision.options.iter().zip(&pending.options).enumerate() {
        let (kind, source) = match *expected {
            SemanticDeathOption::Exile { effect, source } => {
                if !graph.effects.iter().any(|row| row.id == effect) {
                    return Err(Wrong("decision.replacement.death.effect"));
                }
                (ReplacementChoiceKind::DeathExile, source)
            }
            SemanticDeathOption::ReturnToHand(source) => {
                if !permanent(source) {
                    return Err(Wrong("decision.replacement.death.source"));
                }
                (ReplacementChoiceKind::DeathReturnToHand, Some(source))
            }
            SemanticDeathOption::FinalityCounter(source) => {
                if source != pending.target {
                    return Err(Wrong("decision.replacement.death.source"));
                }
                (ReplacementChoiceKind::DeathExile, Some(source))
            }
            SemanticDeathOption::GraveyardExile(source) => {
                if !permanent(source) {
                    return Err(Wrong("decision.replacement.death.source"));
                }
                (ReplacementChoiceKind::DeathExile, Some(source))
            }
            SemanticDeathOption::Library { source, .. } => {
                if source != pending.target {
                    return Err(Wrong("decision.replacement.death.source"));
                }
                (ReplacementChoiceKind::DeathToLibrary, Some(source))
            }
        };
        if usize::try_from(visible.id).ok() != Some(index + 1)
            || visible.kind != kind
            || visible.source != source.map(|source| source.0)
        {
            return Err(Wrong("decision.replacement.death.options"));
        }
    }
    Ok(())
}

fn validate_resolution_options(
    view: &MagicView,
    graph: &SemanticReferenceGraph,
) -> Result<(), PlayerViewError> {
    if let Some(decision) = &view.damage_order {
        let pending = graph
            .pending_damage_order
            .as_ref()
            .ok_or(Wrong("decision.damage_order.continuation"))?;
        if decision.subject != pending.decision_player
            || decision.options.len() != pending.options.len()
            || decision
                .options
                .iter()
                .zip(&pending.options)
                .any(|(visible, bound)| {
                    visible.id != bound.id
                        || visible.kind != bound.kind
                        || visible.basis != bound.basis
                        || visible.source != bound.source.map(|handle| handle.0)
                })
        {
            return Err(Wrong("decision.damage_order.options"));
        }
    } else if graph.pending_damage_order.is_some() {
        return Err(Wrong("decision.damage_order.missing"));
    }
    if let Some(decision) = &view.replacement {
        if let Some(pending) = &graph.pending_death_replacement {
            validate_death_replacement(decision, graph, pending)?;
        } else if let Some(pending) = &graph.pending_destruction_protection {
            destruction_protection::validate(decision, graph, pending)?;
        } else {
            let (player, kind, sources) =
                if let Some(pending) = &graph.pending_draw_replacement {
                    if pending
                        .prior
                        .iter()
                        .filter_map(|answer| answer.source)
                        .any(|source| {
                            !graph.battlefield.iter().any(|row| row.handle == source)
                                && !graph
                                    .zones
                                    .iter()
                                    .any(|zone| zone.cards.iter().any(|row| row.handle == source))
                        })
                    {
                        return Err(Wrong("decision.replacement.prior_source"));
                    }
                    match pending.stack_object {
                        Some(stack_object)
                            if graph
                                .stack
                                .last()
                                .is_some_and(|row| row.object == stack_object)
                                && view
                                    .stack
                                    .last()
                                    .is_some_and(|row| row.handle == stack_object.0) => {}
                        None if graph.stack.is_empty() && view.stack.is_empty() => {}
                        Some(_) | None => return Err(Wrong("decision.replacement.origin")),
                    }
                    (
                        pending.decision_player,
                        ReplacementChoiceKind::SkipDraw,
                        pending.options.as_slice(),
                    )
                } else if let Some(pending) = &graph.pending_life_gain_replacement {
                    if graph
                        .stack
                        .last()
                        .is_none_or(|row| row.object != pending.stack_object)
                        || view
                            .stack
                            .last()
                            .is_none_or(|row| row.handle != pending.stack_object.0)
                        || pending.options.iter().chain(&pending.prior).any(|source| {
                            !graph.battlefield.iter().any(|row| row.handle == *source)
                        })
                    {
                        return Err(Wrong("decision.replacement.life_gain"));
                    }
                    if !pending.valid_token_order()
                        || !decision
                            .options
                            .iter()
                            .zip(&pending.options)
                            .enumerate()
                            .all(|(index, (option, &source))| {
                                pending.matches_copy_role(index, source, option.kind)
                            })
                    {
                        return Err(Wrong("decision.replacement.token_copy"));
                    }
                    // The order of count rules is asked the same way.
                    let kind = if pending.counted {
                        ReplacementChoiceKind::CountMultiplied
                    } else {
                        ReplacementChoiceKind::LifeGainWithDraw
                    };
                    (pending.decision_player, kind, pending.options.as_slice())
                } else if let Some(pending) = &graph.pending_turn_replacement {
                    (
                        pending.decision_player,
                        ReplacementChoiceKind::SkipTurn,
                        pending.options.as_slice(),
                    )
                } else {
                    return Err(Wrong("decision.replacement.continuation"));
                };
            if decision.subject != player
                || !replacement_options_match(&decision.options, kind, sources)
            {
                return Err(Wrong("decision.replacement.options"));
            }
        }
    } else if graph.pending_turn_replacement.is_some()
        || graph.pending_life_gain_replacement.is_some()
        || graph.pending_death_replacement.is_some()
        || graph.pending_destruction_protection.is_some()
        || (graph.pending_draw_replacement.is_some()
            && graph
                .decision_control
                .is_none_or(|control| control.authority == graph.viewer))
    {
        return Err(Wrong("decision.replacement.missing"));
    }
    if let Some(pending) = &graph.pending_cleanup_discard {
        let decision = view
            .object_group
            .as_ref()
            .ok_or(Wrong("decision.cleanup_discard.missing"))?;
        if decision.subject != pending.decision_player
            || decision.authority != graph.viewer
            || decision.kind != ObjectGroupChoiceKind::CleanupDiscard
            || decision.minimum != pending.count
            || decision.maximum != pending.count
            || decision.ordered
            || decision.cancelable
            || !decision.prior_selections.is_empty()
            || pending.candidates.windows(2).any(|pair| pair[0] >= pair[1])
            || decision.candidates.len() != pending.candidates.len()
            || decision.candidates.iter().copied().collect::<BTreeSet<_>>()
                != pending.candidates.iter().map(|handle| handle.0).collect()
        {
            return Err(Wrong("decision.cleanup_discard.options"));
        }
    }
    if let Some(decision) = &view.discard_placement {
        let pending = graph
            .pending_discard_placement
            .as_ref()
            .ok_or(Wrong("decision.discard_placement.continuation"))?;
        if decision.subject != pending.decision_player
            || decision.authority != graph.viewer
            || decision.cancelable
            || decision.cards
                != pending
                    .cards
                    .iter()
                    .map(|handle| handle.0)
                    .collect::<Vec<_>>()
        {
            return Err(Wrong("decision.discard_placement.cards"));
        }
    } else if graph.pending_discard_placement.is_some() {
        return Err(Wrong("decision.discard_placement.missing"));
    }
    Ok(())
}

fn replacement_options_match(
    visible: &[VisibleReplacementOption],
    kind: ReplacementChoiceKind,
    sources: &[crate::AnalysisHandle],
) -> bool {
    visible.len() == sources.len()
        && visible
            .iter()
            .zip(sources)
            .enumerate()
            .all(|(index, (option, source))| {
                u32::try_from(index)
                    .ok()
                    .and_then(|index| index.checked_add(1))
                    == Some(option.id)
                    // Each replacement of one life gain names its own outcome,
                    // which the recipient root derives from the source.
                    && (option.kind == kind
                        || (kind.is_life_gain() && option.kind.is_life_gain())
                        || (kind.is_count() && option.kind.is_count()))
                    && option.source == Some(source.0)
            })
}

fn validate_targets(
    decision: &crate::VisibleTargetDecision,
    pending: &crate::SemanticPendingTargets,
) -> Result<(), PlayerViewError> {
    if decision.subject != pending.decision_player || decision.groups.len() != pending.groups.len()
    {
        return Err(Wrong("decision.targets.groups"));
    }
    let mut options = Vec::new();
    for (visible, group) in decision.groups.iter().zip(&pending.groups) {
        let candidates = group
            .legal_targets
            .iter()
            .map(target)
            .collect::<Result<Vec<_>, _>>()?;
        let partitions = group
            .candidate_partitions
            .iter()
            .map(|partition| partition.iter().map(target).collect())
            .collect::<Result<Vec<Vec<VisibleTarget>>, _>>()?;
        let maximum = if group.allow_repeated {
            group.maximum
        } else {
            group
                .maximum
                .min(u32::try_from(candidates.len()).unwrap_or(u32::MAX))
        };
        if visible.id != group.id
            || visible.minimum != group.minimum
            || visible.maximum != maximum
            || visible.ordered != group.ordered
            || visible.allow_repeated != group.allow_repeated
            || visible.candidates != candidates
            || visible.candidate_partitions != partitions
            || visible.relations
                != group
                    .relations
                    .iter()
                    .map(|relation| {
                        Ok(TargetGroupRelation {
                            rule: relation.rule,
                            members: relation
                                .members
                                .iter()
                                .map(|(member, values)| Ok((target(member)?, values.clone())))
                                .collect::<Result<Vec<_>, PlayerViewError>>()?,
                        })
                    })
                    .collect::<Result<Vec<_>, PlayerViewError>>()?
            || visible.division_total != group.division_total
            || visible.division_at_most != group.division_at_most
        {
            return Err(Wrong("decision.targets.options"));
        }
        options.extend(candidates);
    }
    if decision.options != options {
        return Err(Wrong("decision.targets.options"));
    }
    if decision
        .groups
        .iter()
        .any(|group| !group.candidate_partitions.is_empty())
        && decision.bounded_undivided_selections(0).is_err()
    {
        return Err(Wrong("decision.targets.candidate_partitions"));
    }
    Ok(())
}

fn target(value: &SemanticReferenceTarget) -> Result<VisibleTarget, PlayerViewError> {
    match value {
        SemanticReferenceTarget::Player(player) => Ok(VisibleTarget::Player(*player)),
        SemanticReferenceTarget::Object(SemanticObjectReference::Present(handle)) => {
            Ok(VisibleTarget::Handle(handle.0))
        }
        SemanticReferenceTarget::Object(SemanticObjectReference::Snapshot(_))
        | SemanticReferenceTarget::Team(_)
        | SemanticReferenceTarget::DepartedAbility => Err(Wrong("decision.targets.candidate")),
    }
}

fn validate_proliferate(
    view: &MagicView,
    graph: &SemanticReferenceGraph,
) -> Result<(), PlayerViewError> {
    match (&view.proliferate, &graph.pending_proliferate) {
        (None, None) => Ok(()),
        (Some(visible), Some(pending))
            if visible.subject == pending.decision_player
                && visible.authority == graph.viewer
                && visible.objects == pending.objects.iter().map(|h| h.0).collect::<Vec<_>>()
                && visible.players == pending.players =>
        {
            Ok(())
        }
        (Some(_) | None, Some(_)) | (Some(_), None) => Err(Wrong("decision.proliferate.options")),
    }
}

fn draw_cast_wait(graph: &SemanticReferenceGraph) -> bool {
    let (Some(source), Some(choice), Some(control)) = (
        &graph.draw_cast_source,
        &graph.pending_object_choice,
        graph.decision_control,
    ) else {
        return false;
    };
    control.authority != graph.viewer
        && control.subject == source.player
        && choice.decision_player == source.player
        && choice.origin == crate::SemanticObjectChoiceOrigin::EvaluatedDrawCast
        && source.selected.is_none()
        && !choice.candidates.is_empty()
        && choice.candidates.iter().all(|id| source.drawn.contains(id))
        && choice.chosen.is_empty()
        && choice.inspected.is_empty()
        && choice.ordered_inspection.is_empty()
}

fn exile_face_wait(graph: &SemanticReferenceGraph) -> bool {
    let (Some(source), Some(choice), Some(control)) = (
        &graph.draw_cast_source,
        &graph.pending_modes,
        graph.decision_control,
    ) else {
        return false;
    };
    !source.copied
        && control.subject == source.player
        && choice.decision_player == source.player
        && choice.command_player == source.command_player
        && source.selected.is_some_and(|card| {
            choice.subject == SemanticPendingSubject::Cast(card) && source.drawn.contains(&card)
        })
        && choice.minimum == 1
        && choice.maximum == 1
        && choice.collect_evidence.is_none()
        && choice.gift == crate::state::GiftPromise::Unannounced
        && crate::game::resolution_evaluation::exile_play::faces::public_mode_ids(&choice.modes)
}

fn validate_exile_face_wait(
    graph: &SemanticReferenceGraph,
    pack: &crate::CardPack,
) -> Result<(), PlayerViewError> {
    if !exile_face_wait(graph) {
        return Ok(());
    }
    let source = graph.draw_cast_source.as_ref().expect("exile face source");
    let reference = SemanticObjectReference::Present(source.source);
    // An offer of a set has no exile receipt. Its chooser sees the offered
    // cards, and no other recipient gets this source.
    if offers_plays(graph, pack, source.source) {
        return if graph
            .decision_control
            .is_some_and(|control| control.authority == graph.viewer)
            && graph.resolving == Some(crate::SemanticResolvingReference::Object(reference))
        {
            Ok(())
        } else {
            Err(Wrong("decision.offer_face.source"))
        };
    }
    let check = || {
        let (entry, bound) = exile_producer(graph, pack, source.source)?;
        let receipt = &entry.references.ordered;
        let public = graph
            .decision_control
            .is_some_and(|control| control.authority == graph.viewer)
            || graph
                .zones
                .iter()
                .flat_map(|zone| &zone.cards)
                .find(|row| Some(row.handle) == source.selected)
                .and_then(|row| row.representation.card_definition())
                .is_some_and(|card| {
                    crate::game::resolution_evaluation::exile_play::faces::public_land_forms(
                        pack, card,
                    )
                });
        Some(
            public
                && graph.resolving == Some(crate::SemanticResolvingReference::Object(reference))
                && source.count <= bound
                && receipt.len() <= usize::from(bound)
                && source.drawn.iter().all(|handle| {
                    receipt.contains(&SemanticReferenceTarget::Object(
                        SemanticObjectReference::Present(*handle),
                    ))
                }),
        )
    };
    if check() == Some(true) {
        Ok(())
    } else {
        Err(Wrong("decision.exile_face.receipt"))
    }
}

/// The resolving row of an offer and the program that makes it.
fn offer_producer<'a>(
    graph: &'a SemanticReferenceGraph,
    pack: &'a crate::CardPack,
    source: crate::AnalysisHandle,
) -> Option<(
    &'a crate::SemanticStackReferences,
    vizier_content_magic::ProgramId,
)> {
    let entry = graph.stack.iter().find(|row| row.object == source)?;
    let ability = entry
        .references
        .triggered
        .as_ref()
        .map(|trigger| trigger.definition)
        .or_else(|| {
            entry
                .references
                .activated
                .as_ref()
                .map(|activation| activation.definition)
        })
        .and_then(|id| pack.catalog().ability(id))
        .or_else(|| {
            pack.spell_ability_of_face(entry.spell.as_ref()?.representation.known()?.face.face)
        })?;
    Some((entry, ability.primary_program()?))
}

fn offers_plays(
    graph: &SemanticReferenceGraph,
    pack: &crate::CardPack,
    source: crate::AnalysisHandle,
) -> bool {
    offer_producer(graph, pack, source)
        .and_then(|(_, program)| pack.verified_program(program))
        // The offer can be inside a branch, as after "if you do".
        .is_some_and(|(program, _)| {
            crate::game::program_action::contains(
                &program.operations,
                vizier_rules::ActionKind::OfferPlays,
            )
        })
}

fn exile_producer<'a>(
    graph: &'a SemanticReferenceGraph,
    pack: &'a crate::CardPack,
    source: crate::AnalysisHandle,
) -> Option<(&'a crate::SemanticStackReferences, u16)> {
    let (entry, program) = offer_producer(graph, pack, source)?;
    let bound = crate::game::resolution_evaluation::exile_play::receipt_bound(pack, program)?;
    Some((entry, bound))
}

fn validate_exile_object_wait(
    graph: &SemanticReferenceGraph,
    pack: &crate::CardPack,
) -> Result<(), PlayerViewError> {
    if !draw_cast_wait(graph) {
        return Ok(());
    }
    let source = graph.draw_cast_source.as_ref().expect("draw cast source");
    let Some((entry, bound)) = exile_producer(graph, pack, source.source) else {
        return Ok(());
    };
    let choice = graph
        .pending_object_choice
        .as_ref()
        .expect("draw cast wait");
    let receipt = &entry.references.ordered;
    let arrivals = receipt.iter().filter_map(|row| match row {
        SemanticReferenceTarget::Object(SemanticObjectReference::Present(handle)) => Some(handle),
        SemanticReferenceTarget::Object(SemanticObjectReference::Snapshot(_))
        | SemanticReferenceTarget::Player(_)
        | SemanticReferenceTarget::Team(_)
        | SemanticReferenceTarget::DepartedAbility => None,
    });
    if graph.resolving
        != Some(crate::SemanticResolvingReference::Object(
            SemanticObjectReference::Present(source.source),
        ))
        || !matches!(choice.subject, SemanticPendingSubject::ResolutionAbility(handle)
            | SemanticPendingSubject::ResolutionSpell(handle) if handle == source.source)
        || choice.command_player != source.command_player
        || source.count > bound
        || receipt.len() > usize::from(bound)
        || !arrivals.eq(&source.drawn)
    {
        return Err(Wrong("decision.exile_offer.receipt"));
    }
    if source.drawn.iter().all(|handle| {
        graph
            .zones
            .iter()
            .flat_map(|zone| &zone.cards)
            .find(|row| row.handle == *handle)
            .and_then(|row| row.representation.card_definition())
            .is_some_and(|card| {
                crate::game::resolution_evaluation::exile_play::faces::only_land_forms(pack, card)
            })
    }) {
        Ok(())
    } else {
        Err(Wrong("decision.exile_offer.private"))
    }
}
