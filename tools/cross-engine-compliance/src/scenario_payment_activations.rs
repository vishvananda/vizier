//! Choose mana activations and answer associated payment requests.
use super::{
    ActionStep, AnalysisHandle, ComplianceError, GameInt, MagicCommand, MagicOutcome, ManaKind,
    ManaPaymentChoice, PlayerId, Result, Scenario, ScriptStep, ScriptVerb, SemanticPendingSubject,
    SimulationPaymentSelection, VariableSelection, ZoneKind, card_handles, choices, is_resolution,
    mana_kind, pick,
};

pub(crate) enum PriorityManaChoice {
    Select(Box<vizier_magic::ActionOffer>),
    Cancel,
}

pub(crate) fn choose_priority_mana_variant(
    recipient: &vizier_magic::PlayerView,
    pack: &vizier_magic::CardPack,
    player: PlayerId,
    activate: &ActionStep,
    next: Option<&ScriptStep>,
) -> Result<Option<PriorityManaChoice>> {
    let Some(ScriptStep::Action(step)) = next else {
        return Ok(None);
    };
    if activate.verb != ScriptVerb::Activate
        || activate.zone != Some(ZoneKind::Battlefield)
        || step.bot != activate.bot
        || !matches!(step.verb, ScriptVerb::Modes | ScriptVerb::Cancel)
    {
        return Ok(None);
    }
    if step.verb == ScriptVerb::Modes
        && let Some(ordinal) = step.raw_arguments.trim().parse::<usize>().ok()
    {
        return numbered_land_mana_replacement(recipient, pack, player, activate, ordinal);
    }
    if !activate.arguments.is_empty() {
        return Ok(None);
    }
    let wanted = if step.verb == ScriptVerb::Modes {
        let Some(wanted) = mana_output_bundle(&step.raw_arguments) else {
            return Ok(None);
        };
        Some(wanted)
    } else {
        None
    };
    let Some(name) = activate.card.as_deref() else {
        return Ok(None);
    };
    let handles = card_handles(recipient, pack, player, ZoneKind::Battlefield, name);
    let Some(&source) = pick(&handles, activate.copy) else {
        return Ok(None);
    };
    let candidates = recipient
        .view()
        .actions
        .iter()
        .filter(|offer| {
            offer.kind == vizier_magic::VisibleActionKind::ActivateManaAbility
                && offer.source == Some(source)
        })
        .collect::<Vec<_>>();
    let [first, ..] = candidates.as_slice() else {
        return Ok(None);
    };
    if candidates.len() < 2
        || !candidates.iter().all(|offer| {
            offer.ability_ordinal == first.ability_ordinal
                && mana_output_bundle(&offer.label).is_some()
        })
    {
        return Ok(None);
    }
    let Some(wanted) = wanted else {
        return Ok(Some(PriorityManaChoice::Cancel));
    };
    let mut matches = candidates
        .into_iter()
        .filter(|offer| mana_output_bundle(&offer.label).as_ref() == Some(&wanted));
    let option = matches
        .next()
        .filter(|_| matches.next().is_none())
        .ok_or_else(|| {
            ComplianceError::invalid("the requested mana bundle is not uniquely offered")
        })?;
    Ok(Some(PriorityManaChoice::Select(Box::new(option.clone()))))
}

fn numbered_land_mana_replacement(
    recipient: &vizier_magic::PlayerView,
    pack: &vizier_magic::CardPack,
    player: PlayerId,
    activate: &ActionStep,
    ordinal: usize,
) -> Result<Option<PriorityManaChoice>> {
    use vizier_content_magic::ManaColor;
    use vizier_magic::VisibleActionKind;

    let Some(name) = activate.card.as_deref() else {
        return Ok(None);
    };
    if !activate
        .arguments
        .iter()
        .all(|argument| argument.key.as_deref() == Some("Ability"))
    {
        return Ok(None);
    }
    let handles = card_handles(recipient, pack, player, ZoneKind::Battlefield, name);
    let Some(&source) = pick(&handles, activate.copy) else {
        return Ok(None);
    };
    let view = recipient.view();
    let Some(land) = recipient
        .recipient()
        .graph()
        .battlefield
        .iter()
        .find(|row| row.handle.0 == source)
    else {
        return Ok(None);
    };
    let mut outputs = Vec::new();
    for (_, color) in &land.characteristics.mana_replacements {
        let kind = match color {
            ManaColor::White => ManaKind::White,
            ManaColor::Blue => ManaKind::Blue,
            ManaColor::Black => ManaKind::Black,
            ManaColor::Red => ManaKind::Red,
            ManaColor::Green => ManaKind::Green,
            ManaColor::Colorless => ManaKind::Colorless,
        };
        if !outputs.contains(&kind) {
            outputs.push(kind);
        }
    }
    if outputs.len() < 2 {
        return Ok(None);
    }
    let offers = view
        .actions
        .iter()
        .filter(|offer| {
            offer.kind == VisibleActionKind::ActivateManaAbility && offer.source == Some(source)
        })
        .collect::<Vec<_>>();
    let Some(first) = offers.iter().copied().find(|offer| {
        if let Some(kind) = activate.named("Ability").and_then(crate::mana_symbol) {
            is_basic_land_mana_ability(pack, offer, kind)
        } else {
            crate::ability_matches(view, pack, offer, activate)
        }
    }) else {
        return Ok(None);
    };
    let variants = offers
        .into_iter()
        .filter(|offer| offer.ability_ordinal == first.ability_ordinal)
        .collect::<Vec<_>>();
    if variants.len() != outputs.len()
        || !outputs.iter().all(|kind| {
            variants
                .iter()
                .any(|offer| offer.mana_kind == Some((*kind).into()))
        })
    {
        return Ok(None);
    }
    let chosen = ordinal
        .checked_sub(1)
        .and_then(|index| outputs.get(index))
        .and_then(|kind| {
            variants
                .iter()
                .find(|offer| offer.mana_kind == Some((*kind).into()))
        })
        .ok_or_else(|| ComplianceError::invalid("mana replacement ordinal is out of range"))?;
    Ok(Some(PriorityManaChoice::Select(Box::new(
        (**chosen).clone(),
    ))))
}

fn is_basic_land_mana_ability(
    pack: &vizier_magic::CardPack,
    offer: &vizier_magic::ActionOffer,
    kind: ManaKind,
) -> bool {
    let name = match kind {
        ManaKind::White => "Plains",
        ManaKind::Blue => "Island",
        ManaKind::Black => "Swamp",
        ManaKind::Red => "Mountain",
        ManaKind::Green => "Forest",
        ManaKind::Colorless => return false,
    };
    let Some(program) = offer
        .ability_definition
        .and_then(|id| pack.catalog().ability(id))
        .and_then(|ability| ability.programs.resolution)
        .and_then(|id| pack.catalog().program(id))
    else {
        return false;
    };
    pack.id_for_name(name).is_some_and(|card| {
        pack.mana_ability_definitions(card).iter().any(|intrinsic| {
            intrinsic
                .programs
                .resolution
                .and_then(|id| pack.catalog().program(id))
                == Some(program)
        })
    })
}

pub(super) fn mana_output_bundle(label: &str) -> Option<Vec<ManaKind>> {
    if !label.get(..4)?.eq_ignore_ascii_case("Add ") {
        return None;
    }
    // Accept adjacent symbols and symbols separated by the native "+" label.
    let mut symbols = label.get(4..)?;
    let mut bundle = Vec::new();
    loop {
        symbols = symbols.trim_start_matches(|ch: char| ch == '+' || ch.is_ascii_whitespace());
        if symbols.is_empty() {
            break;
        }
        let (symbol, rest) = symbols.strip_prefix('{')?.split_once('}')?;
        bundle.push(mana_kind(symbol)?);
        symbols = rest;
    }
    bundle.sort_unstable();
    (!bundle.is_empty()).then_some(bundle)
}

pub(super) fn repeated_count(step: &ActionStep) -> Option<usize> {
    (step.verb == ScriptVerb::PayCost)
        .then(|| step.named("Times")?.parse().ok())
        .flatten()
}

pub(super) fn destruction_payment(
    recipient: &vizier_magic::PlayerView,
    times: usize,
) -> Result<Option<AnalysisHandle>> {
    let graph = recipient.recipient().graph();
    let Some(pending) = graph.pending_payment.as_ref() else {
        return Ok(None);
    };
    let SemanticPendingSubject::ResolutionSpell(spell) = pending.subject else {
        return Ok(None);
    };
    let Some(remaining) = pending.consecutive_destruction_costs() else {
        return Ok(None);
    };
    if times > remaining {
        return Err(ComplianceError::invalid(format!(
            "only {remaining} consecutive payments are available"
        )));
    }
    Ok(Some(spell))
}

pub(crate) fn try_repeated_destruction_cost(
    scenario: &mut Scenario,
    authority: PlayerId,
    step: &ActionStep,
) -> Result<bool> {
    let Some(times) = repeated_count(step) else {
        return Ok(false);
    };
    let spell =
        scenario.read_recipient(authority, |recipient| destruction_payment(recipient, times))??;
    let Some(spell) = spell else { return Ok(false) };
    pay_destruction_costs(
        scenario,
        authority,
        spell,
        PlayerId(step.bot as u32),
        times,
        SimulationPaymentSelection::default(),
    )?;
    Ok(true)
}

pub(super) fn pay_destruction_costs(
    scenario: &mut Scenario,
    authority: PlayerId,
    spell: AnalysisHandle,
    payer: PlayerId,
    times: usize,
    first: SimulationPaymentSelection,
) -> Result<()> {
    let mut selections =
        std::iter::once(first).chain(std::iter::repeat_with(SimulationPaymentSelection::default));
    for remaining in (1..=times).rev() {
        let floating = scenario.read_recipient(authority, |recipient| {
            if destruction_payment(recipient, remaining)? != Some(spell) {
                return Err(ComplianceError::invalid(
                    "the repeated spell payment ended early",
                ));
            }
            let view = recipient.view();
            let payment = view
                .payment
                .as_ref()
                .filter(|payment| payment.subject == payer)
                .ok_or_else(|| {
                    ComplianceError::invalid("the repeat is being paid by another player")
                })?;
            let [requirement] = payment.remaining.as_slice() else {
                return Err(ComplianceError::fault(
                    "destruction payment has no fixed generic cost",
                ));
            };
            let amount = usize::try_from(requirement.amount)
                .map_err(|_| ComplianceError::fault("invalid destruction cost amount"))?;
            Ok(payment
                .floating
                .iter()
                .take(amount)
                .map(|offer| offer.unit)
                .collect())
        })??;
        let mut selection = selections.next().expect("repeat has selections");
        selection.floating = floating;
        let outcome =
            scenario
                .clients
                .answer_payment_offer(&mut scenario.engine, authority, selection)?;
        choices::post_action(outcome)?;
    }
    Ok(())
}

pub(crate) fn optional_source_counter_payment<'a>(
    recipient: &'a vizier_magic::PlayerView,
    pack: &vizier_magic::CardPack,
) -> Option<(
    &'a vizier_magic::VisibleVariableDecision,
    &'a vizier_magic::PendingVariable,
    vizier_content_magic::CounterKind,
)> {
    use vizier_content_magic::{ResolutionNumberExpression, ResolutionPaymentCost};
    let view = recipient.view();
    let graph = recipient.recipient().graph();
    let decision = view.variable.as_ref()?;
    let [variable] = decision.variables.as_slice() else {
        return None;
    };
    if decision.prompt != "Choose amount" || variable.minimum != GameInt::ZERO {
        return None;
    }
    let SemanticPendingSubject::ResolutionAbility(source) =
        graph.pending_variables.as_ref()?.subject
    else {
        return None;
    };
    let stack = graph.stack.iter().find(|stack| stack.object == source)?;
    let ability = stack.references.triggered.as_ref()?.definition;
    let cost = &pack
        .catalog()
        .ability(ability)?
        .resolution_payment
        .as_ref()?
        .cost;
    let ResolutionPaymentCost::SourceCounters {
        amount: ResolutionNumberExpression::ResolutionVariable { variable: bound },
        counter,
    } = cost
    else {
        return None;
    };
    (u32::from(*bound) == variable.id.0).then_some((decision, variable, *counter))
}

pub(crate) fn try_variable_resolution_cost(
    scenario: &mut Scenario,
    authority: PlayerId,
    step: &ActionStep,
) -> Result<bool> {
    let amount = match step.verb {
        ScriptVerb::Decline => 0,
        ScriptVerb::PayCost => {
            let Some(amount) = step
                .named("Times")
                .and_then(|amount| amount.parse::<u32>().ok())
            else {
                return Ok(false);
            };
            amount
        }
        _ => return Ok(false),
    };
    let pack = scenario.engine.card_pack().clone();
    let decision = scenario.read_recipient(authority, |recipient| {
        let graph = recipient.recipient().graph();
        recipient
            .view()
            .variable
            .as_ref()
            .filter(|choice| {
                (choice.prompt == "Choose amount to pay"
                    || step.verb == ScriptVerb::Decline
                        && optional_source_counter_payment(recipient, &pack).is_some())
                    && choice.subject.0 == step.bot as u32
                    && is_resolution(
                        graph
                            .pending_variables
                            .as_ref()
                            .map(|pending| pending.subject),
                    )
            })
            .cloned()
    })?;
    let Some(decision) = decision else {
        return Ok(false);
    };
    let [variable] = decision.variables.as_slice() else {
        return Err(ComplianceError::unsupported(
            "variable payment has several amounts",
        ));
    };
    let value = GameInt::new(i64::from(amount));
    if !(variable.minimum..=variable.maximum).contains(&value) {
        return Err(ComplianceError::invalid(
            "scripted amount is outside the payment range",
        ));
    }
    let outcome = scenario.clients.answer(
        &mut scenario.engine,
        authority,
        decision.subject,
        MagicCommand::ChooseVariables {
            decision_id: decision.id,
            decision_revision: decision.revision,
            variables: vec![VariableSelection {
                variable: variable.id,
                value,
            }],
        },
    )?;
    if let MagicOutcome::SuspendedPayment(_) = outcome {
        let selection = scenario
            .read(authority, |view| view.payment.as_ref().cloned())?
            .ok_or_else(|| ComplianceError::fault("chosen amount has no recipient payment"))?;
        let outcome = scenario.clients.answer(
            &mut scenario.engine,
            authority,
            selection.subject,
            MagicCommand::ChoosePayment {
                decision_id: selection.id,
                decision_revision: selection.revision,
                choice: ManaPaymentChoice::auto_pay(),
            },
        )?;
        choices::post_action(outcome)?;
    } else {
        choices::post_action(outcome)?;
    }
    Ok(true)
}

/// Cantrip offers the mana and life alternatives separately. When the script
/// declines mana and immediately answers the life offer, use Vizier's combined
/// decision for that same payer and unresolved instruction.
pub(crate) fn try_alternative_life(
    scenario: &mut Scenario,
    actor: PlayerId,
    step: &ActionStep,
    followup: Option<&ScriptStep>,
) -> Result<bool> {
    let Some(ScriptStep::Action(followup)) = followup else {
        return Ok(false);
    };
    if step.verb != ScriptVerb::Decline
        || !step.arguments.is_empty()
        || followup.bot != step.bot
        || !followup.arguments.is_empty()
        || !matches!(followup.verb, ScriptVerb::Accept | ScriptVerb::Decline)
    {
        return Ok(false);
    }
    let Some(payment) = scenario.read(actor, |view| {
        view.payment
            .as_ref()
            .filter(|payment| payment.alternative_life_cost.is_some() && payment.cancelable)
            .cloned()
    })?
    else {
        return Ok(false);
    };
    if scenario.payment_draft.is_some() {
        return Err(ComplianceError::unsupported(
            "cannot decline a resolution cost after staging mana activations",
        ));
    }
    let choice = if followup.verb == ScriptVerb::Accept {
        ManaPaymentChoice::PayLife
    } else {
        ManaPaymentChoice::Cancel
    };
    let outcome = scenario.clients.answer(
        &mut scenario.engine,
        actor,
        payment.subject,
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.revision,
            choice,
        },
    )?;
    choices::post_action(outcome)?;
    scenario.life_election = None;
    Ok(true)
}

pub(crate) fn check_refused_variable(scenario: &mut Scenario, step: &ActionStep) -> Result<()> {
    let subject = PlayerId(step.bot as u32);
    let authority = scenario.choice_authority(subject, step.verb)?;
    let before = scenario
        .read(authority, |view| view.variable.clone())?
        .filter(|decision| decision.subject == subject && decision.authority == authority)
        .ok_or_else(|| {
            ComplianceError::invalid("a submitted refusal requires an open variable decision")
        })?;
    let [variable] = before.variables.as_slice() else {
        return Err(ComplianceError::unsupported(
            "submitted refusal for several variables",
        ));
    };
    let value = step
        .named("X")
        .and_then(|x| x.parse::<u32>().ok())
        .ok_or_else(|| ComplianceError::invalid("expected an integer variable answer"))?;
    let outcome = scenario.clients.answer(
        &mut scenario.engine,
        authority,
        subject,
        MagicCommand::ChooseVariables {
            decision_id: before.id,
            decision_revision: before.revision,
            variables: vec![VariableSelection {
                variable: variable.id,
                value: GameInt::new(i64::from(value)),
            }],
        },
    );
    match outcome {
        Ok(MagicOutcome::Rejected(_)) => {}
        Err(error) if error.kind() == vizier_compliance::ComplianceErrorKind::RecipientRejected => {
        }
        Ok(_) => {
            return Err(ComplianceError::invalid(
                "the authored variable answer was accepted",
            ));
        }
        Err(error) => return Err(error),
    }
    if !scenario.read(authority, |view| view.variable.as_ref() == Some(&before))? {
        return Err(ComplianceError::invalid(
            "the refused answer changed the pending decision",
        ));
    }
    Ok(())
}
