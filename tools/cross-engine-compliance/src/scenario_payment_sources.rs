//! Bind mana source offers and retain staged payment selections.
use super::{
    ActionStep, Activation, AnalysisHandle, ComplianceError, Draft, MagicCommand, ManaKind,
    ManaSource, PaymentOutcomeScope, PaymentPlanningLimits, Plan, PlayerId,
    RecipientPaymentFactsSource, Result, Scenario, ScriptStep, ScriptVerb, SimulationActionKind,
    SimulationError, SimulationManaActivation, SimulationPaymentSelection,
    VisibleManaPaymentDecision, VisibleTarget, ZoneKind, card_handles, choices,
    commit_resolution_mana, finish_for, mana_kind, mana_output_bundle, pick,
    plan_recipient_payment_with_mana_choices, prepare_recipient_payment_prefix_with_counters,
};

type ManaVariant<'a> = (&'a vizier_magic::VisibleManaSourceOffer, Vec<ManaKind>);

pub(super) fn resolution_mana_variants<'a>(
    recipient: &'a vizier_magic::PlayerView,
    pack: &vizier_magic::CardPack,
    activate: &ActionStep,
) -> Option<Vec<ManaVariant<'a>>> {
    let (payment, offers) =
        payment_source_variants(recipient, pack, activate.card.as_deref()?, activate.copy)?;
    (activate.verb == ScriptVerb::Activate
        && activate.zone == Some(ZoneKind::Battlefield)
        && activate.arguments.is_empty()
        && activate.bot as u32 == payment.subject.0)
        .then_some(offers)
}

fn payment_source_variants<'a>(
    recipient: &'a vizier_magic::PlayerView,
    pack: &vizier_magic::CardPack,
    name: &str,
    copy: Option<usize>,
) -> Option<(&'a VisibleManaPaymentDecision, Vec<ManaVariant<'a>>)> {
    let view = recipient.view();
    let payment = view.payment.as_ref()?;
    if !payment.allow_standalone_mana_activation || payment.authority != view.viewer {
        return None;
    }
    let handles = card_handles(
        recipient,
        pack,
        payment.subject,
        ZoneKind::Battlefield,
        name,
    );
    let &source = pick(&handles, copy)?;
    let variants = payment
        .sources
        .iter()
        .filter(|offer| {
            offer.source == Some(source) && offer.effect_handle.is_none() && !is_payment_tap(offer)
        })
        .map(|offer| Some((offer, mana_output_bundle(&format!("Add {}", offer.output))?)))
        .collect::<Option<Vec<_>>>()?;
    let [(first, _), _, ..] = variants.as_slice() else {
        return None;
    };
    variants
        .iter()
        .all(|(offer, _)| offer.ability_ordinal == first.ability_ordinal)
        .then_some((payment, variants))
}

pub(crate) fn cumulative_mana_actions(
    recipient: &vizier_magic::PlayerView,
    pack: &vizier_magic::CardPack,
    name: &str,
) -> Option<String> {
    let (payment, variants) = payment_source_variants(recipient, pack, name, None)?;
    let (source, _) = variants.first()?;
    let row = recipient
        .view()
        .battlefield
        .iter()
        .find(|row| Some(row.handle) == source.source)?;
    let vizier_magic::VisiblePermanentDefinition::Card(card) = row.definition else {
        return None;
    };
    let ability = pack
        .abilities(card)
        .into_iter()
        .find(|ability| ability.ordinal == source.ability_ordinal)?;
    let activation = ability.activation.as_ref()?;
    if !activation.taps_source
        || !activation.is_mana_ability
        || activation.mana_spend_restrictions
            != [vizier_content_magic::ManaSpendRestrictionDefinition::cumulative_upkeep()]
        || row.controller != payment.subject
    {
        return None;
    }
    let outputs = variants
        .iter()
        .map(|(_, bundle)| mana_bundle_caption(bundle, false))
        .collect::<Vec<_>>();
    Some(format!(
        "{{T}}: Add {} (only for cumulative upkeep costs)...",
        outputs.join(" or ")
    ))
}

fn mana_bundle_caption(bundle: &[ManaKind], colorless_first: bool) -> String {
    let mut kinds = bundle.to_vec();
    kinds.sort_by_key(|kind| ((*kind != ManaKind::Colorless) == colorless_first, *kind));
    kinds
        .into_iter()
        .filter_map(|kind| {
            crate::MANA_KINDS
                .iter()
                .find(|(entry, _, _)| *entry == kind)
                .map(|(_, _, symbol)| format!("{{{symbol}}}"))
        })
        .collect()
}

pub(super) fn resolution_variant_step<'a>(
    next: &'a [ScriptStep],
    activation: &ActionStep,
) -> Option<(Option<&'a crate::Expectation>, &'a ActionStep)> {
    let (menu, reply) = match next {
        [
            ScriptStep::Check { expectation, .. },
            ScriptStep::Action(reply),
            ..,
        ] if crate::client::observes_modes(expectation, PlayerId(activation.bot as u32)) => {
            (Some(expectation), reply)
        }
        [ScriptStep::Action(reply), ..] => (None, reply),
        _ => return None,
    };
    (reply.bot == activation.bot
        && reply.verb == ScriptVerb::Modes
        && mana_output_bundle(&reply.raw_arguments).is_some())
    .then_some((menu, reply))
}

pub(crate) fn try_resolution_mana_variant(
    scenario: &mut Scenario,
    actor: PlayerId,
    activate: &ActionStep,
    next: &[ScriptStep],
) -> Result<Option<usize>> {
    let Some((menu, reply)) = resolution_variant_step(next, activate) else {
        return Ok(None);
    };
    let wanted = mana_output_bundle(&reply.raw_arguments).expect("validated mana bundle");
    let pack = scenario.engine.card_pack().clone();
    let choice = scenario.read_recipient(actor, |recipient| {
        let Some(variants) = resolution_mana_variants(recipient, &pack, activate) else {
            return Ok(None);
        };
        if let Some(menu) = menu {
            // In Vizier these legal outputs are issued with the activation
            // offer. Cantrip shows them in an immediately following menu.
            let mut offered = variants
                .iter()
                .map(|(_, bundle)| format!("Add {}", mana_bundle_caption(bundle, true)))
                .collect::<Vec<_>>();
            offered.sort_unstable();
            let mut expected = menu
                .value
                .split(';')
                .map(|label| label.trim().to_owned())
                .collect::<Vec<_>>();
            expected.sort_unstable();
            if (offered == expected) == menu.negated {
                return Err(ComplianceError::invalid(format!(
                    "expected {menu}, observed {}",
                    offered.join("; ")
                )));
            }
        }
        let mut matching = variants.iter().filter(|(_, bundle)| *bundle == wanted);
        let choice = matching
            .next()
            .filter(|_| matching.next().is_none())
            .ok_or_else(|| {
                ComplianceError::invalid("the requested mana bundle is not uniquely offered")
            })?
            .0;
        let payment = recipient.view().payment.as_ref().expect("bound payment");
        Ok(Some((
            payment.clone(),
            SimulationManaActivation {
                source: AnalysisHandle(choice.source.expect("bound source")),
                ordinal: choice.ability_ordinal,
                mana: choice.mana_kind,
                sacrifice: None,
                counters_removed: None,
            },
        )))
    })??;
    let Some((payment, source)) = choice else {
        return Ok(None);
    };
    choices::post_action(commit_resolution_mana(scenario, actor, &payment, &source)?)?;
    Ok(Some(usize::from(menu.is_some()) + 1))
}

/// A run of authored in-resolution activations can be interrupted by a check
/// or refusal. Each such activation remains an actionable recipient offer.
pub(crate) fn try_resolution_mana(
    scenario: &mut Scenario,
    actor: PlayerId,
    step: &ActionStep,
) -> Result<bool> {
    if step.zone != Some(ZoneKind::Battlefield)
        || step
            .arguments
            .iter()
            .any(|arg| !matches!(arg.key.as_deref(), Some("Ability" | "Color")))
    {
        return Ok(false);
    }
    let pack = scenario.engine.card_pack().clone();
    let choice = scenario.read_recipient(actor, |recipient| {
        let payment = recipient.view().payment.as_ref()?;
        if !payment.allow_standalone_mana_activation
            || payment.authority != actor
            || payment.subject.0 != step.bot as u32
        {
            return None;
        }
        let handles = card_handles(
            recipient,
            &pack,
            payment.subject,
            ZoneKind::Battlefield,
            step.card.as_deref()?,
        );
        let candidates = match step.copy {
            Some(copy) => std::slice::from_ref(pick(&handles, Some(copy))?),
            None => &handles,
        };
        let color = step.named("Color").and_then(mana_kind);
        let ability = step.named("Ability").map(str::to_ascii_lowercase);
        let selected = candidates.iter().find_map(|handle| {
            let mut offers = payment.sources.iter().filter(|offer| {
                offer.source == Some(*handle)
                    && offer.effect_handle.is_none()
                    && !is_payment_tap(offer)
                    && color.is_none_or(|color| payment_source_produces(offer, color))
                    && ability.as_deref().is_none_or(|name| {
                        mana_source_ability_matches(recipient, &pack, &payment.sources, offer, name)
                    })
            });
            let choice = offers.next()?;
            offers.next().is_none().then_some(choice)
        })?;
        Some((
            payment.clone(),
            SimulationManaActivation {
                source: AnalysisHandle(selected.source?),
                ordinal: selected.ability_ordinal,
                mana: selected.mana_kind,
                sacrifice: None,
                counters_removed: selected.counter_payment_limit.map(|_| {
                    step.named("X")
                        .and_then(|text| text.parse().ok())
                        .unwrap_or(0)
                }),
            },
        ))
    })?;
    let Some((payment, selected)) = choice else {
        return Ok(false);
    };
    choices::post_action(commit_resolution_mana(
        scenario, actor, &payment, &selected,
    )?)
    .map(|()| true)
}

pub(crate) fn forced_mana_offers<'a>(
    recipient: &'a vizier_magic::PlayerView,
    pack: &vizier_magic::CardPack,
    actor: PlayerId,
    action: &ActionStep,
) -> Option<(
    vizier_magic::VisibleManaAbilityDecision,
    Vec<&'a vizier_magic::VisibleManaSourceOffer>,
)> {
    let decision = recipient.view().mana_ability.as_ref()?;
    if action.verb != ScriptVerb::Activate
        || action.zone != Some(ZoneKind::Battlefield)
        || decision.authority != actor
        || decision.subject.0 != action.bot as u32
        || action
            .arguments
            .iter()
            .any(|arg| !matches!(arg.key.as_deref(), Some("Ability" | "Color")))
    {
        return None;
    }
    let handles = card_handles(
        recipient,
        pack,
        decision.subject,
        ZoneKind::Battlefield,
        action.card.as_deref()?,
    );
    let handles = match action.copy {
        Some(copy) => pick(&handles, Some(copy)).map_or(&[][..], std::slice::from_ref),
        None => &handles[..],
    };
    let color = action.named("Color").and_then(mana_kind);
    let ability = action.named("Ability").map(str::to_ascii_lowercase);
    let offers = decision
        .sources
        .iter()
        .filter(|offer| {
            offer.source.is_some_and(|source| handles.contains(&source))
                && color.is_none_or(|color| payment_source_produces(offer, color))
                && ability.as_deref().is_none_or(|wanted| {
                    mana_source_ability_matches(recipient, pack, &decision.sources, offer, wanted)
                })
        })
        .collect();
    Some((decision.clone(), offers))
}

pub(crate) fn try_forced_mana(
    scenario: &mut Scenario,
    actor: PlayerId,
    action: &ActionStep,
) -> Result<bool> {
    let pack = scenario.engine.card_pack().clone();
    let choice = scenario
        .read_recipient(actor, |recipient| {
            forced_mana_offers(recipient, &pack, actor, action).map(|(decision, offers)| {
                let [offer] = offers.as_slice() else {
                    return Err(ComplianceError::invalid(format!(
                        "expected one forced mana activation for {}, found {}",
                        action.text,
                        offers.len()
                    )));
                };
                Ok((decision, (*offer).clone()))
            })
        })?
        .transpose()?;
    let Some((decision, offer)) = choice else {
        return Ok(false);
    };
    let source = offer
        .source
        .ok_or_else(|| ComplianceError::fault("forced mana offer has no source"))?;
    let activation = vizier_magic::ManaAbilityActivation {
        source: scenario.bind(actor, source)?,
        ability_ordinal: offer.ability_ordinal,
        mana_kind: offer.mana_kind,
        sacrifice: None,
        counters_removed: None,
    };
    let outcome = scenario.clients.answer(
        &mut scenario.engine,
        actor,
        decision.subject,
        MagicCommand::ChooseManaAbility {
            decision_id: decision.id,
            decision_revision: decision.revision,
            activation,
        },
    )?;
    choices::post_action(outcome).map(|()| true)
}

pub(super) fn payment_source_produces(
    offer: &vizier_magic::VisibleManaSourceOffer,
    color: ManaKind,
) -> bool {
    if let Some(offered) = offer.mana_kind {
        return offered.kind() == Some(color);
    }
    crate::MANA_KINDS
        .iter()
        .any(|&(kind, _, symbol)| kind == color && offer.output.contains(&format!("{{{symbol}}}")))
}

fn script_payment_source_ability(
    recipient: &vizier_magic::PlayerView,
    pack: &vizier_magic::CardPack,
    offer: &vizier_magic::VisibleManaSourceOffer,
) -> Option<vizier_content_magic::AbilityDefId> {
    let source = offer.source?;
    let row = recipient
        .recipient()
        .graph()
        .battlefield
        .iter()
        .find(|row| row.handle.0 == source)?;
    let representation = row.representation.known()?;
    let catalog = pack.catalog();
    let intrinsic: &[vizier_content_magic::AbilityDefId] = if let Some(copy) = &representation.copy
    {
        &copy.copiable.abilities
    } else {
        &catalog
            .face(representation.top_component().face.face)?
            .abilities
    };
    intrinsic.iter().copied().find(|id| {
        row.characteristics.abilities.contains(id)
            && catalog.ability(*id).is_some_and(|ability| {
                ability.kind == vizier_content_magic::AbilityKind::Activated
                    && ability.ordinal == offer.ability_ordinal
            })
    })
}

pub(super) fn mana_source_ability_matches(
    recipient: &vizier_magic::PlayerView,
    pack: &vizier_magic::CardPack,
    sources: &[vizier_magic::VisibleManaSourceOffer],
    offer: &vizier_magic::VisibleManaSourceOffer,
    name: &str,
) -> bool {
    if let Some(number) = name.strip_prefix('#') {
        let ordinal = crate::script_activation_ordinal(
            pack,
            offer.ability_ordinal,
            script_payment_source_ability(recipient, pack, offer),
        );
        return ordinal.is_some_and(|ordinal| {
            number
                .parse::<u32>()
                .ok()
                .and_then(|number| number.checked_sub(1))
                == Some(ordinal)
        });
    }
    (offer.counter_payment_limit.is_some() && name == "remove any number")
        || offer.ability.to_ascii_lowercase().contains(name)
        || name == "add"
            && script_payment_source_ability(recipient, pack, offer)
                .and_then(|id| pack.catalog().ability(id))
                .is_some_and(|ability| {
                    ability
                        .traits
                        .contains(&vizier_content_magic::AbilityTrait::ManaAbility)
                })
        || crate::mana_symbol(name).is_some_and(|color| {
            sources.iter().any(|candidate| {
                candidate.source == offer.source
                    && candidate.ability_ordinal == offer.ability_ordinal
                    && payment_source_produces(candidate, color)
            })
        })
        || crate::mana_choices_match(
            name,
            sources
                .iter()
                .filter(|candidate| {
                    candidate.source == offer.source
                        && candidate.ability_ordinal == offer.ability_ordinal
                })
                .filter_map(|candidate| candidate.mana_kind?.kind()),
        )
}

pub(super) fn is_payment_tap(offer: &vizier_magic::VisibleManaSourceOffer) -> bool {
    // Vizier reserves this ordinal for convoke activations. Improvise and
    // waterbend instead identify their activations by the visible cost label.
    offer.ability_ordinal == u32::MAX
        || matches!(
            offer.ability.as_str(),
            "Tap artifact for improvise" | "Tap artifact or creature for waterbend"
        )
}

pub(super) fn tap_options(
    recipient: &vizier_magic::PlayerView,
    pack: &vizier_magic::CardPack,
    payment: &VisibleManaPaymentDecision,
    names: &str,
    picked: &[ManaSource],
) -> Result<Vec<Vec<ManaSource>>> {
    let mut remaining = names;
    let mut taken = picked
        .iter()
        .filter_map(ManaSource::permanent)
        .collect::<Vec<_>>();
    let mut taps = Vec::new();
    while !remaining.is_empty() {
        let mut selected = None;
        for end in remaining
            .match_indices(',')
            .map(|(end, _)| end)
            .chain(std::iter::once(remaining.len()))
        {
            let name = remaining[..end].trim();
            let spec = crate::ObjectSpec::parse(name);
            let candidates = card_handles(
                recipient,
                pack,
                spec.holder.unwrap_or(recipient.view().viewer),
                ZoneKind::Battlefield,
                spec.name,
            );
            let candidates = if let Some(copy) = spec.copy {
                pick(&candidates, Some(copy)).map_or(&[][..], std::slice::from_ref)
            } else {
                &candidates
            };
            for &source in candidates.iter().filter(|source| !taken.contains(source)) {
                let offers = payment
                    .sources
                    .iter()
                    .filter(|offer| offer.source == Some(source) && is_payment_tap(offer))
                    .map(|offer| {
                        ManaSource::ordinary(
                            source,
                            offer.ability_ordinal,
                            offer.mana_kind,
                            offer.id,
                        )
                    })
                    .collect::<Vec<_>>();
                if !offers.is_empty() {
                    selected = Some((end, source, offers));
                    break;
                }
            }
            if selected.is_some() {
                break;
            }
        }
        let Some((end, source, offers)) = selected else {
            return Err(ComplianceError::invalid(format!(
                "no offered payment tap for {remaining:?}"
            )));
        };
        remaining = remaining.get(end + 1..).unwrap_or_default().trim();
        taken.push(source);
        taps.push(offers);
    }
    Ok(taps)
}

pub(super) fn exact_plan(
    recipient: &vizier_magic::PlayerView,
    pack: &vizier_magic::CardPack,
    view: &vizier_magic::MagicView,
    sources: &[ManaSource],
    sacrifices: &[(u64, u64)],
) -> Result<Option<Plan>> {
    let ids = sources
        .iter()
        .map(|source| source.id)
        .chain(sacrifices.iter().map(|&(_, id)| id))
        .collect::<Vec<_>>();
    let Some(paid) = quote_scripted_payment_with_mana_choices(
        recipient,
        pack,
        view,
        &ids,
        &Default::default(),
        &counter_payments(sources),
    )?
    else {
        return Ok(None);
    };
    let expected = SimulationPaymentSelection {
        floating: paid.floating.clone(),
        sacrifices: sacrifices
            .iter()
            .map(|&(handle, _)| AnalysisHandle(handle))
            .collect(),
        ..scripted_sources(sources)
    };
    Ok((expected == paid).then_some(Plan::Scripted(expected)))
}

/// Verify one dependent mana activation against the payment search's actual
/// ordered plan. The initial recipient offer cannot include a source whose
/// own activation cost has yet to be funded.
pub(super) fn dependent_source_plan(
    recipient: &vizier_magic::PlayerView,
    pack: &vizier_magic::CardPack,
    payment: &VisibleManaPaymentDecision,
    prefix: &[ManaSource],
    next: &ActionStep,
) -> Result<Option<Plan>> {
    if next.bot as u32 != payment.subject.0
        || next.verb != ScriptVerb::Activate
        || next.zone != Some(ZoneKind::Battlefield)
        || !next.arguments.is_empty()
        || !payment.sacrifices.is_empty()
    {
        return Ok(None);
    }
    let Some(name) = next.card.as_deref() else {
        return Ok(None);
    };
    let handles = card_handles(
        recipient,
        pack,
        payment.subject,
        ZoneKind::Battlefield,
        name,
    );
    let handle = match next.copy {
        Some(index) => pick(&handles, Some(index)).copied(),
        None => match handles.as_slice() {
            [handle] => Some(*handle),
            _ => None,
        },
    };
    let Some(handle) = handle else {
        return Ok(None);
    };
    if prefix
        .iter()
        .any(|picked| picked.permanent() == Some(handle))
        || payment
            .sources
            .iter()
            .any(|offer| offer.source == Some(handle))
    {
        return Ok(None);
    }
    let ids = prefix.iter().map(|source| source.id).collect::<Vec<_>>();
    let Some(actual) = quote_scripted_payment(recipient, pack, recipient.view(), &ids)? else {
        return Ok(None);
    };
    let mut expected = scripted_sources(prefix);
    let Some((dependent, before)) = actual.sources.split_last() else {
        return Ok(None);
    };
    if dependent.source != AnalysisHandle(handle) || before != expected.sources.as_slice() {
        return Ok(None);
    }
    expected.sources.push(dependent.clone());
    expected.floating.clone_from(&actual.floating);
    Ok((expected == actual).then_some(Plan::Scripted(expected)))
}

pub(super) fn quote_scripted_payment(
    recipient: &vizier_magic::PlayerView,
    pack: &vizier_magic::CardPack,
    view: &vizier_magic::MagicView,
    ids: &[u64],
) -> Result<Option<SimulationPaymentSelection>> {
    quote_scripted_payment_with_elections(recipient, pack, view, ids, &Default::default())
}

pub(super) fn quote_scripted_payment_with_elections(
    recipient: &vizier_magic::PlayerView,
    pack: &vizier_magic::CardPack,
    view: &vizier_magic::MagicView,
    ids: &[u64],
    elections: &vizier_magic::SemanticPaymentTriggeredMana,
) -> Result<Option<SimulationPaymentSelection>> {
    quote_scripted_payment_with_mana_choices(
        recipient,
        pack,
        view,
        ids,
        elections,
        &Default::default(),
    )
}

pub(super) fn quote_scripted_payment_with_mana_choices(
    recipient: &vizier_magic::PlayerView,
    pack: &vizier_magic::CardPack,
    view: &vizier_magic::MagicView,
    ids: &[u64],
    elections: &vizier_magic::SemanticPaymentTriggeredMana,
    counters: &std::collections::BTreeMap<u64, u32>,
) -> Result<Option<SimulationPaymentSelection>> {
    let report = plan_recipient_payment_with_mana_choices(
        pack,
        &recipient
            .recipient()
            .search_request(&RecipientPaymentFactsSource, &[], 1, [0; 32]),
        view,
        ids,
        elections,
        counters,
        PaymentPlanningLimits {
            outcome_scope: PaymentOutcomeScope::CostBoundary,
            work_per_transition: 4096,
            ..Default::default()
        },
    );
    let report = match report {
        Ok(report) => report,
        Err(SimulationError::InvalidAction) => return Ok(None),
        Err(error) => {
            return Err(ComplianceError::unsupported(format!(
                "scripted payment unavailable: {error:?}"
            )));
        }
    };
    let Some(plan) = report.plan else {
        return Ok(None);
    };
    let [action] = plan.decision.steps.as_slice() else {
        return Err(ComplianceError::unsupported(
            "scripted payment requires a separate decision",
        ));
    };
    let SimulationActionKind::Pay(paid) = &action.kind else {
        return Err(ComplianceError::fault(
            "recipient planner did not return payment",
        ));
    };
    Ok(Some(paid.clone()))
}

/// This activated cost permits any number of sacrifices. Cantrip's X
/// field sets the cost's selection count; the effect uses their total power.
pub(crate) fn has_sacrifice_count(
    recipient: &vizier_magic::PlayerView,
    pack: &vizier_magic::CardPack,
    offer: &vizier_magic::ActionOffer,
) -> bool {
    let (Some(source), Some(ordinal)) = (offer.source, offer.ability_ordinal) else {
        return false;
    };
    if offer.kind != vizier_magic::VisibleActionKind::ActivateAbility {
        return false;
    }
    let Some(object) = recipient
        .view()
        .battlefield
        .iter()
        .find(|object| object.handle == source)
    else {
        return false;
    };
    let Some(chars) = crate::facts::semantic_permanent(recipient, object) else {
        return false;
    };
    // Production enumerates this source's current abilities for its offer
    // ordinals. Only one matching effective definition can carry this cost.
    let mut matching = chars.abilities.iter().filter_map(|id| {
        pack.catalog()
            .ability(*id)
            .filter(|ability| ability.ordinal == ordinal)
    });
    let Some(ability) = matching.next() else {
        return false;
    };
    matching.next().is_none()
        && ability
            .programs
            .resolution
            .and_then(|id| pack.catalog().program(id))
            .is_some_and(|program| {
                program
                    .required_capabilities
                    .contains(&vizier_rules::Capability::CoreAction(
                        vizier_rules::ActionKind::DealSacrificedPowerDamageAndExile,
                    ))
            })
}

pub(crate) fn try_sacrifice(
    scenario: &mut Scenario,
    actor: PlayerId,
    step: &ActionStep,
) -> Result<bool> {
    try_sacrifice_names(scenario, actor, &step.positional().collect::<Vec<_>>())
}

pub(crate) fn try_sacrifice_names(
    scenario: &mut Scenario,
    actor: PlayerId,
    names: &[&str],
) -> Result<bool> {
    if !scenario.read(actor, |view| {
        view.payment
            .as_ref()
            .is_some_and(|payment| !payment.sacrifices.is_empty())
    })? {
        return Ok(false);
    }
    if names.is_empty() {
        let plan = scenario
            .clients
            .read(&scenario.engine, actor, |recipient| {
                exact_plan(
                    recipient,
                    scenario.engine.card_pack(),
                    recipient.view(),
                    &[],
                    &[],
                )
            })??;
        let Some(Plan::Scripted(selection)) = plan else {
            return Err(ComplianceError::invalid(
                "empty cost selection cannot be paid",
            ));
        };
        let outcome =
            scenario
                .clients
                .answer_payment_offer(&mut scenario.engine, actor, selection)?;
        choices::post_action(outcome)?;
        return Ok(true);
    }
    Ok(finish_for(scenario, actor, &[], names, None)?.is_some())
}

pub(super) fn sacrifice_offers(
    recipient: &vizier_magic::PlayerView,
    pack: &vizier_magic::CardPack,
    payment: &VisibleManaPaymentDecision,
    names: &[&str],
) -> Result<Vec<(u64, u64)>> {
    let mut candidates = payment
        .sacrifices
        .iter()
        .map(|offer| VisibleTarget::Handle(offer.object))
        .collect::<Vec<_>>();
    let mut selected = Vec::new();
    for name in names {
        let Some(VisibleTarget::Handle(handle)) =
            crate::select_target(recipient, pack, Some(name), &candidates)?
        else {
            return Err(ComplianceError::invalid(format!(
                "sacrifice {name:?} is not offered"
            )));
        };
        let offer = payment
            .sacrifices
            .iter()
            .find(|offer| offer.object == handle)
            .expect("offered sacrifice");
        selected.push((handle, offer.id));
        candidates.retain(|candidate| *candidate != VisibleTarget::Handle(handle));
    }
    Ok(selected)
}

pub(super) fn quote_draft(
    recipient: &vizier_magic::PlayerView,
    pack: &vizier_magic::CardPack,
    payment: &VisibleManaPaymentDecision,
    sources: Vec<ManaSource>,
) -> Result<Draft> {
    let ids = sources
        .iter()
        .map(|source| source.id)
        .chain(payment.floating.iter().map(|offer| offer.id))
        .collect::<Vec<_>>();
    let quote = prepare_recipient_payment_prefix_with_counters(
        pack,
        &recipient
            .recipient()
            .search_request(&RecipientPaymentFactsSource, &[], 1, [0; 32]),
        recipient.view(),
        &ids,
        &counter_payments(&sources),
        PaymentPlanningLimits {
            outcome_scope: PaymentOutcomeScope::CostBoundary,
            work_per_transition: 4096,
            ..Default::default()
        },
    )
    .map_err(|error| ComplianceError::unsupported(format!("staged payment prefix: {error:?}")))?
    .selected;
    Ok(Draft {
        id: payment.id,
        revision: payment.revision,
        authority: payment.authority,
        payer: payment.subject,
        sources,
        mana: quote.payment_available,
        life: quote
            .after
            .players
            .iter()
            .find(|player| player.id == payment.subject)
            .map(|player| player.life),
        tapped: quote
            .after
            .permanents
            .into_iter()
            .map(|permanent| (permanent.handle, permanent.tapped))
            .collect(),
    })
}

pub(super) fn counter_payments(sources: &[ManaSource]) -> std::collections::BTreeMap<u64, u32> {
    sources
        .iter()
        .filter_map(|source| {
            let Activation::Permanent(activation) = &source.activation else {
                return None;
            };
            Some((source.id, activation.counters_removed?))
        })
        .collect()
}

pub(super) fn tap_observer(key: &str) -> Option<PlayerId> {
    let (player, _, _, "Tapped") = crate::facts::battlefield_field(key)? else {
        return None;
    };
    Some(player)
}

pub(crate) fn draft_undo_available(scenario: &mut Scenario, actor: PlayerId) -> Result<bool> {
    let Some(draft) = scenario
        .payment_draft
        .as_ref()
        .filter(|draft| actor == draft.authority && !draft.sources.is_empty())
    else {
        return Ok(false);
    };
    scenario.clients.read(&scenario.engine, actor, |recipient| {
        recipient
            .view()
            .payment
            .as_ref()
            .is_some_and(|payment| draft.belongs_to(payment))
    })
}

pub(crate) fn undo_payment_draft(scenario: &mut Scenario, actor: PlayerId) -> Result<bool> {
    if !draft_undo_available(scenario, actor)? {
        return Ok(false);
    }
    let mut draft = scenario
        .payment_draft
        .take()
        .expect("offered payment draft");
    draft.sources.pop();
    if !draft.sources.is_empty() {
        let pack = scenario.engine.card_pack().clone();
        scenario.payment_draft = Some(scenario.read_recipient(actor, |recipient| {
            let payment = recipient.view().payment.as_ref().expect("fenced draft");
            quote_draft(recipient, &pack, payment, draft.sources)
        })??);
    }
    Ok(true)
}

pub(crate) fn draft_tapped(scenario: &mut Scenario, key: &str) -> Result<Option<String>> {
    let Some((player, name, copy, "Tapped")) = crate::facts::battlefield_field(key) else {
        return Ok(None);
    };
    let Some(draft) = scenario
        .payment_draft
        .as_ref()
        .filter(|draft| draft.payer == player)
    else {
        return Ok(None);
    };
    scenario
        .clients
        .read(&scenario.engine, draft.authority, |recipient| {
            let view = recipient.view();
            if !view
                .payment
                .as_ref()
                .is_some_and(|payment| draft.belongs_to(payment))
            {
                return None;
            }
            let pack = scenario.engine.card_pack();
            let object = crate::facts::permanent(recipient, pack, player, &name, copy, false)?;
            draft.tapped.iter().find_map(|(handle, tapped)| {
                (handle.0 == object.handle).then(|| tapped.to_string())
            })
        })
}

pub(super) fn mana_subject(key: &str) -> Option<PlayerId> {
    let (bot, "Mana") = key.split_once('.')? else {
        return None;
    };
    crate::bot_id(bot).map(|bot| PlayerId(bot as u32))
}

pub(super) fn life_subject(key: &str) -> Option<PlayerId> {
    let (bot, "Life") = key.split_once('.')? else {
        return None;
    };
    crate::bot_id(bot).map(|bot| PlayerId(bot as u32))
}

pub(crate) fn draft_life(scenario: &mut Scenario, key: &str) -> Result<Option<String>> {
    let Some(draft) = scenario
        .payment_draft
        .as_ref()
        .filter(|draft| life_subject(key) == Some(draft.payer))
    else {
        return Ok(None);
    };
    scenario
        .clients
        .read(&scenario.engine, draft.authority, |recipient| {
            recipient
                .view()
                .payment
                .as_ref()
                .filter(|payment| draft.belongs_to(payment))
                .and(draft.life)
                .map(|life| life.to_string())
        })
}

pub(crate) fn draft_mana(scenario: &mut Scenario, key: &str) -> Result<Option<String>> {
    let Some(draft) = scenario
        .payment_draft
        .as_ref()
        .filter(|draft| mana_subject(key) == Some(draft.payer))
    else {
        return Ok(None);
    };
    scenario
        .clients
        .read(&scenario.engine, draft.authority, |recipient| {
            let active = recipient
                .view()
                .payment
                .as_ref()
                .is_some_and(|payment| draft.belongs_to(payment));
            if !active {
                return Ok(None);
            }
            let mana = draft.mana;
            let counts = [
                mana.white,
                mana.blue,
                mana.black,
                mana.red,
                mana.green,
                mana.colorless,
            ];
            let mut text = String::new();
            for ((_, _, symbol), count) in crate::MANA_KINDS.into_iter().zip(counts) {
                let count = usize::try_from(count)
                    .ok()
                    .filter(|&count| count <= vizier_compliance::MAXIMUM_INPUT_BYTES)
                    .ok_or_else(|| {
                        ComplianceError::unsupported(
                            "staged mana quantity exceeds the scenario bound",
                        )
                    })?;
                for _ in 0..count {
                    use std::fmt::Write;
                    write!(text, "{{{symbol}}}").expect("write to String");
                }
            }
            Ok(Some(text))
        })?
}

pub(super) fn scripted_sources(sources: &[ManaSource]) -> SimulationPaymentSelection {
    let mut selection = SimulationPaymentSelection::default();
    for source in sources {
        match &source.activation {
            Activation::Permanent(activation) => selection.sources.push(activation.clone()),
            Activation::Effect(effect) => selection.special_sources.push(*effect),
        }
    }
    selection
}
