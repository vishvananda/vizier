//! Bind confirmations, declines and optional choices to the current view.
use super::{
    ActionStep, CardPack, Choice, ChoiceCommand, ComplianceError, GameInt, MagicCommand,
    MagicOutcome, MagicView, ObjectGroupChoiceKind, PlayerId, PlayerView, Result, Scenario,
    ScriptStep, ScriptVerb, VisibleTarget, answer_choice, coin_flip_choice, named_objects,
    option_choice, optional_damage, post_action, reply, select_target, stored_number,
    target_answer, target_choice,
};

/// Cantrip confirms these selections separately. Vizier submits the final
/// selection or cancellation as the answer to the original decision.
pub(crate) fn try_confirmed_choice(
    scenario: &mut Scenario,
    actor: PlayerId,
    step: &ActionStep,
    next: Option<&ScriptStep>,
) -> Result<bool> {
    let Some(ScriptStep::Action(confirmation)) = next else {
        return Ok(false);
    };
    if !matches!(step.verb, ScriptVerb::Number | ScriptVerb::Choose)
        || confirmation.bot != step.bot
        || !confirmation.arguments.is_empty()
        || !matches!(confirmation.verb, ScriptVerb::Accept | ScriptVerb::Decline)
    {
        return Ok(false);
    }
    let accept = confirmation.verb == ScriptVerb::Accept;
    let pack = scenario.engine.card_pack().clone();
    let choice = scenario.read_recipient(actor, |recipient| {
        if step.verb == ScriptVerb::Number {
            confirmed_entry_life(recipient, &pack, step, accept)
        } else {
            confirmed_face_down_cast(recipient, &pack, step, accept)
        }
    })??;
    let Some(choice) = choice else {
        return Ok(false);
    };
    reply(scenario, actor, choice)?;
    Ok(true)
}

fn confirmed_entry_life(
    recipient: &PlayerView,
    pack: &CardPack,
    step: &ActionStep,
    accept: bool,
) -> Result<Option<Choice>> {
    let graph = recipient.recipient().graph();
    let Some(pending) = &graph.pending_variables else {
        return Ok(None);
    };
    let vizier_magic::SemanticPendingSubject::ResolutionSpell(spell) = pending.subject else {
        return Ok(None);
    };
    if !recipient.view().stack.iter().any(|row| {
        row.handle == spell.0
            && row
                .definition
                .is_some_and(|card| pack.entry_life_payment(card).is_some())
    }) {
        return Ok(None);
    }
    let Some((
        subject,
        ChoiceCommand::Direct(MagicCommand::ChooseVariables {
            decision_id,
            decision_revision,
            mut variables,
        }),
    )) = option_choice(recipient, pack, step)?
    else {
        return Ok(None);
    };
    let [variable] = variables.as_mut_slice() else {
        return Ok(None);
    };
    if variable.value == GameInt::ZERO {
        return Ok(None);
    }
    if !accept {
        variable.value = GameInt::ZERO;
    }
    Ok(Some((
        subject,
        ChoiceCommand::Direct(MagicCommand::ChooseVariables {
            decision_id,
            decision_revision,
            variables,
        }),
    )))
}

fn confirmed_face_down_cast(
    recipient: &PlayerView,
    pack: &CardPack,
    step: &ActionStep,
    accept: bool,
) -> Result<Option<Choice>> {
    use vizier_rules::{ActionKind, Capability};

    if step.positional().count() != 1 {
        return Ok(None);
    }
    let graph = recipient.recipient().graph();
    let Some(pending) = &graph.pending_object_choice else {
        return Ok(None);
    };
    let vizier_magic::SemanticPendingSubject::ResolutionAbility(ability) = pending.subject else {
        return Ok(None);
    };
    let program = graph
        .stack
        .iter()
        .find(|row| row.object == ability)
        .and_then(|row| row.references.activated.as_ref())
        .and_then(|activated| pack.catalog().ability(activated.definition))
        .and_then(|ability| ability.programs.resolution)
        .and_then(|program| pack.catalog().program(program));
    if !program.is_some_and(|program| {
        program
            .required_capabilities
            .contains(&Capability::CoreAction(
                ActionKind::MayCastCreatureCardFaceDown,
            ))
    }) {
        return Ok(None);
    }
    let selected = named_objects(recipient, pack, step)?;
    if accept {
        return Ok(selected);
    }
    Ok(selected.and_then(|(subject, _)| {
        let choice = recipient
            .view()
            .object_choice
            .as_ref()
            .filter(|choice| choice.cancelable)?;
        Some((
            subject,
            ChoiceCommand::Direct(MagicCommand::DecisionCancellation {
                decision_id: choice.id,
                decision_revision: choice.revision,
            }),
        ))
    }))
}

/// Some Cantrip effects first ask whether to choose a number, whereas
/// Vizier presents the optional bounded number in the same decision.
pub(crate) fn try_optional_stored_number(
    scenario: &mut Scenario,
    actor: PlayerId,
    step: &ActionStep,
    next: &[ScriptStep],
) -> Result<bool> {
    let pack = scenario.engine.card_pack().clone();
    let decision = scenario.read_recipient(actor, |recipient| {
        let (decision, variable, stored) = stored_number(recipient, &pack)?;
        (stored.optional && decision.cancelable && decision.subject.0 == step.bot as u32)
            .then(|| (decision.clone(), variable.clone()))
    })?;
    let Some((decision, variable)) = decision else {
        return Ok(false);
    };
    if step.verb == ScriptVerb::Accept
        && next
            .iter()
            .take_while(|step| !matches!(step, ScriptStep::Wait(_) | ScriptStep::Handover(_)))
            .find(|step| matches!(step, ScriptStep::Action(_)))
            .is_some_and(|next| {
                matches!(next, ScriptStep::Action(value)
            if value.bot == step.bot && value.verb == ScriptVerb::Number)
            })
    {
        return Ok(true);
    }
    let command = if step.verb == ScriptVerb::Accept {
        MagicCommand::ChooseVariables {
            decision_id: decision.id,
            decision_revision: decision.revision,
            variables: vec![vizier_magic::VariableSelection {
                variable: variable.id,
                value: variable.minimum,
            }],
        }
    } else {
        MagicCommand::DecisionCancellation {
            decision_id: decision.id,
            decision_revision: decision.revision,
        }
    };
    reply(
        scenario,
        actor,
        (decision.subject, ChoiceCommand::Direct(command)),
    )
    .map(|()| true)
}

/// A script may omit the forced target of an optional combat-damage
/// trigger. Announce the sole eligible target before its optional resolution.
pub(crate) fn announce_forced_optional_trigger_target(
    scenario: &mut Scenario,
    actor: PlayerId,
) -> Result<bool> {
    use vizier_magic::{SemanticObjectReference, SemanticPendingSubject, SemanticTriggerCapture};

    let pack = scenario.engine.card_pack().clone();
    for &chooser in scenario.seats {
        let choice = scenario.read_recipient(chooser, |recipient| {
            let view = recipient.view();
            let decision = view.decision.as_ref()?;
            let [group] = decision.groups.as_slice() else {
                return None;
            };
            let [target] = group.candidates.as_slice() else {
                return None;
            };
            if group.minimum != 1 || group.maximum != 1 {
                return None;
            }
            let graph = recipient.recipient().graph();
            let SemanticPendingSubject::ResolutionAbility(handle) =
                graph.pending_targets.as_ref()?.subject
            else {
                return None;
            };
            let trigger = graph
                .stack
                .iter()
                .find(|item| item.object == handle)?
                .references
                .triggered
                .as_ref()?;
            let ability = pack.catalog().ability(trigger.definition)?;
            if !ability
                .traits
                .contains(&vizier_content_magic::AbilityTrait::OptionalResolution)
                || ability.trigger.as_ref()?.event
                    != vizier_content_magic::TriggerEventKind::AttackerUnblocked
            {
                return None;
            }
            let decision_player = match trigger.captures.as_slice() {
                [
                    SemanticTriggerCapture::Player(_),
                    SemanticTriggerCapture::Object(SemanticObjectReference::Present(attacker)),
                ] => {
                    graph
                        .battlefield
                        .iter()
                        .find(|row| row.handle == *attacker)?
                        .characteristics
                        .controller?
                }
                _ => decision.subject,
            };
            (actor == decision_player).then(|| target_answer(decision, group, vec![*target]))
        })?;
        if let Some(choice) = choice {
            reply(scenario, chooser, choice)?;
            return Ok(true);
        }
    }
    Ok(false)
}

pub(crate) fn try_optional(
    scenario: &mut Scenario,
    actor: PlayerId,
    step: &ActionStep,
    next: Option<&ScriptStep>,
) -> Result<Option<usize>> {
    let accept = step.verb == ScriptVerb::Accept;
    if accept
        && scenario.read_recipient(actor, |recipient| {
            recipient
                .view()
                .object_choice
                .as_ref()
                .is_some_and(|choice| {
                    choice.authority == actor
                        && choice.cancelable
                        && choice.prompt == "Choose a card from your library"
                })
                && recipient
                    .recipient()
                    .graph()
                    .pending_object_choice
                    .as_ref()
                    .is_some_and(|choice| {
                        choice.chosen.is_empty()
                            && !choice.inspected.is_empty()
                            && crate::payment::is_resolution(Some(choice.subject))
                    })
        })?
    {
        // The portable election enters the already published search. Its
        // candidate selection and confirmation remain separate inputs.
        return Ok(Some(0));
    }
    let next = match next {
        Some(ScriptStep::Action(next)) if next.bot == step.bot => Some(next),
        _ => None,
    };
    if let Some(consumed) = try_gift(scenario, actor, accept, next)? {
        return Ok(Some(consumed));
    }
    let chosen = scenario
        .clients
        .read(&scenario.engine, actor, |recipient| {
            let view = recipient.view();
            let graph = recipient.recipient().graph();
            let pack = scenario.engine.card_pack();
            if let Some(decision) = &view.damage_order
                && let Some(choice) = optional_damage(decision, accept)
            {
                return Ok(Some((0, choice)));
            }
            if let Some(choice) = optional_reassignment(recipient, pack, accept, next)? {
                return Ok(Some(choice));
            }
            if let Some(choice) = optional_untap(recipient, accept)
                .or_else(|| mill_or_sacrifice(recipient, pack, accept))
                .or_else(|| revealed_card_life_payment(recipient, accept))
                .or_else(|| {
                    resolution_resource_answer(resolution_resource_choice(recipient, pack)?, accept)
                })
            {
                return Ok(Some((0, choice)));
            }
            if let Some(choice) = optional_draw_replacement(recipient, accept, false)?
                .or_else(|| coin_flip_choice(recipient, accept))
            {
                return Ok(Some((0, choice)));
            }
            if let Some(choice) = optional_turn_replacement(recipient, accept, false)? {
                return Ok(Some((0, choice)));
            }
            if let Some(choice) = opening_permanent(view, Some(accept))
                .or_else(|| miracle_reveal(view, accept))
                .or_else(|| commander_return(view, accept))
            {
                return Ok(Some((0, choice)));
            }
            let resolution = crate::payment::is_resolution;
            if let Some(decision) = &view.object_choice
                && decision.cancelable
                && (decision.prompt == "Choose up to one permanent to copy"
                    || resolution(
                        graph
                            .pending_object_choice
                            .as_ref()
                            .map(|pending| pending.subject),
                    ))
            {
                if !accept {
                    return Ok(Some((
                        0,
                        (
                            decision.subject,
                            ChoiceCommand::Direct(MagicCommand::DecisionCancellation {
                                decision_id: decision.id,
                                decision_revision: decision.revision,
                            }),
                        ),
                    )));
                }
                if let Some(pending) = &graph.pending_object_choice
                    && let vizier_magic::SemanticPendingSubject::ResolutionAbility(source) =
                        pending.subject
                    && decision.candidates.as_slice() == [source.0]
                {
                    // This singleton confirms the resolving ability. The next
                    // scripted selection belongs to the prompt opened by Yes.
                    return Ok(Some((
                        0,
                        (
                            decision.subject,
                            ChoiceCommand::Object {
                                id: decision.id,
                                revision: decision.revision,
                                handle: source.0,
                            },
                        ),
                    )));
                }
                if let Some(next) = next.filter(|next| {
                    matches!(next.verb, ScriptVerb::Choose | ScriptVerb::Search)
                        || (next.verb == ScriptVerb::Target
                            && decision.prompt == "Choose up to one permanent to copy")
                }) {
                    return Ok(named_objects(recipient, pack, next)?.map(|choice| (1, choice)));
                }
                if let [handle] = decision.candidates.as_slice() {
                    return Ok(Some((
                        0,
                        (
                            decision.subject,
                            ChoiceCommand::Object {
                                id: decision.id,
                                revision: decision.revision,
                                handle: *handle,
                            },
                        ),
                    )));
                }
            }
            if let Some(group) = &view.object_group
                && group.prompt == "Put the explored card into your graveyard?"
                && let [card] = group.candidates.as_slice()
            {
                return Ok(Some((
                    0,
                    (
                        group.subject,
                        ChoiceCommand::ObjectGroup {
                            id: group.id,
                            revision: group.revision,
                            handles: if accept { vec![*card] } else { Vec::new() },
                        },
                    ),
                )));
            }
            if let Some(group) = &view.object_group
                && (group.minimum == 0 || group.cancelable)
                && !group.ordered
                && resolution(
                    graph
                        .pending_object_group
                        .as_ref()
                        .map(|pending| pending.subject),
                )
            {
                if !accept {
                    return Ok(Some((
                        0,
                        (
                            group.subject,
                            if group.minimum == 0 {
                                ChoiceCommand::ObjectGroup {
                                    id: group.id,
                                    revision: group.revision,
                                    handles: Vec::new(),
                                }
                            } else {
                                ChoiceCommand::Direct(MagicCommand::DecisionCancellation {
                                    decision_id: group.id,
                                    decision_revision: group.revision,
                                })
                            },
                        ),
                    )));
                }
                if let Some(next) =
                    next.filter(|next| matches!(next.verb, ScriptVerb::Choose | ScriptVerb::Search))
                {
                    let required = next.positional().next().is_some();
                    if required {
                        return Ok(named_objects(recipient, pack, next)?.map(|choice| (1, choice)));
                    }
                }
            }
            if let Some(decision) = &view.decision
                && let [group] = decision.groups.as_slice()
                && group.minimum == 0
                && group.division_total.is_none()
                && resolution(
                    graph
                        .pending_targets
                        .as_ref()
                        .map(|pending| pending.subject),
                )
            {
                if !accept {
                    return Ok(Some((0, target_answer(decision, group, Vec::new()))));
                }
                if let Some(next) = next.filter(|next| next.verb == ScriptVerb::Target) {
                    return Ok(target_choice(
                        recipient,
                        pack,
                        &next.positional().collect::<Vec<_>>(),
                    )?
                    .map(|choice| (1, choice)));
                }
            }
            Ok(None)
        })??;
    let Some((extra, choice)) = chosen else {
        return Ok(None);
    };
    reply(scenario, actor, choice)?;
    Ok(Some(extra))
}

fn try_gift(
    scenario: &mut Scenario,
    actor: PlayerId,
    accept: bool,
    next: Option<&ActionStep>,
) -> Result<Option<usize>> {
    let election = scenario
        .clients
        .read(&scenario.engine, actor, |recipient| {
            let pending = &recipient.recipient().graph().pending_targets;
            let Some(decision) = recipient.view().decision.as_ref().filter(|_| {
                pending.as_ref().is_some_and(|pending| {
                    pending.purpose == vizier_magic::SemanticTargetChoicePurpose::Gift
                })
            }) else {
                return Ok(None);
            };
            let [group] = decision.groups.as_slice() else {
                return Err(ComplianceError::fault(
                    "gift election has no opponent group",
                ));
            };
            let named = next
                .filter(|step| step.verb == ScriptVerb::ChoosePlayer)
                .and_then(|step| step.positional().next());
            let chosen = if !accept {
                Vec::new()
            } else if let Some(name) = named {
                let pack = scenario.engine.card_pack();
                vec![
                    select_target(recipient, pack, Some(name), &group.candidates)?
                        .ok_or_else(|| ComplianceError::invalid("gift recipient is not offered"))?,
                ]
            } else if let [target @ VisibleTarget::Player(_)] = group.candidates.as_slice() {
                vec![*target]
            } else {
                return Err(ComplianceError::unsupported(
                    "gift needs a choice of recipient",
                ));
            };
            let cancel =
                (!accept && decision.cancelable).then_some(MagicCommand::DecisionCancellation {
                    decision_id: decision.id,
                    decision_revision: decision.revision,
                });
            Ok(Some((
                usize::from(accept && named.is_some()),
                target_answer(decision, group, chosen),
                cancel,
            )))
        })??;
    let Some((consumed, choice, cancel)) = election else {
        return Ok(None);
    };
    let subject = choice.0;
    let outcome = answer_choice(&mut scenario.clients, &mut scenario.engine, actor, choice)?;
    if let Some(cancel) = cancel
        && matches!(
            outcome,
            MagicOutcome::Rejected(vizier_magic::CommandRejection::NoLegalTargets)
        )
    {
        // Cantrip abandons the uncommitted cast if declining the gift leaves
        // no legal target. Use Vizier's ordinary cancellation for that prompt.
        let cancelled = scenario
            .clients
            .answer(&mut scenario.engine, actor, subject, cancel)?;
        if matches!(cancelled, MagicOutcome::DecisionAborted) {
            return Ok(Some(consumed));
        }
        return post_action(cancelled).map(|()| Some(consumed));
    }
    post_action(outcome).map(|()| Some(consumed))
}

fn optional_reassignment(
    recipient: &PlayerView,
    pack: &CardPack,
    accept: bool,
    next: Option<&ActionStep>,
) -> Result<Option<(usize, Choice)>> {
    use vizier_magic::{SemanticObjectChoiceOrigin, SemanticPendingSubject};
    use vizier_rules::{ActionKind, Capability};

    let view = recipient.view();
    let graph = recipient.recipient().graph();
    let Some(choice) = view
        .object_choice
        .as_ref()
        .filter(|choice| choice.cancelable)
    else {
        return Ok(None);
    };
    let Some(pending) = &graph.pending_object_choice else {
        return Ok(None);
    };
    let spell = match pending.subject {
        SemanticPendingSubject::ResolutionSpell(spell)
        | SemanticPendingSubject::ResolutionAbility(spell) => spell,
        _ => return Ok(None),
    };
    let Some(spell) = view.stack.iter().find(|item| {
        item.handle == spell.0
            && item.object_kind == Some(vizier_magic::VisibleStackObjectKind::Spell)
    }) else {
        return Ok(None);
    };
    if pending.origin != SemanticObjectChoiceOrigin::Direct
        || !spell.definition.is_some_and(|definition| {
            pack.abilities(definition).iter().any(|ability| {
                ability
                    .programs
                    .resolution
                    .and_then(|program| pack.catalog().program(program))
                    .is_some_and(|program| {
                        program
                            .required_capabilities
                            .contains(&Capability::CoreAction(ActionKind::ReassignCombatBlocks))
                    })
            })
        })
        || !view.combat.as_ref().is_some_and(|combat| {
            choice.candidates.iter().all(|candidate| {
                combat
                    .attackers
                    .iter()
                    .any(|attacker| attacker.attacker == *candidate)
            })
        })
    {
        return Ok(None);
    }
    if !accept {
        let cancel = MagicCommand::DecisionCancellation {
            decision_id: choice.id,
            decision_revision: choice.revision,
        };
        return Ok(Some((0, (choice.subject, ChoiceCommand::Direct(cancel)))));
    }
    let Some(target) = next.filter(|step| step.verb == ScriptVerb::Target) else {
        return Ok(None);
    };
    let selection = ActionStep {
        verb: ScriptVerb::Choose,
        ..target.clone()
    };
    Ok(named_objects(recipient, pack, &selection)?.map(|choice| (1, choice)))
}

pub(crate) fn try_resolution_resource_payment(
    scenario: &mut Scenario,
    actor: PlayerId,
    step: &ActionStep,
) -> Result<bool> {
    if !step.arguments.is_empty() {
        return Ok(false);
    }
    let choice = scenario
        .clients
        .read(&scenario.engine, actor, |recipient| {
            revealed_card_life_payment(recipient, true).or_else(|| {
                let cost = resolution_resource_choice(recipient, scenario.engine.card_pack())?;
                resolution_resource_answer(cost, true)
            })
        })?;
    let Some(choice) = choice else {
        return Ok(false);
    };
    reply(scenario, actor, choice)?;
    Ok(true)
}

pub(crate) fn resolution_resource_choice<'a>(
    recipient: &'a PlayerView,
    pack: &CardPack,
) -> Option<&'a vizier_magic::VisibleObjectChoiceDecision> {
    use vizier_content_magic::ResolutionPaymentCost;
    use vizier_magic::{SemanticObjectChoiceOrigin, SemanticPendingSubject};
    let graph = recipient.recipient().graph();
    let pending = graph.pending_object_choice.as_ref()?;
    let SemanticPendingSubject::ResolutionAbility(ability) = pending.subject else {
        return None;
    };
    if pending.origin != SemanticObjectChoiceOrigin::Direct {
        return None;
    }
    let trigger = graph
        .stack
        .iter()
        .find(|row| row.object == ability)?
        .references
        .triggered
        .as_ref()?;
    let definition = pack.catalog().ability(trigger.definition)?;
    let decision = recipient.view().object_choice.as_ref()?;
    if definition
        .resolution_sacrifice
        .as_ref()
        .is_some_and(|cost| {
            cost.minimum == 0
                && cost.controller == vizier_content_magic::TriggerPlayer::ActivePlayer
                && definition.trigger.as_ref().is_some_and(|trigger| {
                    trigger.subject == vizier_content_magic::TriggerSubject::AttachedObject
                })
        })
        && let [candidate] = decision.candidates.as_slice()
        && matches!(trigger.captures.last(), Some(vizier_magic::SemanticTriggerCapture::Object(
            vizier_magic::SemanticObjectReference::Present(object)
        )) if object.0 == *candidate)
    {
        return Some(decision);
    }
    let cost = &definition.resolution_payment.as_ref()?.cost;
    if definition.resolution_number_choice.is_some()
        || !matches!(
            cost,
            ResolutionPaymentCost::Life { .. }
                | ResolutionPaymentCost::PerSourceCounterLife { .. }
                | ResolutionPaymentCost::SourceCounters { .. }
                | ResolutionPaymentCost::PerSourceCounterPlacement { .. }
        )
    {
        return None;
    }
    match decision.candidates.as_slice() {
        [] => Some(decision),
        [candidate] if *candidate == ability.0 => Some(decision),
        _ => None,
    }
}

fn mill_or_sacrifice(recipient: &PlayerView, pack: &CardPack, mill: bool) -> Option<Choice> {
    let graph = recipient.recipient().graph();
    let pending = graph.pending_object_choice.as_ref()?;
    let vizier_magic::SemanticPendingSubject::ResolutionAbility(ability) = pending.subject else {
        return None;
    };
    let row = graph.stack.iter().find(|row| row.object == ability)?;
    let definition = pack
        .catalog()
        .ability(row.references.triggered.as_ref()?.definition)?;
    let payment = definition.resolution_payment.as_ref()?;
    if !matches!(
        payment.cost,
        vizier_content_magic::ResolutionPaymentCost::MillCards { .. }
    ) || payment.effect_on != vizier_content_magic::ResolutionPaymentOutcome::Declined
    {
        return None;
    }
    let decision = recipient.view().object_choice.as_ref()?;
    let [candidate] = decision.candidates.as_slice() else {
        return None;
    };
    if *candidate != ability.0 {
        return None;
    }
    resolution_resource_answer(decision, mill)
}

pub(super) fn resolution_resource_answer(
    choice: &vizier_magic::VisibleObjectChoiceDecision,
    pay: bool,
) -> Option<Choice> {
    let answer = if pay {
        let [handle] = choice.candidates.as_slice() else {
            return None;
        };
        ChoiceCommand::Object {
            id: choice.id,
            revision: choice.revision,
            handle: *handle,
        }
    } else if choice.cancelable {
        ChoiceCommand::Direct(MagicCommand::DecisionCancellation {
            decision_id: choice.id,
            decision_revision: choice.revision,
        })
    } else {
        return None;
    };
    Some((choice.subject, answer))
}

pub(super) fn revealed_card_life_payment(recipient: &PlayerView, pay: bool) -> Option<Choice> {
    let pending = recipient
        .recipient()
        .graph()
        .pending_object_choice
        .as_ref()?;
    if pending.origin != vizier_magic::SemanticObjectChoiceOrigin::EvaluatedRandomHandLife {
        return None;
    }
    let choice = recipient.view().object_choice.as_ref()?;
    let [handle] = choice.candidates.as_slice() else {
        return None;
    };
    let answer = if pay {
        ChoiceCommand::Object {
            id: choice.id,
            revision: choice.revision,
            handle: *handle,
        }
    } else {
        ChoiceCommand::Direct(MagicCommand::DecisionCancellation {
            decision_id: choice.id,
            decision_revision: choice.revision,
        })
    };
    Some((choice.subject, answer))
}

pub(super) fn optional_untap(recipient: &PlayerView, untap: bool) -> Option<Choice> {
    recipient
        .recipient()
        .graph()
        .pending_optional_untap
        .as_ref()?;
    let decision = recipient.view().tap_state.as_ref()?;
    Some((
        decision.subject,
        ChoiceCommand::Direct(MagicCommand::ChooseTappedState {
            decision_id: decision.id,
            decision_revision: decision.revision,
            tapped: !untap,
        }),
    ))
}

pub(super) fn opening_permanent(view: &MagicView, accept: Option<bool>) -> Option<Choice> {
    if view.turn.ordinal != 1
        || view.turn.step != Some(vizier_magic::state::StepKind::Untap)
        || view.priority.holder.is_some()
    {
        return None;
    }
    let group = view.object_group.as_ref().filter(|group| {
        group.kind == ObjectGroupChoiceKind::PutPermanentFromHand && group.minimum == 0
    })?;
    let handles = match (accept, group.candidates.as_slice()) {
        (None, _) | (Some(false), [_]) => Vec::new(),
        (Some(true), [card]) => vec![*card],
        (Some(_), _) => return None,
    };
    Some((
        group.subject,
        ChoiceCommand::ObjectGroup {
            id: group.id,
            revision: group.revision,
            handles,
        },
    ))
}

pub(super) fn miracle_reveal(view: &MagicView, accept: bool) -> Option<Choice> {
    let group = view.object_group.as_ref().filter(|group| {
        group.kind == ObjectGroupChoiceKind::MiracleReveal
            && group.minimum == 0
            && group.maximum == 1
    })?;
    let [card] = group.candidates.as_slice() else {
        return None;
    };
    Some((
        group.subject,
        ChoiceCommand::ObjectGroup {
            id: group.id,
            revision: group.revision,
            handles: accept.then_some(*card).into_iter().collect(),
        },
    ))
}

fn commander_return(view: &MagicView, accept: bool) -> Option<Choice> {
    let group = view
        .object_group
        .as_ref()
        .filter(|group| group.kind == ObjectGroupChoiceKind::CommanderReturn)?;
    let [card] = group.candidates.as_slice() else {
        return None;
    };
    Some((
        group.subject,
        ChoiceCommand::ObjectGroup {
            id: group.id,
            revision: group.revision,
            handles: accept.then_some(*card).into_iter().collect(),
        },
    ))
}

pub(super) fn optional_draw_replacement(
    recipient: &PlayerView,
    accept: bool,
    default: bool,
) -> Result<Option<Choice>> {
    let graph = recipient.recipient().graph();
    let Some(decision) = &recipient.view().replacement else {
        return Ok(None);
    };
    if graph.pending_draw_replacement.is_none() {
        return Ok(None);
    }
    let option = if let [candidate] = decision.options.as_slice() {
        if accept { candidate.id } else { 0 }
    } else if default {
        return Ok(None);
    } else if accept {
        return Err(ComplianceError::unsupported(
            "choose which applicable draw replacement to apply",
        ));
    } else {
        0
    };
    Ok(Some((
        decision.subject,
        ChoiceCommand::Direct(MagicCommand::ChooseReplacement {
            decision_id: decision.id,
            decision_revision: decision.revision,
            option,
        }),
    )))
}

pub(super) fn optional_turn_replacement(
    recipient: &PlayerView,
    accept: bool,
    default: bool,
) -> Result<Option<Choice>> {
    let graph = recipient.recipient().graph();
    let view = recipient.view();
    let Some(decision) = view
        .replacement
        .as_ref()
        .filter(|_| graph.pending_turn_replacement.is_some())
    else {
        return Ok(None);
    };
    let option = if accept {
        // Cantrip offers each optional turn replacement in battlefield order.
        view.battlefield
            .iter()
            .find_map(|permanent| {
                decision
                    .options
                    .iter()
                    .find(|option| option.source == Some(permanent.handle))
            })
            .map(|option| option.id)
            .ok_or_else(|| ComplianceError::fault("turn replacement source is absent"))?
    } else if default || decision.options.len() == 1 {
        0
    } else {
        return Err(ComplianceError::unsupported(
            "declining one of several turn replacement sources needs a separate choice",
        ));
    };
    Ok(Some((
        decision.subject,
        ChoiceCommand::Direct(MagicCommand::ChooseReplacement {
            decision_id: decision.id,
            decision_revision: decision.revision,
            option,
        }),
    )))
}
