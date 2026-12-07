//! Handle explicit payment commands and additional-cost elections.
use super::{
    ActionStep, AnalysisHandle, ComplianceError, DeclaredMana, FailedControlledPayment, GameInt,
    MagicCommand, MagicOutcome, ManaPaymentChoice, ManaSource, OrderedPayment,
    PaymentPlanningLimits, PaymentSelection, Plan, PlayerId, RecipientPaymentFactsSource, Result,
    Scenario, ScriptStep, ScriptVerb, SemanticPendingSubject, SimulationPaymentSelection,
    VariableSelection, VisibleManaPaymentDecision, VisibleTarget, ZoneKind, choices,
    counter_payments, declared_mana, exact_plan, finish_for, inline_election_count,
    is_announcement, is_resolution, named_mana_source, quote_ordered_resolution_mana_payment,
    quote_scripted_payment_with_mana_choices, scripted_sources, spend_announced_mana,
    supports_ordered_resolution_mana_payment, triggered_mana,
};

pub(crate) fn try_explicit(
    scenario: &mut Scenario,
    actor: PlayerId,
    step: &ActionStep,
) -> Result<bool> {
    if try_ordered_payment(scenario, actor, step)? {
        return Ok(true);
    }
    if step.verb == ScriptVerb::PayCost
        && let Some(taps) = step.named("Convoke")
    {
        return Ok(finish_for(scenario, actor, &[], &[], Some(taps))?.is_some());
    }
    let choice = scenario
        .clients
        .read(&scenario.engine, actor, |recipient| {
            let view = recipient.view();
            let graph = recipient.recipient().graph();
            if let Some(x) = step.named("X") {
                let Some(variables) = &view.variable else {
                    return Ok(None);
                };
                let [variable] = variables.variables.as_slice() else {
                    return Err(ComplianceError::unsupported(
                        "payment declares several variables",
                    ));
                };
                let value = GameInt::new(i64::from(x.parse::<u32>().expect("validated X")));
                return Ok(Some((
                    variables.subject,
                    MagicCommand::ChooseVariables {
                        decision_id: variables.id,
                        decision_revision: variables.revision,
                        variables: vec![VariableSelection {
                            variable: variable.id,
                            value,
                        }],
                    },
                )));
            }
            let Some(payment) = &view.payment else {
                return Ok(None);
            };
            let pending = graph.pending_payment.as_ref();
            let resolution = is_resolution(pending.map(|pending| pending.subject));
            let combat = pending.is_some_and(|pending| pending.combat_declaration.is_some());
            let choice = match step.verb {
                ScriptVerb::Cancel
                    if payment.cancelable
                        || payment.authority == actor
                            && payment.subject.0 == step.bot as u32
                            && payment.subject != payment.authority
                            && is_announcement(pending.map(|pending| pending.subject)) =>
                {
                    // A positive scripted answer must be tried at this exact
                    // decision even if Vizier's delegated cast refuses it.
                    ManaPaymentChoice::Cancel
                }
                ScriptVerb::Decline
                    if is_resolution(
                        graph
                            .pending_payment
                            .as_ref()
                            .map(|pending| pending.subject),
                    ) && payment.cancelable =>
                {
                    ManaPaymentChoice::Cancel
                }
                ScriptVerb::Accept
                    if is_resolution(
                        graph
                            .pending_payment
                            .as_ref()
                            .map(|pending| pending.subject),
                    ) =>
                {
                    ManaPaymentChoice::auto_pay()
                }
                ScriptVerb::PayCost if (resolution || combat) && step.named("Times").is_none() => {
                    if let Some(declaration) = step.named("Spend").and_then(declared_mana) {
                        ManaPaymentChoice::Pay(spend_floating(
                            scenario.engine.card_pack(),
                            &graph.players,
                            payment.subject,
                            payment,
                            &declaration,
                        )?)
                    } else {
                        ManaPaymentChoice::auto_pay()
                    }
                }
                _ => return Ok(None),
            };
            Ok(Some((
                payment.subject,
                MagicCommand::ChoosePayment {
                    decision_id: payment.id,
                    decision_revision: payment.revision,
                    choice,
                },
            )))
        })??;
    let Some((subject, command)) = choice else {
        return Ok(false);
    };
    let canceled_block = if step.verb == ScriptVerb::Cancel {
        scenario.read_recipient(actor, crate::combat::BlockTakeback::pending)?
    } else {
        None
    };
    let failed_controlled_payment = if step.verb == ScriptVerb::Cancel {
        scenario
            .clients
            .read(&scenario.engine, actor, |recipient| {
                let payment = recipient.view().payment.as_ref()?;
                let draft = scenario
                    .payment_draft
                    .as_ref()
                    .filter(|draft| draft.belongs_to(payment))?;
                FailedControlledPayment::capture(recipient, payment, &draft.sources)
            })?
    } else {
        None
    };
    let outcome = scenario
        .clients
        .answer(&mut scenario.engine, actor, subject, command)?;
    if let (Some(failure), MagicOutcome::SuspendedVariables(_)) =
        (failed_controlled_payment, &outcome)
    {
        scenario.failed_controlled_payment = Some(failure);
    }
    if step.verb == ScriptVerb::Cancel && matches!(outcome, MagicOutcome::DecisionAborted) {
        scenario.block_takeback = canceled_block;
    } else {
        choices::post_action(outcome)?;
    }
    scenario.payment_draft = None;
    scenario.life_election = None;
    Ok(true)
}

fn ordered_payment(
    recipient: &vizier_magic::PlayerView,
    pack: &vizier_magic::CardPack,
    previous: Option<OrderedPayment>,
) -> Option<OrderedPayment> {
    let graph = recipient.recipient().graph();
    let pending = graph.pending_payment.as_ref()?;
    supports_ordered_resolution_mana_payment(pack, graph).then(|| {
        let subject = pending.subject;
        let payer = pending.decision_player;
        let alternative = previous
            .filter(|payment| payment.subject == subject && payment.payer == payer)
            .map_or(0, |payment| payment.alternative);
        OrderedPayment {
            subject,
            payer,
            alternative,
        }
    })
}

fn quote_ordered_payment(
    recipient: &vizier_magic::PlayerView,
    pack: &vizier_magic::CardPack,
    payment: OrderedPayment,
    selected: Option<&[u32]>,
) -> Result<vizier_magic::RecipientOrderedManaPayment> {
    quote_ordered_resolution_mana_payment(
        pack,
        &recipient
            .recipient()
            .search_request(&RecipientPaymentFactsSource, &[], 1, [0; 32]),
        recipient.view(),
        payment.alternative,
        selected,
        PaymentPlanningLimits {
            work_per_transition: 4096,
            ..Default::default()
        },
    )
    .map_err(|error| {
        ComplianceError::unsupported(format!("resolution alternative quote: {error:?}"))
    })
}

pub(crate) fn ordered_cost_available(
    recipient: &vizier_magic::PlayerView,
    pack: &vizier_magic::CardPack,
    previous: Option<OrderedPayment>,
) -> Result<Option<bool>> {
    let Some(payment) = ordered_payment(recipient, pack, previous) else {
        return Ok(None);
    };
    Ok(Some(
        quote_ordered_payment(recipient, pack, payment, None)?
            .floating
            .is_some(),
    ))
}

fn try_ordered_payment(
    scenario: &mut Scenario,
    actor: PlayerId,
    step: &ActionStep,
) -> Result<bool> {
    if !matches!(step.verb, ScriptVerb::Decline | ScriptVerb::PayCost)
        || !(step.arguments.is_empty()
            || step.verb == ScriptVerb::PayCost && step.named("Spend").is_some())
    {
        return Ok(false);
    }
    let pack = scenario.engine.card_pack().clone();
    let previous = scenario.ordered_payment;
    let decision =
        scenario.read_recipient(actor, |recipient| {
            let Some(payment) = recipient.view().payment.as_ref().filter(|payment| {
                payment.subject.0 == step.bot as u32 && payment.authority == actor
            }) else {
                return Ok(None);
            };
            let Some(alternative) = ordered_payment(recipient, &pack, previous) else {
                return Ok(None);
            };
            let selected = step
                .named("Spend")
                .and_then(declared_mana)
                .map(|declaration| {
                    spend_floating(
                        &pack,
                        &recipient.recipient().graph().players,
                        payment.subject,
                        payment,
                        &declaration,
                    )
                })
                .transpose()?;
            let quote = quote_ordered_payment(
                recipient,
                &pack,
                alternative,
                selected
                    .as_ref()
                    .map(|selection| selection.floating.as_slice()),
            )?;
            let choice = match step.verb {
                ScriptVerb::Decline if quote.has_next => None,
                ScriptVerb::Decline => Some(ManaPaymentChoice::Cancel),
                ScriptVerb::PayCost => Some(ManaPaymentChoice::Pay(PaymentSelection {
                    floating: quote.floating.ok_or_else(|| {
                        ComplianceError::invalid(
                            "the current resolution alternative cannot be paid with floating mana",
                        )
                    })?,
                    ..Default::default()
                })),
                _ => unreachable!("validated resolution cost action"),
            };
            Ok(Some((alternative, payment.id, payment.revision, choice)))
        })??;
    let Some((mut alternative, id, revision, choice)) = decision else {
        return Ok(false);
    };
    if let Some(choice) = choice {
        let outcome = scenario.clients.answer(
            &mut scenario.engine,
            actor,
            alternative.payer,
            MagicCommand::ChoosePayment {
                decision_id: id,
                decision_revision: revision,
                choice,
            },
        )?;
        choices::post_action(outcome)?;
        scenario.ordered_payment = None;
    } else {
        alternative.alternative += 1;
        scenario.ordered_payment = Some(alternative);
    }
    Ok(true)
}

pub(super) fn spend_floating(
    pack: &vizier_magic::CardPack,
    players: &[vizier_magic::SemanticPlayerState],
    actor: PlayerId,
    payment: &VisibleManaPaymentDecision,
    declaration: &[DeclaredMana],
) -> Result<PaymentSelection> {
    let player = players
        .iter()
        .find(|player| player.id == actor)
        .ok_or_else(|| ComplianceError::fault("payment has no payer"))?;
    let mut available = player
        .mana
        .iter()
        .map(|unit| unit.amount.get())
        .collect::<Vec<_>>();
    let mut floating = Vec::new();
    for asked in declaration {
        let entry = payment
            .floating
            .iter()
            .find(|offer| {
                offer.kind == asked.kind
                    && available
                        .get(offer.unit as usize)
                        .is_some_and(|&count| count > 0)
                    && asked.restriction.is_none_or(|label| {
                        player.mana.get(offer.unit as usize).is_some_and(|unit| {
                            crate::facts::mana_restriction(pack, unit) == Some(label)
                        })
                    })
            })
            .ok_or_else(|| {
                ComplianceError::invalid(format!(
                    "no offered {:?} mana matches the spend",
                    asked.kind
                ))
            })?;
        available[entry.unit as usize] -= 1;
        floating.push(entry.unit);
    }
    Ok(PaymentSelection {
        floating,
        ..Default::default()
    })
}

pub(super) fn inline_election(
    scenario: &mut Scenario,
    actor: PlayerId,
    election: ManaPaymentChoice,
) -> Result<()> {
    let decision = scenario
        .read(actor, |view| view.payment.clone())?
        .ok_or_else(|| ComplianceError::unsupported("payment election did not reach PlayerView"))?;
    if matches!(election, ManaPaymentChoice::Kick) && !decision.kicker_available {
        return Err(ComplianceError::unsupported(
            "kicker is not an available election",
        ));
    }
    let outcome = scenario.clients.answer(
        &mut scenario.engine,
        actor,
        decision.subject,
        MagicCommand::ChoosePayment {
            decision_id: decision.id,
            decision_revision: decision.revision,
            choice: election,
        },
    )?;
    choices::post_action(outcome)
}

/// Invite exactly the player spoken for by the script or the sole legal helper.
pub(crate) fn try_assist(
    scenario: &mut Scenario,
    actor: PlayerId,
    next: Option<&ScriptStep>,
) -> Result<Option<usize>> {
    let payer = scenario
        .read(actor, |view| view.payment.clone())?
        .filter(|payment| {
            payment.subject == actor
                && payment.authority == actor
                && !payment.assist_players.is_empty()
        });
    let Some(payer) = payer else {
        return Ok(None);
    };
    let (player, consumed) = match next {
        Some(ScriptStep::Action(step))
            if step.bot as u32 == actor.0 && step.verb == ScriptVerb::ChoosePlayer =>
        {
            let player = step
                .positional()
                .next()
                .and_then(crate::bot_id)
                .map(|seat| PlayerId(seat as u32))
                .filter(|player| payer.assist_players.contains(player))
                .ok_or_else(|| ComplianceError::invalid("the named assistant is not offered"))?;
            (player, 1)
        }
        _ => {
            let [only] = payer.assist_players.as_slice() else {
                return Ok(None);
            };
            (*only, 0)
        }
    };
    inline_election(scenario, actor, ManaPaymentChoice::Assist { player })?;
    Ok(Some(consumed))
}

pub(crate) fn finish(
    scenario: &mut Scenario,
    steps: &[ScriptStep],
    announced: Option<&ActionStep>,
) -> Result<usize> {
    if announced.is_some_and(|action| {
        action.verb == ScriptVerb::Cast
            && action.named("Ability").is_some_and(|ability| {
                ["morph", "megamorph", "disguise"]
                    .iter()
                    .any(|name| ability.eq_ignore_ascii_case(name))
            })
    }) && matches!(steps.first(), Some(ScriptStep::Action(step)) if step.verb == ScriptVerb::Concede)
    {
        return Ok(0);
    }
    if let Some(action) = announced {
        let actor = PlayerId(action.bot as u32);
        if let Some(count) = action
            .named("Delve")
            .and_then(|count| count.parse().ok())
            .filter(|&count: &usize| count > 0)
        {
            return pay_delve(scenario, actor, count, steps);
        }
        if let Some(tapped) = action.named("Tap") {
            tap_for_activation(scenario, actor, tapped)?;
            return Ok(0);
        }
        let elections = action
            .named("Kicked")
            .and_then(inline_election_count)
            .unwrap_or(0);
        let offspring =
            action.verb == ScriptVerb::Cast && offspring_election(scenario, actor, elections)?;
        if elections > 0 && !offspring {
            let exile = inline_additional_cost(scenario, actor, elections)?;
            if exile > 0 {
                let next = steps
                    .iter()
                    .find(|step| !matches!(step, ScriptStep::Check { .. }));
                if !next.is_some_and(|step| match step {
                    ScriptStep::Action(step) => {
                        step.bot == action.bot && step.verb == ScriptVerb::Choose
                    }
                    ScriptStep::Refused { action: step, .. } => {
                        step.bot == action.bot
                            && (step.verb == ScriptVerb::Choose || step.named("Kicked").is_some())
                    }
                    _ => false,
                }) {
                    pay_squad_exile(scenario, actor, exile)?;
                }
                return Ok(0);
            }
        }
        if let Some(declaration) = action.named("Spend").and_then(declared_mana) {
            if let Some(consumed) = triggered_mana::spend(scenario, action, steps, &declaration)? {
                return Ok(consumed);
            }
            spend_announced_mana(scenario, actor, &declaration)?;
            return Ok(0);
        }
    }
    let sacrifices = announced
        .into_iter()
        .flat_map(|action| &action.arguments)
        .filter(|arg| arg.key.as_deref() == Some("Sacrifice"))
        .map(|arg| arg.value.as_str())
        .collect::<Vec<_>>();
    if let Some(action) =
        announced.filter(|action| !sacrifices.is_empty() || action.named("Convoke").is_some())
    {
        let actor = PlayerId(action.bot as u32);
        return finish_for(scenario, actor, steps, &sacrifices, action.named("Convoke"))?
            .ok_or_else(|| {
                ComplianceError::unsupported("named sources did not reach a payment decision")
            });
    }
    for &actor in scenario.seats {
        if let Some(consumed) = finish_for(scenario, actor, steps, &[], None)? {
            return Ok(consumed);
        }
    }
    Ok(0)
}

/// The Cantrip fixture's Kicked count covers several optional spell costs.
fn inline_additional_cost(scenario: &mut Scenario, actor: PlayerId, count: u16) -> Result<usize> {
    let pack = scenario.engine.card_pack().clone();
    let (choice, exile_each) = scenario
        .read_recipient(actor, |recipient| {
            use vizier_content_magic::{SquadCost, TriggerCapture};
            let payment = recipient.view().payment.as_ref()?;
            match (
                payment.kicker_available,
                payment.buyback_available.is_available(),
                payment.replicate_available.as_slice(),
            ) {
                (true, false, []) if count == 1 => Some((ManaPaymentChoice::Kick, 0)),
                (false, true, []) if count == 1 => Some((ManaPaymentChoice::Buyback, 0)),
                (false, false, [ability]) => {
                    let exile_each = match pack
                        .catalog()
                        .ability(*ability)?
                        .trigger
                        .as_ref()?
                        .captures
                        .as_slice()
                    {
                        [TriggerCapture::SquadPayments(SquadCost::ExileGraveyard(amount))] => {
                            *amount
                        }
                        [
                            TriggerCapture::ReplicatePayments(_)
                            | TriggerCapture::SquadPayments(SquadCost::Mana(_)),
                        ] => 0,
                        _ => return None,
                    };
                    Some((
                        ManaPaymentChoice::Replicate { ability: *ability },
                        usize::from(exile_each),
                    ))
                }
                _ => None,
            }
        })?
        .ok_or_else(|| ComplianceError::unsupported("inline count has no unique offered cost"))?;
    for _ in 0..count {
        inline_election(scenario, actor, choice.clone())?;
    }
    Ok(exile_each * usize::from(count))
}

/// The requested higher election concerns the same cast the player is paying
/// for now. A public graveyard with too few cards cannot fund that election.
pub(crate) fn squad_exile_refusal(
    recipient: &vizier_magic::PlayerView,
    pack: &vizier_magic::CardPack,
    action: &ActionStep,
) -> Option<bool> {
    use vizier_content_magic::{SquadCost, TriggerCapture};
    if action.verb != ScriptVerb::Cast
        || action.zone != Some(ZoneKind::Hand)
        || action.copy.is_some()
    {
        return None;
    }
    let count = action.named("Kicked").and_then(inline_election_count)?;
    let view = recipient.view();
    let payment = view.payment.as_ref()?;
    let graph = recipient.recipient().graph();
    let SemanticPendingSubject::Cast(source) = graph.pending_payment.as_ref()?.subject else {
        return None;
    };
    let hand = graph
        .recipient_hand
        .iter()
        .find(|card| card.handle == source)?;
    let name = pack.name_for_definition(hand.definition)?;
    let actor = PlayerId(action.bot as u32);
    if payment.subject != actor || !action.card.as_ref()?.eq_ignore_ascii_case(name) {
        return None;
    }
    let [ability] = payment.replicate_available.as_slice() else {
        return None;
    };
    let [TriggerCapture::SquadPayments(SquadCost::ExileGraveyard(cost))] = pack
        .catalog()
        .ability(*ability)?
        .trigger
        .as_ref()?
        .captures
        .as_slice()
    else {
        return None;
    };
    let available = view
        .zones
        .iter()
        .find(|zone| {
            zone.owner == Some(actor) && zone.kind == vizier_magic::state::ZoneKind::Graveyard
        })
        .map_or(0, |zone| zone.cards.len());
    (usize::from(*cost) * usize::from(count) > available).then_some(false)
}

fn pay_squad_exile(scenario: &mut Scenario, actor: PlayerId, count: usize) -> Result<()> {
    let selection = scenario
        .clients
        .read(&scenario.engine, actor, |recipient| {
            let view = recipient.view();
            let payment = view.payment.as_ref().ok_or_else(|| {
                ComplianceError::unsupported("squad election did not reach payment")
            })?;
            let Some(graveyard) = view.zones.iter().find(|zone| {
                zone.kind == vizier_magic::state::ZoneKind::Graveyard
                    && zone.owner == Some(payment.subject)
            }) else {
                return Err(ComplianceError::invalid("squad has no cards to exile"));
            };
            let eligible = graveyard
                .cards
                .iter()
                .rev()
                .filter_map(|card| {
                    payment
                        .sacrifices
                        .iter()
                        .find(|offer| offer.object == card.handle && offer.label == "Exile")
                        .map(|offer| (card, offer.id))
                })
                .collect::<Vec<_>>();
            if eligible.len() < count {
                return Err(ComplianceError::invalid(
                    "too few offered cards to pay squad",
                ));
            }
            if eligible.len() > count
                && !eligible
                    .windows(2)
                    .all(|pair| pair[0].0.definition == pair[1].0.definition)
            {
                return Err(ComplianceError::unsupported(
                    "implicit squad exile needs an unambiguous choice of graveyard cards",
                ));
            }
            let objects = eligible
                .into_iter()
                .take(count)
                .map(|(card, offer)| (card.handle, offer))
                .collect::<Vec<_>>();
            let Some(Plan::Scripted(selection)) =
                exact_plan(recipient, scenario.engine.card_pack(), view, &[], &objects)?
            else {
                return Err(ComplianceError::unsupported(
                    "squad requires additional explicit mana or other payment choices",
                ));
            };
            Ok(selection)
        })??;
    let outcome = scenario
        .clients
        .answer_payment_offer(&mut scenario.engine, actor, selection)?;
    choices::post_action(outcome)
}

fn pay_delve(
    scenario: &mut Scenario,
    authority: PlayerId,
    count: usize,
    steps: &[ScriptStep],
) -> Result<usize> {
    let (selection, consumed) =
        scenario
            .clients
            .read(&scenario.engine, authority, |recipient| {
                let view = recipient.view();
                let payment = view
                    .payment
                    .as_ref()
                    .ok_or_else(|| ComplianceError::unsupported("delve did not reach payment"))?;
                let graveyard = view
                    .zones
                    .iter()
                    .find(|zone| {
                        zone.kind == vizier_magic::state::ZoneKind::Graveyard
                            && zone.owner == Some(payment.subject)
                    })
                    .ok_or_else(|| ComplianceError::fault("payer has no visible graveyard"))?;
                let sources = graveyard
                    .cards
                    .iter()
                    .rev()
                    .filter_map(|card| {
                        let offer = payment
                            .sources
                            .iter()
                            .find(|offer| offer.source == Some(card.handle) && offer.is_delve())?;
                        Some(ManaSource::ordinary(
                            card.handle,
                            offer.ability_ordinal,
                            offer.mana_kind,
                            offer.id,
                        ))
                    })
                    .take(count)
                    .collect::<Vec<_>>();
                let pack = scenario.engine.card_pack();
                if sources.len() == count
                    && let Some(Plan::Scripted(selection)) =
                        exact_plan(recipient, pack, view, &sources, &[])?
                {
                    return Ok((selection, 0));
                }
                plan_delve_mana_window(recipient, pack, payment, &sources, count, steps)
            })??;
    let outcome =
        scenario
            .clients
            .answer_payment_offer(&mut scenario.engine, authority, selection)?;
    choices::post_action(outcome)?;
    Ok(consumed)
}

fn plan_delve_mana_window(
    recipient: &vizier_magic::PlayerView,
    pack: &vizier_magic::CardPack,
    payment: &VisibleManaPaymentDecision,
    graveyard: &[ManaSource],
    count: usize,
    steps: &[ScriptStep],
) -> Result<(SimulationPaymentSelection, usize)> {
    let mut mana = Vec::new();
    for (index, step) in steps.iter().enumerate() {
        let ScriptStep::Action(step) = step else {
            break;
        };
        if step.verb != ScriptVerb::Activate || step.bot as u32 != payment.subject.0 {
            break;
        }
        let Some(source) = named_mana_source(recipient, pack, payment, step, &mana) else {
            break;
        };
        mana.push(source);
        let sources = mana.iter().chain(graveyard).cloned().collect::<Vec<_>>();
        let ids = sources.iter().map(|source| source.id).collect::<Vec<_>>();
        let Some(selection) = quote_scripted_payment_with_mana_choices(
            recipient,
            pack,
            recipient.view(),
            &ids,
            &Default::default(),
            &counter_payments(&sources),
        )?
        else {
            continue;
        };
        let mut selected = selection.sources.clone();
        if selected.iter().filter(|source| source.is_delve()).count() != count {
            continue;
        }
        selected.retain(|source| {
            !source.is_delve()
                || !mana
                    .iter()
                    .any(|activation| activation.permanent() == Some(source.source.0))
        });
        let expected = SimulationPaymentSelection {
            floating: selection.floating.clone(),
            ..scripted_sources(&sources)
        };
        if (SimulationPaymentSelection {
            sources: selected,
            ..selection.clone()
        }) == expected
        {
            return Ok((selection, index + 1));
        }
    }
    Err(ComplianceError::unsupported(
        "the selected delve cards and scripted mana do not cover the cast",
    ))
}

fn tap_for_activation(scenario: &mut Scenario, actor: PlayerId, name: &str) -> Result<()> {
    let selection = scenario
        .clients
        .read(&scenario.engine, actor, |recipient| {
            let payment = recipient
                .view()
                .payment
                .as_ref()
                .filter(|payment| payment.authority == actor)
                .ok_or_else(|| {
                    ComplianceError::unsupported("tap cost did not reach a payment decision")
                })?;
            let graph = recipient.recipient().graph();
            if !graph.pending_payment.as_ref().is_some_and(|pending| {
                matches!(
                    pending.subject,
                    SemanticPendingSubject::ActivatedAbility { .. }
                )
            }) || payment.remaining.iter().any(|part| part.amount != 0)
            {
                return Err(ComplianceError::unsupported(
                    "named tap is not a standalone activation cost",
                ));
            }
            let candidates = payment
                .sacrifices
                .iter()
                .filter(|offer| offer.label == "Tap")
                .map(|offer| VisibleTarget::Handle(offer.object))
                .collect::<Vec<_>>();
            let Some(VisibleTarget::Handle(object)) = crate::select_target(
                recipient,
                scenario.engine.card_pack(),
                Some(name),
                &candidates,
            )?
            else {
                return Err(ComplianceError::invalid(format!(
                    "tap cost {name:?} is not offered"
                )));
            };
            Ok(SimulationPaymentSelection {
                sacrifices: vec![AnalysisHandle(object)],
                ..Default::default()
            })
        })??;
    let outcome = scenario
        .clients
        .answer_payment_offer(&mut scenario.engine, actor, selection)?;
    choices::post_action(outcome)
}

fn offspring_election(scenario: &mut Scenario, actor: PlayerId, count: u16) -> Result<bool> {
    let decision = scenario.read(actor, |view| {
        view.mode
            .as_ref()
            .filter(|mode| mode.prompt == "Choose offspring")
            .cloned()
    })?;
    let Some(decision) = decision else {
        return Ok(false);
    };
    if count > 1 {
        return Err(ComplianceError::invalid("offspring can only be paid once"));
    }
    let label = if count == 1 {
        "Pay offspring cost"
    } else {
        "Cast without offspring"
    };
    let mode = decision
        .modes
        .iter()
        .find(|id| decision.labels.get(&id.0).is_some_and(|name| name == label))
        .ok_or_else(|| {
            ComplianceError::invalid(format!("casting option {label:?} is not offered"))
        })?;
    let outcome = scenario.clients.answer(
        &mut scenario.engine,
        actor,
        decision.subject,
        MagicCommand::ChooseModes {
            decision_id: decision.id,
            decision_revision: decision.revision,
            modes: vec![*mode],
        },
    )?;
    choices::post_action(outcome)?;
    Ok(true)
}
