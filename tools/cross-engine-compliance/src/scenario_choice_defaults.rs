//! Follow forced and default decisions when a script supplies no answer.
use super::{
    ActionStep, CardPack, Choice, ChoiceCommand, ComplianceError, GameInt, MagicCommand, MagicView,
    ObjectGroupChoiceKind, PlayerId, PlayerView, Result, Scenario, ScriptStep, ScriptVerb,
    TargetGroupRequest, VisibleTarget, ability_text, optional_untap, reply,
    resolution_resource_answer, resolution_resource_choice, resolving_trigger_ability,
    revealed_card_life_payment, select_target, sequences, split_copy, target_answer,
};

pub(super) fn attacker_payment_order_pending(recipient: &PlayerView, pack: &CardPack) -> bool {
    use vizier_magic::SemanticPendingSubject::ResolutionAbility;
    use vizier_rules::{ActionKind, Capability};

    let graph = recipient.recipient().graph();
    let Some(ResolutionAbility(source)) = graph.pending_object_choice.as_ref().map(|p| p.subject)
    else {
        return false;
    };
    graph
        .stack
        .iter()
        .find(|row| row.object == source)
        .and_then(|row| row.references.activated.as_ref())
        .and_then(|activated| pack.catalog().ability(activated.definition))
        .and_then(|ability| ability.programs.resolution)
        .and_then(|program| pack.catalog().program(program))
        .is_some_and(|program| {
            program
                .required_capabilities
                .contains(&Capability::CoreAction(
                    ActionKind::CombatTargetPaymentChoice,
                ))
        })
}

/// Identify a native announcement where the script explicitly elects the
/// fallback of an unpaid upkeep during resolution.
pub(crate) fn check_unpaid_upkeep(
    scenario: &mut Scenario,
    actor: PlayerId,
    step: &ActionStep,
    next: &[ScriptStep],
) -> Result<()> {
    let elects_fallback = |verb| matches!(verb, ScriptVerb::ChoosePlayer | ScriptVerb::Accept);
    if !elects_fallback(step.verb)
        && !(step.verb == ScriptVerb::Choose
            && matches!(next.iter().find(|step| !matches!(step, ScriptStep::Check { .. })),
                Some(ScriptStep::Action(action)) if elects_fallback(action.verb)))
    {
        return Ok(());
    }
    let pack = scenario.engine.card_pack().clone();
    let asked_for_targets = scenario.read_recipient(actor, |recipient| {
        let Some(pending) = recipient.recipient().graph().pending_targets.as_ref() else {
            return false;
        };
        if pending.purpose != vizier_magic::SemanticTargetChoicePurpose::Targets {
            return false;
        }
        resolving_trigger_ability(recipient, Some(pending.subject))
            .and_then(|id| pack.catalog().ability(id))
            .is_some_and(|definition| {
                !definition.targets.is_empty()
                    && [
                        "trigger.upkeep_sacrifice_basic_lands_or_opponent_control",
                        "trigger.upkeep_sacrifice_set_or_opponent_control",
                    ]
                    .into_iter()
                    .filter_map(|path| pack.catalog().registries.mechanics.id_for(path))
                    .any(|mechanic| mechanic == definition.mechanic)
            })
    })?;
    if asked_for_targets {
        return Err(ComplianceError::invalid(
            "Vizier requested announcement targets for the sacrifice-or-control upkeep",
        ));
    }
    Ok(())
}

pub(crate) fn decision_shape(view: &MagicView) -> Option<&'static str> {
    [
        (view.decision.is_some(), "targets"),
        (view.mode.is_some(), "modes"),
        (view.object_group.is_some(), "an object group"),
        (view.object_choice.is_some(), "an object choice"),
        (view.value_choice.is_some(), "a value"),
        (view.basic_land_type.is_some(), "a basic land type"),
        (view.text_word.is_some(), "a text word"),
        (view.tap_state.is_some(), "a tap-state choice"),
        (view.trigger_order.is_some(), "trigger order"),
        (view.damage_order.is_some(), "damage order"),
        (view.payment.is_some(), "payment"),
        (view.variable.is_some(), "a variable"),
        (view.replacement.is_some(), "a replacement"),
        (view.mana_ability.is_some(), "a mana ability"),
        (view.proliferate.is_some(), "proliferate"),
        (view.venture.is_some(), "venture"),
        (view.component.is_some(), "a component"),
        (view.discard_placement.is_some(), "discard placement"),
    ]
    .into_iter()
    .find_map(|(pending, description)| pending.then_some(description))
}

pub(crate) fn bottom_equivalent_cards(
    scenario: &mut Scenario,
    actor: PlayerId,
    group: &vizier_magic::VisibleObjectGroupDecision,
) -> Result<()> {
    let equivalent = scenario.read(actor, |view| {
        let Some(player) = view
            .players
            .iter()
            .find(|player| player.id == group.subject)
        else {
            return false;
        };
        let mut definitions = player
            .hand
            .iter()
            .filter(|card| group.candidates.contains(&card.handle))
            .map(|card| card.definition);
        definitions
            .next()
            .is_some_and(|first| definitions.all(|card| card == first))
    })?;
    if !equivalent {
        return Err(ComplianceError::unsupported(
            "mulligan sequencing requires a bottom choice between distinct cards",
        ));
    }
    reply(
        scenario,
        actor,
        (
            group.subject,
            ChoiceCommand::ObjectGroup {
                id: group.id,
                revision: group.revision,
                handles: group
                    .candidates
                    .iter()
                    .copied()
                    .take(group.minimum as usize)
                    .collect(),
            },
        ),
    )
}

fn forced_required_target(
    recipient: &PlayerView,
) -> Option<(
    &vizier_magic::VisibleTargetDecision,
    &TargetGroupRequest,
    VisibleTarget,
    vizier_magic::SemanticPendingSubject,
)> {
    let view = recipient.view();
    let decision = view
        .decision
        .as_ref()
        .filter(|decision| decision.authority == view.viewer)?;
    let [group] = decision.groups.as_slice() else {
        return None;
    };
    let [target] = group.candidates.as_slice() else {
        return None;
    };
    let graph = recipient.recipient().graph();
    let pending = graph.pending_targets.as_ref()?;
    let [announced] = pending.groups.as_slice() else {
        return None;
    };
    // The displayed maximum can be clamped to the number of legal targets.
    (announced.minimum == 1
        && announced.maximum == 1
        && group.division_total.is_none()
        && pending.purpose == vizier_magic::SemanticTargetChoicePurpose::Targets)
        .then_some((decision, group, *target, pending.subject))
}

pub(super) fn forced_trigger_target(
    recipient: &PlayerView,
) -> Option<(
    &vizier_magic::VisibleTargetDecision,
    &TargetGroupRequest,
    VisibleTarget,
)> {
    let (decision, group, target, subject) = forced_required_target(recipient)?;
    (recipient.recipient().graph().resolving.is_none()
        && sequences::resolving_trigger_ability(recipient, Some(subject)).is_some())
    .then_some((decision, group, target))
}

fn forced_player_reassignment(recipient: &PlayerView, pack: &CardPack) -> Option<Choice> {
    let (decision, group, target @ VisibleTarget::Player(_), subject) =
        forced_required_target(recipient)?
    else {
        return None;
    };
    let vizier_magic::SemanticPendingSubject::ResolutionAbility(resolver) = subject else {
        return None;
    };
    let row = recipient
        .recipient()
        .graph()
        .stack
        .iter()
        .find(|row| row.object == resolver)?;
    let ability = pack
        .catalog()
        .ability(row.references.activated.as_ref()?.definition)?;
    let [restriction] = ability.targets.as_slice() else {
        return None;
    };
    (restriction.predicate
        == vizier_content_magic::TargetPredicate::SpellWithSingleTargetAtChosenXHalfManaValue)
        .then(|| target_answer(decision, group, vec![target]))
}

/// Cantrip takes the sole required target for these decisions without asking.
pub(crate) fn answer_forced_target_for_refusal(
    scenario: &mut Scenario,
    actor: PlayerId,
) -> Result<bool> {
    let pack = scenario.engine.card_pack().clone();
    let answer = scenario.read_recipient(actor, |recipient| {
        forced_trigger_target(recipient)
            .map(|(decision, group, target)| target_answer(decision, group, vec![target]))
            .or_else(|| forced_player_reassignment(recipient, &pack))
    })?;
    let Some(answer) = answer else {
        return Ok(false);
    };
    reply(scenario, actor, answer)?;
    Ok(true)
}

fn default_hand_cloak(recipient: &PlayerView, pack: &CardPack, actor: PlayerId) -> Option<Choice> {
    let view = recipient.view();
    let graph = recipient.recipient().graph();
    let choice = view.object_choice.as_ref().filter(|choice| {
        choice.authority == actor && choice.prompt == "Choose a card from the inspected cards"
    })?;
    let pending = graph.pending_object_choice.as_ref()?;
    let vizier_magic::SemanticPendingSubject::ResolutionAbility(source) = pending.subject else {
        return None;
    };
    let row = graph.stack.iter().find(|item| item.object == source)?;
    let definition = pack
        .catalog()
        .ability(row.references.triggered.as_ref()?.definition)?;
    let program = match row.references.choices.as_ref()?.modes.as_slice() {
        [] => definition.programs.resolution?,
        [mode] => {
            definition
                .mode_choice
                .as_ref()?
                .modes
                .iter()
                .find(|option| option.ordinal == mode.0)?
                .program
        }
        _ => return None,
    };
    let instruction =
        vizier_content_magic::cloak_program::decode(pack.catalog().program(program)?)?;
    if instruction.procedure != vizier_rules::CloakProcedure::Hand {
        return None;
    }
    // Default to the first offered card in the choosing player's own hand.
    let player = view
        .players
        .iter()
        .find(|player| player.id == choice.subject)?;
    let handle = player
        .hand
        .iter()
        .find(|card| choice.candidates.contains(&card.handle))?
        .handle;
    Some((
        choice.subject,
        ChoiceCommand::Object {
            id: choice.id,
            revision: choice.revision,
            handle,
        },
    ))
}

pub(super) fn stored_number<'a>(
    recipient: &'a PlayerView,
    pack: &CardPack,
) -> Option<(
    &'a vizier_magic::VisibleVariableDecision,
    &'a vizier_magic::PendingVariable,
    vizier_content_magic::StoredIntegerChoice,
)> {
    use vizier_magic::SemanticPendingSubject;

    let view = recipient.view();
    let graph = recipient.recipient().graph();
    let decision = view.variable.as_ref()?;
    let [variable] = decision.variables.as_slice() else {
        return None;
    };
    let stored = match graph.pending_variables.as_ref()?.subject {
        SemanticPendingSubject::ResolutionAbility(object) => {
            let row = graph.stack.iter().find(|row| row.object == object)?;
            let ability = pack
                .catalog()
                .ability(row.references.triggered.as_ref()?.definition)?;
            let program = pack.catalog().program(ability.programs.resolution?)?;
            vizier_content_magic::decode_object_stored_integer(program).ok()??
        }
        SemanticPendingSubject::ResolutionSpell(object) => {
            let card = view
                .stack
                .iter()
                .find(|row| row.handle == object.0)?
                .definition?;
            pack.entry_stored_integer(card)?
        }
        _ => return None,
    };
    (variable.id.0 == 0
        && variable.minimum.get() == stored.minimum
        && variable.maximum.get() == stored.maximum)
        .then_some((decision, variable, stored))
}

pub(super) fn riot_entry_choice(
    recipient: &PlayerView,
    pack: &CardPack,
    step: &ActionStep,
) -> Option<Choice> {
    let (decision, variable, stored) = stored_number(recipient, pack)?;
    if stored != vizier_content_magic::riot::choice(1) || step.arguments.len() != 1 {
        return None;
    }
    let name = step.positional().next()?;
    let value = if name.eq_ignore_ascii_case("+1/+1 counter") {
        GameInt::new(1)
    } else if name.eq_ignore_ascii_case("Haste") {
        GameInt::ZERO
    } else {
        return None;
    };
    Some((
        decision.subject,
        ChoiceCommand::Direct(MagicCommand::ChooseVariables {
            decision_id: decision.id,
            decision_revision: decision.revision,
            variables: vec![vizier_magic::VariableSelection {
                variable: variable.id,
                value,
            }],
        }),
    ))
}

fn default_stored_number(recipient: &PlayerView, pack: &CardPack) -> Option<Choice> {
    let (decision, variable, stored) = stored_number(recipient, pack)?;
    let command = if stored.optional {
        MagicCommand::DecisionCancellation {
            decision_id: decision.id,
            decision_revision: decision.revision,
        }
    } else {
        MagicCommand::ChooseVariables {
            decision_id: decision.id,
            decision_revision: decision.revision,
            variables: vec![vizier_magic::VariableSelection {
                variable: variable.id,
                value: variable.minimum,
            }],
        }
    };
    Some((decision.subject, ChoiceCommand::Direct(command)))
}

fn default_combat_payment_order(recipient: &PlayerView, actor: PlayerId) -> Option<Choice> {
    let choice = recipient.view().object_choice.as_ref().filter(|choice| {
        choice.authority == actor && choice.prompt == "Choose the next attacker for a payment offer"
    })?;
    let graph = recipient.recipient().graph();
    let (vizier_magic::SemanticPendingSubject::ResolutionSpell(source)
    | vizier_magic::SemanticPendingSubject::ResolutionAbility(source)) =
        graph.pending_object_choice.as_ref()?.subject
    else {
        return None;
    };
    let stack = graph.stack.iter().find(|stack| stack.object == source)?;
    let handle = stack
        .references
        .target_groups
        .iter()
        .flatten()
        .find_map(|target| {
            let vizier_magic::SemanticReferenceTarget::Object(
                vizier_magic::SemanticObjectReference::Present(handle),
            ) = target
            else {
                return None;
            };
            choice.candidates.contains(&handle.0).then_some(handle.0)
        })?;
    Some((
        choice.subject,
        ChoiceCommand::Object {
            id: choice.id,
            revision: choice.revision,
            handle,
        },
    ))
}

pub(super) fn default_choice(
    recipient: &PlayerView,
    pack: &CardPack,
    actor: PlayerId,
) -> Option<Choice> {
    let view = recipient.view();
    if let Some(order) = default_combat_payment_order(recipient, actor) {
        return Some(order);
    }
    if let Some(choice) = optional_untap(recipient, false)
        .or_else(|| revealed_card_life_payment(recipient, false))
        .or_else(|| resolution_resource_answer(resolution_resource_choice(recipient, pack)?, false))
    {
        return Some(choice);
    }
    if let Some((_, choice)) = sequences::blocking_pile(recipient)
        && choice.candidates.is_empty()
    {
        return Some(sequences::complete_open_sequence(choice));
    }
    if let Some(choice) = default_hand_cloak(recipient, pack, actor) {
        return Some(choice);
    }
    if let Some(group) = &view.object_group
        && group.authority == actor
        && (group.kind == ObjectGroupChoiceKind::CoordinatedLandSelection
            || group.kind == ObjectGroupChoiceKind::LibrarySelection
                && group.prompt == "Choose a permanent card to put onto the battlefield")
        && group.maximum == 0
        && group.candidates.is_empty()
    {
        return Some((
            group.subject,
            ChoiceCommand::ObjectGroup {
                id: group.id,
                revision: group.revision,
                handles: Vec::new(),
            },
        ));
    }
    if let Some(choice) = default_stored_number(recipient, pack) {
        return Some(choice);
    }
    if let Some((decision, variable, _)) =
        crate::payment::optional_source_counter_payment(recipient, pack)
    {
        return Some((
            decision.subject,
            ChoiceCommand::Direct(MagicCommand::ChooseVariables {
                decision_id: decision.id,
                decision_revision: decision.revision,
                variables: vec![vizier_magic::VariableSelection {
                    variable: variable.id,
                    value: GameInt::ZERO,
                }],
            }),
        ));
    }
    if let Some(group) = &view.object_group
        && group.authority == actor
        && places_hand_cards_on_top(group)
        && group.minimum == group.maximum
    {
        // Cantrip places the first eligible hand cards one by one. Vizier
        // takes the same card list in the resulting top-first order.
        return Some((
            group.subject,
            ChoiceCommand::ObjectGroup {
                id: group.id,
                revision: group.revision,
                handles: group
                    .candidates
                    .iter()
                    .take(group.minimum as usize)
                    .rev()
                    .copied()
                    .collect(),
            },
        ));
    }
    if let Some(mode) = &view.mode
        && mode.authority == actor
        && mode.prompt == "Choose modes"
        && mode.minimum == mode.maximum
        && mode.minimum as usize <= mode.modes.len()
        && recipient
            .recipient()
            .graph()
            .pending_modes
            .as_ref()
            .is_some_and(|pending| {
                let vizier_magic::SemanticPendingSubject::ResolutionAbility(source) =
                    pending.subject
                else {
                    return false;
                };
                recipient
                    .recipient()
                    .graph()
                    .stack
                    .iter()
                    .any(|item| item.object == source && item.references.triggered.is_some())
            })
    {
        return Some((
            mode.subject,
            ChoiceCommand::Direct(MagicCommand::ChooseModes {
                decision_id: mode.id,
                decision_revision: mode.revision,
                modes: mode
                    .modes
                    .iter()
                    .take(mode.minimum as usize)
                    .copied()
                    .collect(),
            }),
        ));
    }
    if let Some(order) = &view.trigger_order
        && order.authority == actor
    {
        return Some((
            order.subject,
            ChoiceCommand::Direct(MagicCommand::ChooseTriggerOrder {
                decision_id: order.id,
                decision_revision: order.revision,
                order: order
                    .candidates
                    .iter()
                    .map(|candidate| candidate.id)
                    .collect(),
            }),
        ));
    }
    if let Some(choice) = sequences::optional_resolution_discard(recipient) {
        return Some((
            choice.subject,
            ChoiceCommand::Direct(MagicCommand::DecisionCancellation {
                decision_id: choice.id,
                decision_revision: choice.revision,
            }),
        ));
    }
    if let Some(choice) = &view.object_choice
        && choice.authority == actor
        && !choice.cancelable
        && let Some(handle) = match choice.candidates.as_slice() {
            [only] => Some(only),
            many if recipient.recipient().graph().pending_legend_rule.is_some() => many.first(),
            many if sequences::is_discard_selection(recipient) => many.first(),
            _ => None,
        }
    {
        return Some((
            choice.subject,
            ChoiceCommand::Object {
                id: choice.id,
                revision: choice.revision,
                handle: *handle,
            },
        ));
    }
    if let Some(group) = &view.object_group
        && group.authority == actor
        && group.cancelable
        && group.kind == ObjectGroupChoiceKind::CostPayment
        && crate::payment::is_resolution(
            recipient
                .recipient()
                .graph()
                .pending_object_group
                .as_ref()
                .map(|pending| pending.subject),
        )
    {
        return Some((
            group.subject,
            ChoiceCommand::Direct(MagicCommand::DecisionCancellation {
                decision_id: group.id,
                decision_revision: group.revision,
            }),
        ));
    }
    if let Some(group) = &view.object_group
        && group.authority == actor
        && !group.ordered
        && group.minimum == group.maximum
        && (group.minimum as usize == group.candidates.len()
            || group.kind == ObjectGroupChoiceKind::SacrificePermanents
                && !group.cancelable
                && group.minimum as usize <= group.candidates.len()
                && crate::payment::is_resolution(
                    recipient
                        .recipient()
                        .graph()
                        .pending_object_group
                        .as_ref()
                        .map(|pending| pending.subject),
                ))
    {
        // A missing answer uses the first legal subset of a mandatory
        // resolution sacrifice, as Cantrip's scenario driver does.
        return Some((
            group.subject,
            ChoiceCommand::ObjectGroup {
                id: group.id,
                revision: group.revision,
                handles: group
                    .candidates
                    .iter()
                    .copied()
                    .take(group.minimum as usize)
                    .collect(),
            },
        ));
    }
    None
}

pub(super) fn trigger_choice(
    recipient: &PlayerView,
    pack: &CardPack,
    step: &ActionStep,
) -> Result<Option<Choice>> {
    let view = recipient.view();
    let Some(decision) = view
        .trigger_order
        .as_ref()
        .filter(|decision| decision.authority == view.viewer)
    else {
        return Ok(None);
    };
    let mut order = Vec::new();
    for spec in step.positional() {
        let wanted = spec.trim().to_lowercase();
        let candidate = decision
            .candidates
            .iter()
            .filter(|candidate| !order.contains(&candidate.id))
            .find(|candidate| {
                candidate.source.is_some_and(|handle| {
                    matches!(
                        select_target(
                            recipient,
                            pack,
                            Some(spec),
                            &[VisibleTarget::Handle(handle)]
                        ),
                        Ok(Some(_))
                    )
                }) || candidate.rules_text.iter().any(|block| {
                    block
                        .tokens
                        .iter()
                        .map(|token| token.text.as_str())
                        .collect::<String>()
                        .to_lowercase()
                        .contains(&wanted)
                }) || candidate.ability.is_some_and(|ability| {
                    ability_text(pack, ability)
                        .is_some_and(|text| text.to_lowercase().contains(&wanted))
                })
            })
            .ok_or_else(|| {
                ComplianceError::unsupported(format!(
                    "trigger {spec:?} is not identifiable in the visible order choices"
                ))
            })?;
        order.push(candidate.id);
    }
    if order.len() != decision.candidates.len() {
        return Err(ComplianceError::invalid(
            "script must order all visible triggers",
        ));
    }
    Ok(Some((
        decision.subject,
        ChoiceCommand::Direct(MagicCommand::ChooseTriggerOrder {
            decision_id: decision.id,
            decision_revision: decision.revision,
            order,
        }),
    )))
}

pub(super) fn discard_choice(
    view: &MagicView,
    pack: &vizier_magic::CardPack,
    step: Option<&ActionStep>,
    cleanup: bool,
) -> Result<Option<Choice>> {
    let Some(group) = view.object_group.as_ref().filter(|group| {
        group.authority == view.viewer && group.kind == ObjectGroupChoiceKind::CleanupDiscard
    }) else {
        return Ok(None);
    };
    if group.minimum != group.maximum {
        return if cleanup {
            Err(ComplianceError::unsupported(
                "variable cleanup discard count",
            ))
        } else {
            Ok(None)
        };
    }
    let hand = &view
        .players
        .iter()
        .find(|player| player.id == group.subject)
        .ok_or_else(|| ComplianceError::fault("discard has no player"))?
        .hand;
    let count = group.minimum as usize;
    let mut handles = Vec::new();
    if !cleanup && step.is_none() {
        // The scenario driver's default takes the first legal cards from a
        // mandatory resolution discard. The recipient must see its own hand.
        if group.cancelable
            || group.ordered
            || (count != group.candidates.len() && !is_resolution_discard_prompt(group))
            || !group
                .candidates
                .iter()
                .all(|handle| hand.iter().any(|card| card.handle == *handle))
        {
            return Ok(None);
        }
        handles.extend(group.candidates.iter().copied().take(count));
    } else if let Some(step) = step {
        if !cleanup && !is_resolution_discard_prompt(group) {
            return Ok(None);
        }
        for name in step.positional() {
            let (name, number) = split_copy(name)
                .map_or((name.to_owned(), None), |(name, number)| {
                    (name, Some(number))
                });
            let mut copies = hand.iter().filter(|card| {
                pack.name_for_definition(card.definition)
                    .is_some_and(|actual| actual.eq_ignore_ascii_case(&name))
            });
            let found = if let Some(number) = number {
                copies.nth(number.saturating_sub(1)).filter(|_| number != 0)
            } else {
                copies.find(|card| !handles.contains(&card.handle))
            };
            let card = found.ok_or_else(|| {
                ComplianceError::invalid(format!("discard card {name:?} not in hand"))
            })?;
            handles.push(card.handle);
        }
    } else {
        // Cantrip's default discards from the end of the hand in hand order.
        let tail = hand
            .len()
            .checked_sub(count)
            .ok_or_else(|| ComplianceError::unsupported("discard lacks a visible hand"))?;
        handles.extend(hand[tail..].iter().map(|card| card.handle));
    }
    if handles.len() != count
        || handles
            .iter()
            .any(|handle| !group.candidates.contains(handle))
    {
        return Err(ComplianceError::invalid(
            "discard choice does not match its offer",
        ));
    }
    Ok(Some((
        group.subject,
        ChoiceCommand::ObjectGroup {
            id: group.id,
            revision: group.revision,
            handles,
        },
    )))
}

pub(super) fn places_hand_cards_on_top(group: &vizier_magic::VisibleObjectGroupDecision) -> bool {
    group.kind == ObjectGroupChoiceKind::CleanupDiscard
        && group.ordered
        && group.prompt == "Put cards on top of your library, top to bottom"
}

pub(super) fn is_resolution_discard_prompt(
    group: &vizier_magic::VisibleObjectGroupDecision,
) -> bool {
    group.kind == ObjectGroupChoiceKind::CleanupDiscard && group.prompt == "Choose cards to discard"
}
