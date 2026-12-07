//! Answer announced and turn-based decisions through decoded PlayerView prompts.
use cantrip_script::parse::{ActionStep, ScriptStep, ScriptVerb};
use vizier_compliance::ComplianceError;
use vizier_content_magic::{
    AbilityDefId, AbilityOwner, BasicLandType, ReminderPolicy, RulesTextRenderer, TextWordDomain,
};
use vizier_core::{ObjectId, PlayerId};
use vizier_magic::{
    CardPack, DamageInterceptionKind, MagicCommand, MagicOutcome, MagicView, ObjectGroupChoiceKind,
    PlayerView, Target, TargetGroupRequest, TargetSelection, VisibleActionKind, VisibleTarget,
    state::{Color, DecisionValue, GameInt, TextWordSubstitution},
};

use super::{ObjectSpec, Result, Scenario, ZoneKind, committed, pick, select_target, split_copy};

#[path = "scenario_modal_blast.rs"]
mod modal_blast;
pub(super) use modal_blast::{modal_blast_answer_offered, try_modal_blast};

#[path = "scenario_color_choices.rs"]
mod color_choices;
pub(super) use color_choices::{color_set_offered, try_color_set};

#[path = "scenario_placement.rs"]
mod placement;
#[path = "scenario_selection_sequence.rs"]
mod sequences;
pub(super) use placement::{ordered_arrangement_offered, try_arrange};
pub(super) use sequences::{
    cloak_from_library, probe_fork, resolving_trigger_ability, sacrifice_or_damage_mode_offered,
    sequential_object_answer_offered, try_accept_cost_group, try_coordinated_land_choice,
    try_empty_reattachment, try_resolution_discard_payment, try_sacrifice_or_damage_mode,
};

#[path = "scenario_cast_announcements.rs"]
mod announcement;
pub(super) use announcement::{
    SPLIT_FACE_PROMPT, adventure_form, alternative_cost_label, answer_announcement_mode,
    cast_casualty, cast_cost, cast_split_face, choose_mana_bundle, complete_announcement,
    named_mode_answer, parse_mana_bundle, post_action, prepare_fixed_activation,
};

#[path = "scenario_choice_defaults.rs"]
mod defaults;
pub(super) use defaults::{
    answer_forced_target_for_refusal, bottom_equivalent_cards, check_unpaid_upkeep, decision_shape,
};
use defaults::{
    attacker_payment_order_pending, default_choice, discard_choice, forced_trigger_target,
    is_resolution_discard_prompt, places_hand_cards_on_top, riot_entry_choice, stored_number,
    trigger_choice,
};

#[path = "scenario_optional_choices.rs"]
mod optional;
pub(super) use optional::{
    announce_forced_optional_trigger_target, resolution_resource_choice, try_confirmed_choice,
    try_optional, try_optional_stored_number, try_resolution_resource_payment,
};
use optional::{
    miracle_reveal, opening_permanent, optional_draw_replacement, optional_turn_replacement,
    optional_untap, resolution_resource_answer, revealed_card_life_payment,
};

#[path = "scenario_choice_answers.rs"]
mod answers;
pub(super) use answers::{
    ability_text, color_answer_offered, mana_combination_answer_offered, mode_labels,
    object_answer_offered, try_component, try_text_edit,
};
use answers::{
    choose_object, coin_flip_choice, default_damage_choice, mana_combination_answer, mode_choice,
    named_objects, option_choice, optional_damage, scalar_choice,
};

#[path = "scenario_target_choices.rs"]
mod targets;
pub(super) use targets::{answer_named_target, division_answer_offered, try_target_groups};
use targets::{
    divided_targets, group_answer_offered, keep_copy_targets, select_group, target_answer,
    target_choice,
};

type Choice = (PlayerId, ChoiceCommand);

enum ChoiceCommand {
    Direct(MagicCommand),
    ObjectGroup {
        id: vizier_core::DecisionId,
        revision: vizier_core::StateRevision,
        handles: Vec<u64>,
    },
    Object {
        id: vizier_core::DecisionId,
        revision: vizier_core::StateRevision,
        handle: u64,
    },
    Targets {
        id: vizier_core::DecisionId,
        revision: vizier_core::StateRevision,
        groups: Vec<VisibleSelection>,
    },
}

struct VisibleSelection {
    group: u32,
    targets: Vec<VisibleTarget>,
    divisions: Vec<i64>,
}

pub(super) fn supports_handover(verb: ScriptVerb) -> bool {
    matches!(
        verb,
        ScriptVerb::Pass
            | ScriptVerb::PlayFirst
            | ScriptVerb::DrawFirst
            | ScriptVerb::Target
            | ScriptVerb::Modes
            | ScriptVerb::Choose
            | ScriptVerb::Discard
            | ScriptVerb::Name
            | ScriptVerb::Triggers
            | ScriptVerb::Search
            | ScriptVerb::Arrange
            | ScriptVerb::ChoosePlayer
            | ScriptVerb::PayCost
            | ScriptVerb::Number
            | ScriptVerb::Replace
            | ScriptVerb::Accept
            | ScriptVerb::Decline
    )
}

pub(super) fn prompt(recipient: &PlayerView, verb: ScriptVerb) -> bool {
    let view = recipient.view();
    let graph = recipient.recipient().graph();
    match verb {
        ScriptVerb::Pass => view
            .actions
            .iter()
            .any(|offer| offer.kind == vizier_magic::VisibleActionKind::PassPriority),
        ScriptVerb::PlayFirst | ScriptVerb::DrawFirst => {
            let kind = if verb == ScriptVerb::PlayFirst {
                VisibleActionKind::PlayFirst
            } else {
                VisibleActionKind::DrawFirst
            };
            view.actions.iter().any(|offer| offer.kind == kind)
        }
        ScriptVerb::Target => {
            view.decision.is_some()
                && graph.pending_targets.as_ref().is_none_or(|targets| {
                    targets.purpose == vizier_magic::SemanticTargetChoicePurpose::Targets
                })
        }
        ScriptVerb::Divide => view.decision.as_ref().is_some_and(|decision| {
            decision
                .groups
                .iter()
                .any(|group| group.division_total.is_some())
        }),
        ScriptVerb::Modes => {
            view.mode.is_some() || view.tap_state.is_some() || view.basic_land_type.is_some()
        }
        ScriptVerb::Choose => {
            view.component.is_some()
                || view.object_choice.is_some()
                || (view.object_group.is_some() && graph.pending_cleanup_discard.is_none())
        }
        ScriptVerb::Search => {
            graph.pending_object_choice.as_ref().is_some_and(|choice| {
                !choice.inspected.is_empty() && choice.ordered_inspection.is_empty()
            }) || graph.pending_object_group.as_ref().is_some_and(|group| {
                group.kind == ObjectGroupChoiceKind::LibrarySelection && !group.ordered
            })
        }
        ScriptVerb::Arrange => {
            graph
                .pending_object_choice
                .as_ref()
                .is_some_and(|choice| !choice.ordered_inspection.is_empty())
                || graph.pending_object_group.as_ref().is_some_and(|group| {
                    group.kind == ObjectGroupChoiceKind::LibrarySelection && group.ordered
                })
                || view.discard_placement.is_some()
        }
        ScriptVerb::ChoosePlayer => view.decision.as_ref().is_some_and(|decision| {
            (graph.pending_entry_values.is_some()
                || graph.pending_targets.as_ref().is_some_and(|pending| {
                    pending.purpose != vizier_magic::SemanticTargetChoicePurpose::Targets
                }))
                && decision.groups.iter().all(|group| {
                    group
                        .candidates
                        .iter()
                        .all(|target| matches!(target, VisibleTarget::Player(_)))
                })
        }),
        ScriptVerb::Discard => {
            graph.pending_cleanup_discard.is_some()
                || view
                    .object_group
                    .as_ref()
                    .is_some_and(is_resolution_discard_prompt)
        }
        ScriptVerb::PayCost => {
            view.payment.is_some()
                || view.variable.is_some()
                || revealed_card_life_payment(recipient, true).is_some()
        }
        ScriptVerb::Number => view.variable.is_some(),
        ScriptVerb::Replace => view.replacement.is_some() || view.damage_order.is_some(),
        ScriptVerb::Triggers => view.trigger_order.is_some(),
        ScriptVerb::Colors => {
            view.mode
                .as_ref()
                .is_some_and(|mode| mode.prompt == "Choose a color")
                || view.value_choice.as_ref().is_some_and(|choice| {
                    choice
                        .candidates
                        .iter()
                        .any(|value| matches!(value, DecisionValue::Color(_)))
                })
        }
        ScriptVerb::Name => view.value_choice.as_ref().is_some_and(|choice| {
            choice
                .candidates
                .iter()
                .any(|value| matches!(value, DecisionValue::CardName(_)))
        }),
        ScriptVerb::Accept | ScriptVerb::Decline => {
            (verb == ScriptVerb::Decline
                && view
                    .payment
                    .as_ref()
                    .is_some_and(|payment| payment.cancelable)
                && super::payment::is_resolution(
                    graph
                        .pending_payment
                        .as_ref()
                        .map(|payment| payment.subject),
                ))
                || graph.pending_optional_untap.is_some()
                || graph.pending_turn_replacement.is_some()
                || coin_flip_choice(recipient, false).is_some()
                || graph
                    .pending_object_group
                    .as_ref()
                    .is_some_and(|pending| pending.resource_payment.is_some())
                    && view
                        .object_group
                        .as_ref()
                        .is_some_and(|choice| choice.minimum == 0 && !choice.candidates.is_empty())
                || view
                    .damage_order
                    .as_ref()
                    .is_some_and(|decision| optional_damage(decision, false).is_some())
                || graph.pending_coin_flip.is_none()
                    && view.value_choice.as_ref().is_some_and(|choice| {
                        choice
                            .candidates
                            .iter()
                            .any(|value| matches!(value, DecisionValue::Bool(_)))
                    })
        }
        _ => false,
    }
}

pub(super) fn try_combat_cost_choice(
    scenario: &mut Scenario,
    actor: PlayerId,
    step: &ActionStep,
    following: &[ScriptStep],
) -> Result<Option<usize>> {
    use vizier_magic::SemanticPendingSubject;

    let pack = scenario.engine.card_pack().clone();
    let choice = scenario.read_recipient(actor, |recipient| {
        let pending = recipient.recipient().graph().pending_object_group.as_ref();
        if !pending.is_some_and(|pending| {
            pending.subject == SemanticPendingSubject::CombatDeclaration
                && pending.kind == ObjectGroupChoiceKind::CostPayment
                && pending.source.is_some()
        }) {
            return Ok(None);
        }
        named_objects(recipient, &pack, step)
    })??;
    let Some(choice) = choice else {
        return Ok(None);
    };
    // Bind the scripted land while it still exists on the battlefield. The
    // declaration can both tap it and pay the only legal sacrifice at once.
    let fixed =
        super::objects::fixed_selections(scenario, actor, ZoneKind::Battlefield, following)?;
    let outcome = answer_choice(&mut scenario.clients, &mut scenario.engine, actor, choice)?;
    if let (Some(fixed), MagicOutcome::Committed(batch)) = (fixed, &outcome)
        && let Some(consumed) = super::combat::verify_fixed_land_cost(batch, fixed)?
    {
        return Ok(Some(consumed));
    }
    post_action(outcome)?;
    Ok(Some(0))
}

pub(super) fn try_choice(
    scenario: &mut Scenario,
    actor: PlayerId,
    step: Option<&ActionStep>,
) -> Result<bool> {
    if let Some(step) =
        step.filter(|step| matches!(step.verb, ScriptVerb::Choose | ScriptVerb::Search))
        && ((step.verb == ScriptVerb::Choose
            && (sequences::try_open_sequence(scenario, actor, step)?
                || sequences::try_repeated_life_loss_sacrifice(scenario, actor, step)?
                || sequences::try_learn_discard(scenario, actor, step)?
                || sequences::try_optional_discard(scenario, actor, step)?))
            || sequences::try_sequential_objects(scenario, actor, step)?)
    {
        return Ok(true);
    }
    let chosen = scenario
        .clients
        .read(&scenario.engine, actor, |recipient| {
            let view = recipient.view();
            let pack = scenario.engine.card_pack();
            let cleanup = recipient
                .recipient()
                .graph()
                .pending_cleanup_discard
                .is_some();
            if (step.is_none() || step.is_some_and(|step| step.verb == ScriptVerb::Colors))
                && let Some(answer) = mana_combination_answer(recipient, pack, step)
            {
                return answer.map(Some);
            }
            if let Some(step) = step.filter(|step| step.verb == ScriptVerb::Name)
                && let Some(answer) = riot_entry_choice(recipient, pack, step)
            {
                return Ok(Some(answer));
            }
            let chosen = match step.map(|step| step.verb) {
                Some(ScriptVerb::Discard) => discard_choice(view, pack, step, cleanup),
                Some(ScriptVerb::Modes) => {
                    if let Some(choice) = mode_choice(view, pack, step.expect("mode step"))? {
                        Ok(Some(choice))
                    } else {
                        scalar_choice(recipient, step.expect("mode step"))
                    }
                }
                Some(ScriptVerb::Triggers) => {
                    trigger_choice(recipient, pack, step.expect("trigger order"))
                }
                Some(ScriptVerb::Choose | ScriptVerb::Search) => {
                    named_objects(recipient, pack, step.expect("object choice"))
                }
                Some(ScriptVerb::Colors)
                    if view
                        .mode
                        .as_ref()
                        .is_some_and(|mode| mode.prompt == "Choose a color") =>
                {
                    mode_choice(view, pack, step.expect("color mode"))
                }
                Some(
                    ScriptVerb::Accept
                    | ScriptVerb::Decline
                    | ScriptVerb::Name
                    | ScriptVerb::Colors,
                ) => scalar_choice(recipient, step.expect("scalar choice")),
                Some(ScriptVerb::Number | ScriptVerb::Replace | ScriptVerb::ChoosePlayer) => {
                    option_choice(recipient, pack, step.expect("typed option choice"))
                }
                Some(ScriptVerb::Divide) => {
                    divided_targets(recipient, pack, step.expect("division step"))
                }
                Some(ScriptVerb::Target) if attacker_payment_order_pending(recipient, pack) => {
                    named_objects(recipient, pack, step.expect("attacker payment order"))
                }
                Some(ScriptVerb::Target) => target_choice(
                    recipient,
                    pack,
                    &step.expect("target step").positional().collect::<Vec<_>>(),
                ),
                None => {
                    if let Some(choice) = optional_draw_replacement(recipient, false, true)?
                        .or(optional_turn_replacement(recipient, false, true)?)
                        .or_else(|| coin_flip_choice(recipient, false))
                    {
                        return Ok(Some(choice));
                    }
                    if let Some(choice) = opening_permanent(view, None)
                        .or_else(|| miracle_reveal(view, false))
                        .or_else(|| placement::default_library_partition(recipient))
                        .or_else(|| color_choices::default_answer(recipient, pack))
                    {
                        return Ok(Some(choice));
                    }
                    if let Some(choice) = discard_choice(view, pack, None, cleanup)? {
                        return Ok(Some(choice));
                    }
                    if let Some(decision) = &view.damage_order
                        && let Some(choice) = default_damage_choice(decision)
                    {
                        return Ok(Some(choice));
                    }
                    if let Some(choice) = keep_copy_targets(recipient, pack) {
                        return Ok(Some(choice));
                    }
                    if let Some(choice) = default_choice(recipient, pack, actor) {
                        return Ok(Some(choice));
                    }
                    if let Some(decision) = view
                        .decision
                        .as_ref()
                        .filter(|decision| decision.authority == actor)
                        && let [group] = decision.groups.as_slice()
                        && group.division_total.is_none()
                        && (group.minimum == 0
                            || (group.minimum == 1 && group.candidates.len() == 1))
                    {
                        return Ok(Some(target_answer(
                            decision,
                            group,
                            group
                                .candidates
                                .iter()
                                .copied()
                                .take(group.minimum as usize)
                                .collect(),
                        )));
                    }
                    Ok(None)
                }
                _ => unreachable!("validated choice"),
            }?;
            if step.is_some_and(|step| step.verb == ScriptVerb::Choose)
                && chosen.is_none()
                && let Some(decision) = &view.decision
                && decision.authority == actor
                && let [group] = decision.groups.as_slice()
                && group.minimum == 1
                && group.maximum == 1
                && group.division_total.is_none()
                && matches!(group.candidates.as_slice(), [VisibleTarget::Player(_)])
                && recipient
                    .recipient()
                    .graph()
                    .pending_targets
                    .as_ref()
                    .is_some_and(|pending| {
                        pending.purpose == vizier_magic::SemanticTargetChoicePurpose::Targets
                    })
            {
                // The script's named object selection follows a forced player target.
                // Leave the scripted line for the next prompt after idle chooses it.
                return Ok(None);
            }
            if chosen.is_none()
                && step.is_some_and(|step| {
                    matches!(step.verb, ScriptVerb::Accept | ScriptVerb::Decline)
                })
                && forced_trigger_target(recipient).is_some()
            {
                // Put the trigger on the stack with its only target. The
                // scripted election still belongs to the later resolution.
                return Ok(None);
            }
            if cleanup
                && chosen.is_none()
                && step.is_some_and(|step| {
                    !matches!(step.verb, ScriptVerb::Discard | ScriptVerb::Choose)
                })
            {
                // The pending hand-size discard has its own automatic answer.
                // Let idle complete it before looking for the scripted question.
                return Ok(None);
            }
            if let Some(step) = step
                && chosen.is_none()
                && (view.decision.is_some()
                    || view.mode.is_some()
                    || view.object_group.is_some()
                    || view.object_choice.is_some()
                    || view.value_choice.is_some()
                    || view.basic_land_type.is_some()
                    || view.text_word.is_some()
                    || view.tap_state.is_some())
            {
                let verb = step.verb;
                return Err(ComplianceError::unsupported(format!(
                    "PlayerView offered {} for {verb:?}",
                    decision_shape(view).unwrap_or("an unrecognized decision")
                )));
            }
            Ok(chosen)
        })??;
    let Some(choice) = chosen else {
        return Ok(false);
    };
    reply(scenario, actor, choice)?;
    Ok(true)
}

fn reply(scenario: &mut Scenario, actor: PlayerId, choice: Choice) -> Result<()> {
    post_action(answer_choice(
        &mut scenario.clients,
        &mut scenario.engine,
        actor,
        choice,
    )?)
}

fn answer_choice(
    clients: &mut vizier_compliance::PlayerViewSession,
    engine: &mut vizier_magic::MagicEngine,
    actor: PlayerId,
    (subject, choice): Choice,
) -> Result<MagicOutcome> {
    let bind = |handle| {
        clients
            .resolve(actor, handle)
            .ok_or_else(|| ComplianceError::fault("unbound object from PlayerView"))
    };
    let command = match choice {
        ChoiceCommand::Direct(command) => command,
        ChoiceCommand::Object {
            id,
            revision,
            handle,
        } => MagicCommand::ChooseObject {
            decision_id: id,
            decision_revision: revision,
            object: bind(handle)?,
        },
        ChoiceCommand::ObjectGroup {
            id,
            revision,
            handles,
        } => MagicCommand::ChooseObjectGroup {
            decision_id: id,
            decision_revision: revision,
            objects: handles
                .into_iter()
                .map(bind)
                .collect::<Result<Vec<ObjectId>>>()?,
        },
        ChoiceCommand::Targets {
            id,
            revision,
            groups,
        } => MagicCommand::ChooseTargets {
            decision_id: id,
            decision_revision: revision,
            groups: groups
                .into_iter()
                .map(|group| {
                    let targets = group
                        .targets
                        .into_iter()
                        .map(|target| match target {
                            VisibleTarget::Player(player) => Ok(Target::Player(player)),
                            VisibleTarget::Handle(handle) => bind(handle).map(Target::Object),
                            VisibleTarget::Team(_) => {
                                Err(ComplianceError::unsupported("team target"))
                            }
                        })
                        .collect::<Result<Vec<_>>>()?;
                    Ok(TargetSelection {
                        group_id: group.group,
                        targets,
                        divisions: group.divisions,
                    })
                })
                .collect::<Result<Vec<_>>>()?,
        },
    };
    clients.answer(engine, actor, subject, command)
}
