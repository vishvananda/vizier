//! Select and apply the current payment plan.
use super::{
    ActionStep, Activation, AnnouncedCostBranch, ComplianceError, MagicCommand, MagicOutcome,
    ManaKind, ManaPaymentChoice, ManaSource, PaymentOutcomeScope, PaymentPlanningLimits, Plan,
    PlayerId, RecipientPaymentFactsSource, Result, Scenario, ScriptStep, ScriptVerb,
    SemanticPendingSubject, SimulationPaymentSelection, VisibleManaPaymentDecision, ZoneKind,
    announced_cost_branch, announced_cost_objects, announced_election, card_handles, choices,
    commit_resolution_mana, conspire_offer, controlled_retry, dependent_source_plan,
    destruction_payment, exact_plan, implicitly_closes_mana_window, is_announcement,
    is_payment_tap, is_resolution, life_subject, mana_subject, named_mana_source,
    observes_resolution_payment, pay_destruction_costs, pick, plan_assist, plan_assist_window,
    prepare_recipient_payment_prefix, quote_announcement_cost, quote_draft,
    quote_recipient_phyrexian_payment, repeated_count, resolution_mana_variants,
    resolution_variant_step, resumes_announcement_payment, sacrifice_offers, scripted_sources,
    squad_exile_refusal, staged_cost_objects, staged_resolution_payment,
    supports_ordered_resolution_mana_payment, tap_observer, tap_options,
    verify_cost_object_refusal,
};

pub(crate) fn finish_for(
    scenario: &mut Scenario,
    actor: PlayerId,
    steps: &[ScriptStep],
    named_sacrifices: &[&str],
    named_taps: Option<&str>,
) -> Result<Option<usize>> {
    let plan = scenario
        .clients
        .read(&scenario.engine, actor, |recipient| {
            let view = recipient.view();
            let pack = scenario.engine.card_pack();
            let Some(payment) = view
                .payment
                .as_ref()
                .filter(|payment| payment.authority == actor)
            else {
                return Ok(None);
            };
            let pending = recipient.recipient().graph().pending_payment.as_ref();
            let subject = pending.map(|pending| pending.subject);
            let resolution = is_resolution(subject);
            if resolution && observes_resolution_payment(steps, payment.subject) {
                return Ok(None);
            }
            if resolution
                && matches!(steps.first(), Some(ScriptStep::Action(activate))
                    if resolution_variant_step(steps.get(1..).unwrap_or_default(), activate).is_some()
                        && resolution_mana_variants(recipient, pack, activate).is_some())
            {
                return Ok(None);
            }
            let combat = pending.is_some_and(|pending| pending.combat_declaration.is_some());
            let announcement =
                named_sacrifices.is_empty() && named_taps.is_none() && is_announcement(subject);
            let alternative = if announcement {
                announced_cost_branch(recipient, pack, payment, steps)?
            } else {
                None
            };
            if !payment.assist_players.is_empty()
                && matches!(steps.first(), Some(ScriptStep::Action(ActionStep { verb: ScriptVerb::Accept, .. }) | ScriptStep::Check { .. }))
            {
                return Ok(None);
            }
            if let Some(pending) = pending
                && let Some((caster, helper, None)) = &pending.assist
            {
                if let Some(windows) = &pending.assist_mana_windows {
                    let next = if windows.assistant.is_none() && actor == *helper {
                        if let Some(plan) = plan_assist(recipient, pack, payment, *caster, steps)? {
                            return Ok(Some((payment.clone(), Plan::Contribute(plan), 0)));
                        }
                        *caster
                    } else if windows.caster.is_none() && actor == *caster {
                        *helper
                    } else {
                        return Ok(None);
                    };
                    return Ok(plan_assist_window(recipient, pack, payment, next, steps)
                        .map(|(selection, consumed)| (payment.clone(), Plan::FinishAssistWindow(selection), consumed)));
                }
                if *helper == actor {
                    return plan_assist(recipient, pack, payment, *caster, steps)
                        .map(|plan| plan.map(|plan| (payment.clone(), Plan::Contribute(plan), 0)));
                }
            }
            let draft = scenario
                .payment_draft
                .as_ref()
                .filter(|draft| draft.belongs_to(payment));
            let combat_check = |step: Option<&ScriptStep>| {
                matches!(step, Some(ScriptStep::Check { expectation, .. })
                    if combat && (crate::combat::supports_cost_fact(&expectation.key)
                        || crate::client::observes_block_payment(expectation, payment.authority)))
            };
            let mana_check = |step: Option<&ScriptStep>| {
                matches!(step, Some(ScriptStep::Check { expectation, .. })
                    if (combat || announcement) && mana_subject(&expectation.key) == Some(payment.subject))
            };
            let tap_check = |step: Option<&ScriptStep>| {
                matches!(step, Some(ScriptStep::Check { expectation, .. })
                    if announcement && scenario.mana_undo.is_some()
                        && tap_observer(&expectation.key) == Some(payment.subject))
            };
            let life_check = |step: Option<&ScriptStep>| {
                matches!(step, Some(ScriptStep::Check { expectation, .. })
                    if announcement && life_subject(&expectation.key) == Some(payment.subject))
            };
            let undo = |step: Option<&ScriptStep>| {
                matches!(step, Some(ScriptStep::Action(step))
                    if step.verb == ScriptVerb::Undo && step.bot as u32 == payment.subject.0)
            };
            let staged_check = |step| mana_check(step) || tap_check(step) || life_check(step);
            let checkpoint = |step| combat_check(step) || staged_check(step);
            if combat_check(steps.first())
                || draft.is_some() && (staged_check(steps.first()) || undo(steps.first())) {
                return Ok(None);
            }
            // A check before the first mana activation may observe the pending
            // announcement. Keep it pending only when floating mana cannot pay
            // it and the payer explicitly resumes the payment after the checks.
            if announcement
                && draft.is_none()
                && matches!(steps.first(), Some(ScriptStep::Check { .. }))
                && steps.iter()
                    .find(|step| !matches!(step, ScriptStep::Check { .. }))
                    .is_some_and(|step| resumes_announcement_payment(Some(step), payment.subject))
                && quote_announcement_cost(recipient, pack, payment, std::iter::empty())
                    .is_ok_and(|payable| !payable)
            {
                return Ok(None);
            }
            if matches!(steps.first(), Some(ScriptStep::Action(step))
                if announced_election(recipient, pack, payment, step).is_some())
                || matches!(steps.first(), Some(ScriptStep::Refused { action, .. })
                    if squad_exile_refusal(recipient, pack, action).is_some()
                        || action.raw_arguments.trim().eq_ignore_ascii_case("Conspire:")
                            && conspire_offer(pack, payment, action).is_some())
            {
                return Ok(None);
            }
            if matches!(steps.first(), Some(ScriptStep::Check { expectation, .. })
                if crate::facts::pending_prototype(recipient, pack, &expectation.key).is_some())
            {
                return Ok(None);
            }
            let forced_casualty = match payment.sacrifices.as_slice() {
                [offer]
                    if named_sacrifices.is_empty()
                        && pending.is_some_and(|pending| {
                            pending
                                .announcement
                                .choices
                                .as_ref()
                                .is_some_and(|choices| choices.casualty_paid.is_paid())
                        }) =>
                {
                    Some((offer.object, offer.id))
                }
                _ => None,
            };
            if named_sacrifices.is_empty()
                && named_taps.is_none()
                && !payment.sacrifices.is_empty()
                && matches!(steps.first(), Some(ScriptStep::Refused { action, .. })
                    if action.bot as u32 == payment.subject.0
                        && action.verb == ScriptVerb::Choose)
            {
                return Ok(None);
            }
            if announcement
                && payment.subject != payment.authority
                && matches!(steps.first(), Some(ScriptStep::Refused { action, .. })
                    if action.bot as u32 == payment.subject.0
                        && action.verb == ScriptVerb::Activate
                        && action.zone == Some(ZoneKind::Battlefield))
            {
                // This refusal belongs to the delegated caster's mana window.
                // Leave the actual payment open for the refuser and named sources.
                return Ok(None);
            }
            if named_sacrifices.is_empty()
                && named_taps.is_none()
                && matches!(steps.first(), Some(ScriptStep::Refused { action, .. })
                    if action.bot as u32 == payment.subject.0 && action.verb == ScriptVerb::PayCost
                        && (resolution || action.named("X").is_some()
                            || is_announcement(subject)
                                && resumes_announcement_payment(steps.get(1), payment.subject)))
            {
                return Ok(None);
            }
            if named_sacrifices.is_empty()
                && named_taps.is_none()
                && let Some(ScriptStep::Action(step)) = steps.first()
                && step.bot as u32 == payment.subject.0
                && (step.verb == ScriptVerb::Cancel
                    || step.verb == ScriptVerb::PayCost
                        && (resolution
                            || combat
                            || step.named("X").is_some()
                            || step.named("Convoke").is_some())
                    || step.verb == ScriptVerb::Choose && !payment.sacrifices.is_empty()
                    || matches!(step.verb, ScriptVerb::Accept | ScriptVerb::Decline) && resolution)
            {
                return Ok(None);
            }
            if announcement
                && draft.is_none()
                && pending.is_some_and(|pending| pending.mana_ability.is_some())
                && matches!(steps.first(), Some(ScriptStep::Action(step))
                    if step.bot as u32 == payment.subject.0 && step.verb == ScriptVerb::Activate)
                && let Some(plan) = exact_plan(recipient, pack, view, &[], &[])?
            {
                // A funded mana activation settles before the script's next
                // activation. Only an unpaid cost needs subsequent sources.
                return Ok(Some((payment.clone(), plan, 0)));
            }
            let mut picked = draft.map_or_else(Vec::new, |draft| draft.sources.clone());
            let mut consumed = alternative.as_ref().map_or(0, |(_, consumed)| *consumed);
            let mut alternative_objects = match alternative {
                Some((AnnouncedCostBranch::Objects(label), _)) => {
                    if let Some((objects, selected)) =
                        announced_cost_objects(recipient, pack, payment, &steps[consumed..], label)?
                    {
                        consumed += selected;
                        Some(objects)
                    } else {
                        None
                    }
                }
                Some((AnnouncedCostBranch::Mana, _)) => Some(Vec::new()),
                None => None,
            };
            let mut refusals = Vec::new();
            if !named_sacrifices.is_empty() && !payment.sacrifices.is_empty() {
                for step in steps {
                    let ScriptStep::Refused { action, .. } = step else {
                        break;
                    };
                    if action.bot as u32 != payment.subject.0 || action.verb != ScriptVerb::Choose {
                        break;
                    }
                    verify_cost_object_refusal(recipient, pack, payment, action)?;
                    consumed += 1;
                }
            }
            let staged_receiver = named_sacrifices.is_empty() && named_taps.is_none() && resolution;
            let ordered_cost = staged_receiver
                && supports_ordered_resolution_mana_payment(pack, recipient.recipient().graph());
            if ordered_cost
                && matches!(steps.first(), Some(ScriptStep::Action(step)) if step.verb == ScriptVerb::Concede)
            {
                return Ok(None);
            }
            if announcement
                && let Some(ScriptStep::Action(activation)) = steps.get(consumed)
                && activation.bot as u32 == payment.subject.0
                && activation.verb == ScriptVerb::Activate
                && activation.zone == Some(ZoneKind::Battlefield)
                && activation.named("Sacrifice").is_some()
                && let Some(name) = activation.card.as_deref()
            {
                let handles = card_handles(recipient, pack, payment.subject, ZoneKind::Battlefield, name);
                let sources = activation.copy.map_or(handles.as_slice(), |copy| {
                    pick(&handles, Some(copy)).map_or(&[][..], std::slice::from_ref)
                });
                if !sources.is_empty() && !payment.sources.iter().any(|offer| {
                    offer.source.is_some_and(|source| sources.contains(&source))
                        && offer.effect_handle.is_none() && !is_payment_tap(offer)
                }) {
                    return Err(ComplianceError::invalid(format!(
                        "Vizier's spell payment has no mana activation offer for {name} with the scripted sacrifice",
                    )));
                }
            }
            for step in &steps[consumed..] {
                let step = match step {
                    ScriptStep::Refused { action, .. }
                        if staged_receiver
                            && !ordered_cost
                            && action.bot as u32 == payment.subject.0
                            && action.verb == ScriptVerb::PayCost
                            && (action.arguments.is_empty()
                                || action.arguments.len() == 1 && action.named("X").is_some()) =>
                    {
                        refusals.push((picked.len(), action));
                        consumed += 1;
                        continue;
                    }
                    ScriptStep::Refused { action, .. }
                        if announcement
                            && !picked.is_empty()
                            && action.bot as u32 == payment.subject.0
                            && action.verb == ScriptVerb::PayCost
                            && action.arguments.is_empty() =>
                    {
                        let ids = picked.iter().map(|source: &ManaSource| source.id);
                        if quote_announcement_cost(recipient, pack, payment, ids)? {
                            return Err(ComplianceError::invalid(format!(
                                "payment was offered: {}",
                                action.text
                            )));
                        }
                        consumed += 1;
                        continue;
                    }
                    ScriptStep::Action(step) => step,
                    _ => break,
                };
                if step.bot as u32 != payment.subject.0
                    || step.verb != ScriptVerb::Activate
                    || step.arguments.iter().any(|argument| {
                        !matches!(
                            argument.key.as_deref(),
                            Some("Color" | "Ability" | "X" | "Sacrifice")
                        )
                    })
                {
                    break;
                }
                if step.zone.is_none() && step.arguments.is_empty() {
                    let name = step.card.as_deref().unwrap_or_default();
                    let mut offers = payment.sources.iter().filter_map(|offer| {
                        let effect = offer.effect_handle?;
                        crate::objects::effect_source_name(recipient, pack, effect)
                            .is_some_and(|source| source.eq_ignore_ascii_case(name))
                            .then_some(ManaSource {
                                id: offer.id,
                                activation: Activation::Effect(effect),
                            })
                    });
                    let Some(source) = offers.next() else { break };
                    if offers.next().is_some() {
                        return Err(ComplianceError::unsupported(
                            "several mana effects share the scripted source",
                        ));
                    }
                    picked.push(source);
                    consumed += 1;
                    continue;
                }
                let Some(source) = named_mana_source(recipient, pack, payment, step, &picked)
                else { break };
                picked.push(source);
                consumed += 1;
            }
            if announcement
                && actor == payment.subject
                && draft.is_none()
                && alternative.is_none()
                && payment.sacrifices.is_empty()
                && pending.is_some_and(|pending| pending.assist.is_none())
                && !scenario.life_election.as_ref().is_some_and(|election| election.matches(payment))
                && picked.len() == consumed
                && picked.len() > 1
                && implicitly_closes_mana_window(&steps[consumed..], payment.subject)
            {
                // Cantrip closes a funded mana window before taking the next
                // activation. Keep the remaining activations at priority.
                for count in 1..picked.len() {
                    if let Ok(Some(plan)) = exact_plan(recipient, pack, view, &picked[..count], &[]) {
                        return Ok(Some((payment.clone(), plan, count)));
                    }
                }
            }
            if staged_receiver && !picked.is_empty() && refusals.is_empty()
                && let Some(ScriptStep::Action(completion)) = steps.get(consumed)
                && completion.bot as u32 == payment.subject.0
                && let Some(times) = repeated_count(completion)
                && let Some(spell) = destruction_payment(recipient, times)?
            {
                let plan = Plan::Repeat { spell, times, first: scripted_sources(&picked) };
                return Ok(Some((payment.clone(), plan, consumed + 1)));
            }
            let standalone = if staged_receiver
                && payment.allow_standalone_mana_activation
                && draft.is_none()
                && matches!(steps.first(), Some(ScriptStep::Action(step)) if step.verb == ScriptVerb::Activate)
                && let Some(ManaSource { activation: Activation::Permanent(source), .. }) = picked.first()
            {
                Some(source.clone())
            } else {
                None
            };
            if staged_receiver
                && !ordered_cost
                && !picked.is_empty()
                && let Some(ScriptStep::Action(step)) = steps.get(consumed)
                && step.bot as u32 == payment.subject.0
                && step.verb == ScriptVerb::PayCost
                && (step.arguments.is_empty()
                    || step.arguments.len() == 1 && step.named("Spend").is_some())
            {
                match staged_resolution_payment(recipient, pack, &picked, &refusals, step) {
                    Ok(plan) => return Ok(Some((payment.clone(), plan, consumed + 1))),
                    Err(error) if standalone.is_some()
                        && error.kind() == vizier_compliance::ComplianceErrorKind::Unsupported => {}
                    Err(error) => return Err(error),
                }
            }
            if let Some(source) = standalone {
                return Ok(Some((payment.clone(), Plan::ActivateResolutionMana(source), 1)));
            }
            if !refusals.is_empty() {
                return Err(ComplianceError::unsupported(
                    "staged payment needs an uninterrupted completion",
                ));
            }
            let staged_objects =
                if announcement && alternative.is_none() && !picked.is_empty() && !payment.sacrifices.is_empty() {
                    let scripts = &steps[consumed..];
                    if let Some((objects, count)) =
                        staged_cost_objects(recipient, pack, payment, scripts)?
                    {
                        consumed += count;
                        Some(objects)
                    } else {
                        None
                    }
                } else {
                    None
                };
            if let Some(election) = scenario.life_election.as_ref().filter(|election| election.matches(payment)) {
                let ids = picked.iter().map(|source| source.id).collect::<Vec<_>>();
                if named_sacrifices.is_empty() && named_taps.is_none()
                    && life_payment_lost_to_source(recipient, pack, payment, &picked, election.life)?
                {
                    return Ok(Some((payment.clone(), Plan::AbortUnpayableLife, consumed)));
                }
                let Some(selection) = quote_recipient_phyrexian_payment(
                    pack,
                    &recipient.recipient().search_request(&RecipientPaymentFactsSource, &[], 1, [0; 32]),
                    view,
                    &ids,
                    election.life,
                    PaymentPlanningLimits {
                        outcome_scope: PaymentOutcomeScope::CostBoundary,
                        work_per_transition: 4096,
                        ..Default::default()
                    },
                ).map_err(|error| ComplianceError::unsupported(format!("Phyrexian payment quote: {error:?}")))? else {
                    return Err(ComplianceError::unsupported("no recipient quote for the elected life payment"));
                };
                let expected = SimulationPaymentSelection {
                    floating: selection.floating.clone(),
                    phyrexian_life: election.life,
                    ..scripted_sources(&picked)
                };
                if selection != expected || !named_sacrifices.is_empty() || named_taps.is_some() {
                    return Err(ComplianceError::unsupported(
                        "Phyrexian payment needs a different cost or additional mana sources",
                    ));
                }
                return Ok(Some((payment.clone(), Plan::Scripted(selection), consumed)));
            }
            if picked.is_empty()
                && named_sacrifices.is_empty()
                && named_taps.is_none()
                && forced_casualty.is_none()
                && alternative.is_none()
            {
                if announcement
                    && !matches!(steps.first(), Some(ScriptStep::Action(step) | ScriptStep::Refused { action: step, .. })
                        if matches!(step.verb, ScriptVerb::Choose | ScriptVerb::Cancel))
                {
                    let forced = match payment.sacrifices.as_slice() {
                        [] => None,
                        [only] => Some(vec![(only.object, only.id)]),
                        _ => forced_crew(recipient, pack, payment),
                    };
                    if let Some(forced) = forced
                        && let Some(plan) = exact_plan(recipient, pack, view, &[], &forced)?
                    {
                        // A mandatory object selection can have only one legal
                        // answer even when no mana activations are required.
                        return Ok(Some((payment.clone(), plan, 0)));
                    }
                    if let Some(plan) = default_sacrifice_payment(recipient, pack, payment)? {
                        return Ok(Some((payment.clone(), plan, 0)));
                    }
                }
                // Cantrip declines an unanswered optional resolution cost.
                // Checkpoints and handovers can see it before that default.
                let plan = if staged_receiver && payment.cancelable {
                    if matches!(
                        steps.first(),
                        Some(ScriptStep::Check { .. } | ScriptStep::Handover(_))
                    ) {
                        return Ok(None);
                    }
                    Plan::Decline
                } else if let Some(plan) = exact_floating_announcement(recipient, payment, subject) {
                    plan
                } else {
                    Plan::Floating
                };
                return Ok(Some((payment.clone(), plan, 0)));
            }
            if announcement
                && named_taps.is_none()
                && named_sacrifices.is_empty()
                && staged_objects.is_none()
                && alternative.is_none()
                && !picked.is_empty()
                && let Some(ScriptStep::Action(next)) = steps.get(consumed)
                && let Some(plan) = dependent_source_plan(recipient, pack, payment, &picked, next)?
            {
                return Ok(Some((payment.clone(), plan, consumed + 1)));
            }
            let taps = match named_taps {
                Some(names) => tap_options(recipient, pack, payment, names, &picked)?,
                None => Vec::new(),
            };
            let has_alternative = alternative.is_some();
            if let Some((AnnouncedCostBranch::Objects(label), _)) = alternative
                && alternative_objects.is_none()
            {
                if let Some((objects, selected)) =
                    announced_cost_objects(recipient, pack, payment, &steps[consumed..], label)?
                {
                    consumed += selected;
                    alternative_objects = Some(objects);
                } else {
                    let [offer] = payment.sacrifices.as_slice() else {
                        return Err(ComplianceError::unsupported(
                            "the elected cost needs a scripted object choice",
                        ));
                    };
                    if offer.label != label {
                        return Err(ComplianceError::invalid("the elected object cost is unavailable"));
                    }
                    alternative_objects = Some(vec![(offer.object, offer.id)]);
                }
            }
            let sacrifices = if let Some(objects) = alternative_objects {
                objects
            } else if let Some(objects) = staged_objects {
                objects
            } else if let Some(sacrifice) = forced_casualty {
                vec![sacrifice]
            } else {
                sacrifice_offers(recipient, pack, payment, named_sacrifices)?
            };
            let mut configurations = vec![picked.clone()];
            for options in taps {
                configurations = configurations
                    .into_iter()
                    .flat_map(|sources| {
                        options.iter().map(move |choice| {
                            let mut sources = sources.clone();
                            sources.push(choice.clone());
                            sources
                        })
                    })
                    .take(129)
                    .collect();
                if configurations.len() > 128 {
                    return Err(ComplianceError::unsupported(
                        "scripted tap colors exceed the payment search bound",
                    ));
                }
            }
            for sources in configurations {
                if let Some(plan) = exact_plan(recipient, pack, view, &sources, &sacrifices)? {
                    return Ok(Some((payment.clone(), plan, consumed)));
                }
                if !has_alternative
                    && sacrifices.is_empty()
                    && named_sacrifices.is_empty()
                    && announcement
                    && let [only] = payment.sacrifices.as_slice()
                    && !matches!(steps.get(consumed), Some(ScriptStep::Action(step) | ScriptStep::Refused { action: step, .. })
                        if matches!(step.verb, ScriptVerb::Choose | ScriptVerb::Cancel))
                    && let Some(plan) = exact_plan(
                        recipient, pack, view, &sources, &[(only.object, only.id)],
                    )?
                {
                    // Cantrip defaults an unanswered, mandatory cost choice
                    // to its single legal object. Confirm this exact payment.
                    return Ok(Some((payment.clone(), plan, consumed)));
                }
            }
            if announcement
                && !picked.is_empty()
                && let Some(previous) = &scenario.failed_controlled_payment
                && controlled_retry::repeated(
                    previous, recipient, payment, &picked, steps.get(consumed),
                )
            {
                quote_draft(recipient, pack, payment, picked)?;
                return Ok(Some((payment.clone(), Plan::RetryControlled, consumed)));
            }
            if named_sacrifices.is_empty()
                && named_taps.is_none()
                && !picked.is_empty()
                && (checkpoint(steps.get(consumed))
                    || announcement && undo(steps.get(consumed))
                    || (combat || announcement)
                        && matches!(steps.get(consumed), Some(ScriptStep::Action(step))
                            if step.verb == ScriptVerb::Cancel && step.bot as u32 == payment.subject.0)
                    || announcement && !payment.sacrifices.is_empty()
                        && matches!(steps.get(consumed), Some(ScriptStep::Refused { action, .. })
                            if action.verb == ScriptVerb::Choose && action.bot as u32 == payment.subject.0))
            {
                if payment.sources.iter().any(|offer| {
                    !offer.restriction.is_empty() && picked.iter().any(|source| source.id == offer.id)
                }) || recipient.recipient().graph().players.iter().any(|player| {
                    player.id == payment.subject
                        && (player.unlimited_mana || player.mana.iter().any(|mana| {
                            !mana.restrictions.is_empty() || mana.expires != vizier_magic::state::ManaExpiry::Step
                        }))
                }) {
                    return Err(ComplianceError::unsupported("staged mana has restrictions or a distinct expiration"));
                }
                let draft = quote_draft(recipient, pack, payment, picked)?;
                return Ok(Some((payment.clone(), Plan::Stage(draft), consumed)));
            }
            Err(ComplianceError::unsupported(
                "scripted payment needs more than its named sources",
            ))
        })??;
    let Some((payment, plan, consumed)) = plan else {
        return Ok(None);
    };
    let outcome = match plan {
        Plan::FinishAssistWindow(selection) => {
            let outcome =
                scenario
                    .clients
                    .answer_payment_offer(&mut scenario.engine, actor, selection)?;
            choices::post_action(outcome)?;
            // The next player's actual prompt can take its own consecutive
            // authored sources. Keep checks at the new decision boundary.
            let remaining = &steps[consumed..];
            if matches!(remaining.first(), Some(ScriptStep::Action(step)) if step.verb == ScriptVerb::Activate)
            {
                for &viewer in scenario.seats {
                    if viewer != actor
                        && let Some(extra) = finish_for(scenario, viewer, remaining, &[], None)?
                    {
                        return Ok(Some(consumed + extra));
                    }
                }
            }
            return Ok(Some(consumed));
        }
        Plan::Contribute(plan) => {
            let outcome = scenario.clients.answer_payment_offer(
                &mut scenario.engine,
                actor,
                plan.selection,
            )?;
            choices::post_action(outcome)?;
            let mut caster_steps = steps[plan.caster_start..plan.answer].to_vec();
            caster_steps.extend_from_slice(&steps[plan.answer + 1..]);
            let used = finish_for(scenario, plan.caster, &caster_steps, &[], None)?;
            if used != Some(plan.answer - plan.caster_start) {
                return Err(ComplianceError::unsupported(
                    "the caster did not complete their side of the shared payment",
                ));
            }
            return Ok(Some(plan.answer + 1));
        }
        Plan::Repeat {
            spell,
            times,
            first,
        } => {
            pay_destruction_costs(scenario, actor, spell, payment.subject, times, first)?;
            return Ok(Some(consumed));
        }
        Plan::Stage(draft) => {
            scenario.payment_draft = Some(draft);
            return Ok(Some(consumed));
        }
        Plan::ActivateResolutionMana(source) => {
            commit_resolution_mana(scenario, actor, &payment, &source)?
        }
        Plan::RetryControlled => controlled_retry::restart(scenario, actor, &payment)?,
        Plan::AbortUnpayableLife => {
            let outcome = scenario.clients.answer(
                &mut scenario.engine,
                actor,
                payment.subject,
                MagicCommand::ChoosePayment {
                    decision_id: payment.id,
                    decision_revision: payment.revision,
                    choice: ManaPaymentChoice::Cancel,
                },
            )?;
            if !matches!(outcome, MagicOutcome::DecisionAborted) {
                return Err(ComplianceError::fault(
                    "the unpayable cast was not taken back",
                ));
            }
            scenario.payment_draft = None;
            scenario.life_election = None;
            return Ok(Some(consumed));
        }
        Plan::Scripted(selection) => {
            scenario
                .clients
                .answer_payment_offer(&mut scenario.engine, actor, selection)?
        }
        plan @ (Plan::Floating | Plan::Decline) => scenario.clients.answer(
            &mut scenario.engine,
            actor,
            payment.subject,
            MagicCommand::ChoosePayment {
                decision_id: payment.id,
                decision_revision: payment.revision,
                choice: if matches!(plan, Plan::Decline) {
                    ManaPaymentChoice::Cancel
                } else {
                    ManaPaymentChoice::auto_pay()
                },
            },
        )?,
    };
    choices::post_action(outcome)?;
    scenario.payment_draft = None;
    scenario.life_election = None;
    Ok(Some(consumed))
}

fn default_sacrifice_payment(
    recipient: &vizier_magic::PlayerView,
    pack: &vizier_magic::CardPack,
    payment: &VisibleManaPaymentDecision,
) -> Result<Option<Plan>> {
    if payment.sacrifices.len() < 2
        || payment
            .sacrifices
            .iter()
            .any(|offer| offer.label != "Sacrifice")
    {
        return Ok(None);
    }
    let view = recipient.view();
    if let Some(plan) = exact_plan(recipient, pack, view, &[], &[])? {
        return Ok(Some(plan));
    }
    // Cantrip defaults an unanswered sacrifice to the first offered cards
    // that pay the cost. Exact quotes keep additional mana sources out of
    // this default and reject a prefix that cannot satisfy the whole cost.
    let mut selected = Vec::new();
    for offer in payment.sacrifices.iter().take(32) {
        selected.push((offer.object, offer.id));
        if let Some(plan) = exact_plan(recipient, pack, view, &[], &selected)? {
            return Ok(Some(plan));
        }
    }
    Ok(None)
}

fn forced_crew(
    recipient: &vizier_magic::PlayerView,
    pack: &vizier_magic::CardPack,
    payment: &VisibleManaPaymentDecision,
) -> Option<Vec<(u64, u64)>> {
    use vizier_content_magic::AdditionalCostDefinition;
    use vizier_magic::VisiblePermanentDefinition;

    let pending = recipient.recipient().graph().pending_payment.as_ref()?;
    let SemanticPendingSubject::ActivatedAbility {
        source,
        ability_ordinal,
    } = pending.subject
    else {
        return None;
    };
    let view = recipient.view();
    let source = view.battlefield.iter().find(|row| row.handle == source.0)?;
    let VisiblePermanentDefinition::Card(card) = source.definition else {
        return None;
    };
    let ability = pack
        .abilities(card)
        .into_iter()
        .find(|ability| ability.ordinal == ability_ordinal)?;
    let [AdditionalCostDefinition::TapCreaturesTotalPower { minimum_power, .. }] =
        ability.additional_costs.as_slice()
    else {
        return None;
    };
    let minimum = i64::from(*minimum_power);
    let (total, smallest) =
        payment
            .sacrifices
            .iter()
            .try_fold((0_i64, i64::MAX), |(total, smallest), offer| {
                let row = view
                    .battlefield
                    .iter()
                    .find(|row| row.handle == offer.object)?;
                let power = row.power.filter(|power| *power > 0)?;
                Some((total.checked_add(power)?, smallest.min(power)))
            })?;
    // With all positive contributions, omitting the smallest is the most
    // power a proper subset could supply. Let the engine validate the answer.
    (total >= minimum && total.checked_sub(smallest)? < minimum).then(|| {
        payment
            .sacrifices
            .iter()
            .map(|offer| (offer.object, offer.id))
            .collect()
    })
}

fn life_payment_lost_to_source(
    recipient: &vizier_magic::PlayerView,
    pack: &vizier_magic::CardPack,
    payment: &VisibleManaPaymentDecision,
    sources: &[ManaSource],
    life: u32,
) -> Result<bool> {
    use vizier_content_magic::AdditionalCostDefinition;
    use vizier_magic::VisiblePermanentDefinition;

    let [source] = sources else {
        return Ok(false);
    };
    let Activation::Permanent(activation) = &source.activation else {
        return Ok(false);
    };
    let view = recipient.view();
    let graph = recipient.recipient().graph();
    if !payment.cancelable
        || !matches!(
            graph
                .pending_payment
                .as_ref()
                .map(|payment| payment.subject),
            Some(SemanticPendingSubject::Cast(_))
        )
    {
        return Ok(false);
    }
    let Some(payer) = graph
        .players
        .iter()
        .find(|player| player.id == payment.subject)
    else {
        return Ok(false);
    };
    let requested = i64::from(life);
    if payer.life.get() < requested {
        return Ok(false);
    }
    let Some(VisiblePermanentDefinition::Card(card)) = view
        .battlefield
        .iter()
        .find(|row| row.handle == activation.source.0)
        .map(|row| row.definition)
    else {
        return Ok(false);
    };
    let Some(ability) = pack
        .abilities(card)
        .into_iter()
        .find(|ab| ab.ordinal == activation.ordinal)
    else {
        return Ok(false);
    };
    if !ability
        .activation
        .as_ref()
        .is_some_and(|activation| activation.taps_source && activation.is_mana_ability)
        || !matches!(
            ability.additional_costs.as_slice(),
            [AdditionalCostDefinition::PayLife(_)]
        )
    {
        return Ok(false);
    }
    let prefix = prepare_recipient_payment_prefix(
        pack,
        &recipient
            .recipient()
            .search_request(&RecipientPaymentFactsSource, &[], 1, [0; 32]),
        view,
        &[source.id],
        PaymentPlanningLimits {
            outcome_scope: PaymentOutcomeScope::CostBoundary,
            work_per_transition: 4096,
            ..Default::default()
        },
    )
    .map_err(|error| {
        ComplianceError::unsupported(format!("life-paid mana source quote: {error:?}"))
    })?;
    Ok(prefix
        .selected
        .after
        .players
        .iter()
        .any(|after| after.id == payment.subject && after.life < requested))
}

/// Match Cantrip's ordinary floating assignments when a fixed bill leaves mana unused.
fn exact_floating_announcement(
    recipient: &vizier_magic::PlayerView,
    payment: &VisibleManaPaymentDecision,
    subject: Option<SemanticPendingSubject>,
) -> Option<Plan> {
    use vizier_magic::VisibleManaRequirementKind as Kind;

    if !is_announcement(subject)
        || payment.floating.is_empty()
        || !payment.sacrifices.is_empty()
        || payment.alternative_life_cost.is_some()
        || payment
            .floating
            .iter()
            .any(|mana| !mana.restriction.is_empty())
    {
        return None;
    }
    let mut pool = std::collections::BTreeMap::<_, usize>::new();
    for offer in &payment.floating {
        *pool.entry(offer.kind).or_default() += 1;
    }
    let mut total = 0usize;
    let mut generic = 0usize;
    let mut required = std::collections::BTreeMap::<_, usize>::new();
    for requirement in &payment.remaining {
        let amount = usize::try_from(requirement.amount).ok()?;
        total = total.checked_add(amount)?;
        let kind = match requirement.kind {
            Kind::Generic => {
                generic = generic.checked_add(amount)?;
                continue;
            }
            Kind::White => ManaKind::White,
            Kind::Blue => ManaKind::Blue,
            Kind::Black => ManaKind::Black,
            Kind::Red => ManaKind::Red,
            Kind::Green => ManaKind::Green,
            Kind::Colorless => ManaKind::Colorless,
            Kind::Snow
            | Kind::HybridWhiteBlue
            | Kind::HybridWhiteBlack
            | Kind::HybridWhiteRed
            | Kind::HybridWhiteGreen
            | Kind::HybridBlueBlack
            | Kind::HybridBlueRed
            | Kind::HybridBlueGreen
            | Kind::HybridBlackRed
            | Kind::HybridBlackGreen
            | Kind::HybridRedGreen => return None,
        };
        let available = pool.get_mut(&kind)?;
        *available = available.checked_sub(amount)?;
        *required.entry(kind).or_default() += amount;
    }
    let floating = if payment.floating.len() == total {
        payment.floating.iter().map(|offer| offer.unit).collect()
    } else {
        if total == 0
            || payment.floating.len() < total
            || payment.floating.iter().any(|offer| offer.snow)
        {
            return None;
        }
        let graph = recipient.recipient().graph();
        let payer = graph.players.iter().find(|row| row.id == payment.subject)?;
        if payer.mana.iter().any(|unit| {
            !unit.restrictions.is_empty() || !unit.riders.is_empty() || unit.cast_only.is_some()
        }) {
            return None;
        }
        // Cantrip offers colorless first, then unnamed colors, then colors
        // the remaining cost names. Once a named cost is paid, any surplus
        // of that color can pay the generic portion.
        let mut offers = payment.floating.iter().collect::<Vec<_>>();
        offers.sort_by_key(|offer| {
            let named = required.contains_key(&offer.kind);
            match (named, offer.kind) {
                (_, ManaKind::Colorless) => (false, 0),
                (_, ManaKind::White) => (named, 1),
                (_, ManaKind::Blue) => (named, 2),
                (_, ManaKind::Black) => (named, 3),
                (_, ManaKind::Red) => (named, 4),
                (_, ManaKind::Green) => (named, 5),
            }
        });
        let mut floating = Vec::with_capacity(total);
        for offer in offers {
            if let Some(owed) = required.get_mut(&offer.kind).filter(|owed| **owed > 0) {
                *owed -= 1;
            } else if generic > 0 {
                generic -= 1;
            } else {
                continue;
            }
            floating.push(offer.unit);
        }
        floating
    };
    Some(Plan::Scripted(SimulationPaymentSelection {
        floating,
        ..Default::default()
    }))
}
