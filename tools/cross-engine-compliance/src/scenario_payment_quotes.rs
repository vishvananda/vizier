//! Quote staged payments and bind their visible costs and sources.
use super::{
    ActionStep, Activation, AnalysisHandle, AssistReplay, ComplianceError, GameInt, MagicCommand,
    MagicOutcome, ManaKind, ManaPaymentChoice, ManaSource, PaymentOutcomeScope,
    PaymentPlanningLimits, Plan, PlayerId, RecipientPaymentFactsSource, Result, Scenario,
    ScriptStep, ScriptVerb, SemanticPendingSubject, SimulationError, SimulationManaActivation,
    SimulationPaymentSelection, VisibleManaPaymentDecision, VisibleTarget, ZoneKind, card_handles,
    choices, is_payment_tap, is_resolution, mana_kind, mana_source_ability_matches,
    payment_source_produces, pick, prepare_recipient_payment_prefix,
    quote_recipient_resolution_mana_payment, sacrifice_offers, scripted_sources, spent_kinds,
};

pub(super) fn plan_assist_window(
    recipient: &vizier_magic::PlayerView,
    pack: &vizier_magic::CardPack,
    payment: &VisibleManaPaymentDecision,
    next_authority: PlayerId,
    steps: &[ScriptStep],
) -> Option<(SimulationPaymentSelection, usize)> {
    let mut sources = Vec::new();
    for (index, step) in steps.iter().enumerate() {
        match step {
            ScriptStep::Action(action)
                if action.bot as u32 == payment.subject.0
                    && action.verb == ScriptVerb::Activate
                    && action
                        .arguments
                        .iter()
                        .all(|arg| matches!(arg.key.as_deref(), Some("Color" | "Ability"))) =>
            {
                sources.push(named_mana_source(
                    recipient, pack, payment, action, &sources,
                )?);
            }
            ScriptStep::Action(action)
                if action.bot as u32 == next_authority.0
                    && matches!(action.verb, ScriptVerb::Activate | ScriptVerb::PayCost) =>
            {
                return Some((scripted_sources(&sources), index));
            }
            ScriptStep::Check { expectation, .. }
                if crate::client::observes_assist_title(expectation, next_authority) =>
            {
                return Some((scripted_sources(&sources), index));
            }
            _ => return None,
        }
    }
    None
}

pub(crate) fn try_assist_contribution(
    scenario: &mut Scenario,
    actor: PlayerId,
    step: &ActionStep,
) -> Result<bool> {
    let Some(amount) = step
        .named("X")
        .and_then(|amount| amount.parse::<i64>().ok())
    else {
        return Ok(false);
    };
    if step.verb != ScriptVerb::PayCost || step.arguments.len() != 1 {
        return Ok(false);
    }
    let offer = scenario.read_recipient(actor, |recipient| {
        let payment = recipient.view().payment.as_ref()?;
        let pending = recipient.recipient().graph().pending_payment.as_ref()?;
        let windows = pending.assist_mana_windows.as_ref()?;
        if payment.authority != actor
            || payment.subject.0 != step.bot as u32
            || windows.assistant.is_none()
            || windows.caster.is_none()
        {
            return None;
        }
        payment.assist_maximum
    })?;
    let Some(maximum) = offer else {
        return Ok(false);
    };
    if !(0..=maximum).contains(&amount) {
        return Err(ComplianceError::invalid(
            "the assist contribution exceeds the offer",
        ));
    }
    let outcome = scenario.clients.answer_payment_offer(
        &mut scenario.engine,
        actor,
        SimulationPaymentSelection {
            assist_amount: Some(amount),
            ..Default::default()
        },
    )?;
    choices::post_action(outcome)?;
    Ok(true)
}

/// The scripts can name the caster's sources before the helper gives their
/// total. Replay those sources only after the native cursor returns to the
/// caster. Accept only an uninterrupted run of the two players' mana actions.
pub(super) fn plan_assist(
    recipient: &vizier_magic::PlayerView,
    pack: &vizier_magic::CardPack,
    payment: &VisibleManaPaymentDecision,
    caster: PlayerId,
    steps: &[ScriptStep],
) -> Result<Option<AssistReplay>> {
    let Some(maximum) = payment.assist_maximum else {
        return Ok(None);
    };
    let mut picked = Vec::new();
    let mut caster_start = None;
    for (index, step) in steps.iter().enumerate() {
        let ScriptStep::Action(step) = step else {
            break;
        };
        let player = PlayerId(step.bot as u32);
        if player == payment.subject
            && step.verb == ScriptVerb::PayCost
            && step.arguments.len() == 1
            && let Some(amount) = step.named("X").and_then(|x| x.parse::<i64>().ok())
        {
            if !(0..=maximum).contains(&amount) {
                return Err(ComplianceError::invalid(
                    "the assist contribution exceeds the offer",
                ));
            }
            let mut selection = scripted_sources(&picked);
            selection.assist_amount = Some(amount);
            return Ok(Some(AssistReplay {
                caster,
                caster_start: caster_start.unwrap_or(index),
                answer: index,
                selection,
            }));
        }
        if step.verb != ScriptVerb::Activate
            || step.zone != Some(ZoneKind::Battlefield)
            || step
                .arguments
                .iter()
                .any(|argument| !matches!(argument.key.as_deref(), Some("Color" | "Ability")))
        {
            break;
        }
        if player == caster {
            caster_start.get_or_insert(index);
        } else if player == payment.subject && caster_start.is_none() {
            let Some(source) = named_mana_source(recipient, pack, payment, step, &picked) else {
                break;
            };
            picked.push(source);
        } else {
            break;
        }
    }
    Ok(None)
}

pub(super) fn named_mana_source(
    recipient: &vizier_magic::PlayerView,
    pack: &vizier_magic::CardPack,
    payment: &VisibleManaPaymentDecision,
    step: &ActionStep,
    picked: &[ManaSource],
) -> Option<ManaSource> {
    if step.zone != Some(ZoneKind::Battlefield) {
        return None;
    }
    let handles = card_handles(
        recipient,
        pack,
        payment.subject,
        ZoneKind::Battlefield,
        step.card.as_deref()?,
    );
    let candidates = if let Some(number) = step.copy {
        std::slice::from_ref(pick(&handles, Some(number))?)
    } else {
        &handles[..]
    };
    let color = step.named("Color").and_then(mana_kind);
    let ability = step.named("Ability").map(str::to_lowercase);
    let sacrifice = if let Some(name) = step.named("Sacrifice") {
        let victims = payment
            .sources
            .iter()
            .filter(|offer| {
                offer
                    .source
                    .is_some_and(|handle| candidates.contains(&handle))
            })
            .filter_map(|offer| offer.sacrifice)
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .map(VisibleTarget::Handle)
            .collect::<Vec<_>>();
        let Some(VisibleTarget::Handle(victim)) =
            crate::select_target(recipient, pack, Some(name), &victims).ok()?
        else {
            return None;
        };
        Some(victim)
    } else {
        None
    };
    let offer = candidates.iter().find_map(|&handle| {
        let mut offers = payment.sources.iter().filter(|offer| {
            offer.source == Some(handle)
                && offer.effect_handle.is_none()
                && offer.sacrifice == sacrifice
                && color.is_none_or(|kind| payment_source_produces(offer, kind))
                && ability.as_deref().is_none_or(|name| {
                    mana_source_ability_matches(recipient, pack, &payment.sources, offer, name)
                })
                && !is_payment_tap(offer)
                && !picked
                    .iter()
                    .any(|source| source.permanent() == Some(handle))
        });
        let offer = offers.next()?;
        offers.next().is_none().then_some(offer)
    })?;
    let mut source = ManaSource::ordinary(
        offer.source?,
        offer.ability_ordinal,
        offer.mana_kind,
        offer.id,
    );
    if let Activation::Permanent(activation) = &mut source.activation {
        activation.sacrifice = sacrifice.map(AnalysisHandle);
    }
    if let Some(limit) = offer.counter_payment_limit {
        let amount = step.named("X")?.parse::<u32>().ok()?;
        if amount > limit {
            return None;
        }
        let Activation::Permanent(activation) = &mut source.activation else {
            unreachable!("ordinary mana source");
        };
        activation.counters_removed = Some(amount);
    } else if step.named("X").is_some() {
        return None;
    }
    Some(source)
}

pub(super) fn resumes_announcement_payment(step: Option<&ScriptStep>, payer: PlayerId) -> bool {
    matches!(step, Some(ScriptStep::Action(step))
        if step.bot as u32 == payer.0
            && (step.verb == ScriptVerb::Cancel
                || step.verb == ScriptVerb::Activate && step.zone == Some(ZoneKind::Battlefield)))
}

pub(super) fn implicitly_closes_mana_window(steps: &[ScriptStep], payer: PlayerId) -> bool {
    for step in steps {
        match step {
            ScriptStep::Wait(_) => break,
            ScriptStep::Handover(_) => return false,
            ScriptStep::Refused { action, .. }
                if action.bot as u32 == payer.0
                    && matches!(
                        action.verb,
                        ScriptVerb::Activate | ScriptVerb::PayCost | ScriptVerb::Choose
                    ) =>
            {
                return false;
            }
            ScriptStep::Action(action) => {
                if action.bot as u32 != payer.0 {
                    break;
                }
                if matches!(
                    action.verb,
                    ScriptVerb::Cancel
                        | ScriptVerb::Undo
                        | ScriptVerb::PayCost
                        | ScriptVerb::Choose
                ) {
                    return false;
                }
                if action.verb != ScriptVerb::Activate {
                    break;
                }
            }
            ScriptStep::Check { .. } | ScriptStep::Refused { .. } => {}
        }
    }
    true
}

pub(super) fn is_announcement(subject: Option<SemanticPendingSubject>) -> bool {
    matches!(
        subject,
        Some(
            SemanticPendingSubject::Cast(_)
                | SemanticPendingSubject::CastBack(_)
                | SemanticPendingSubject::CastFace { .. }
                | SemanticPendingSubject::ActivatedAbility { .. }
        )
    )
}

pub(crate) fn bare_announcement_cost_available(
    recipient: &vizier_magic::PlayerView,
    pack: &vizier_magic::CardPack,
) -> Result<Option<bool>> {
    let view = recipient.view();
    let Some(payment) = &view.payment else {
        return Ok(None);
    };
    let graph = recipient.recipient().graph();
    if !is_announcement(
        graph
            .pending_payment
            .as_ref()
            .map(|payment| payment.subject),
    ) {
        return Ok(None);
    }
    quote_announcement_cost(recipient, pack, payment, std::iter::empty()).map(Some)
}

pub(super) fn quote_announcement_cost(
    recipient: &vizier_magic::PlayerView,
    pack: &vizier_magic::CardPack,
    payment: &VisibleManaPaymentDecision,
    sources: impl Iterator<Item = u64>,
) -> Result<bool> {
    // Use only floating mana and sources already selected by the script.
    let selected = sources
        .chain(payment.floating.iter().map(|offer| offer.id))
        .collect::<Vec<_>>();
    let quote = inspect_payment_prefix(recipient, pack, &selected).map_err(|error| {
        ComplianceError::unsupported(format!("floating announcement quote: {error:?}"))
    })?;
    Ok(quote.additional_costs_complete && quote.remaining.is_empty())
}

fn inspect_payment_prefix(
    recipient: &vizier_magic::PlayerView,
    pack: &vizier_magic::CardPack,
    selected: &[u64],
) -> std::result::Result<vizier_magic::RecipientPaymentPickQuote, SimulationError> {
    prepare_recipient_payment_prefix(
        pack,
        &recipient
            .recipient()
            .search_request(&RecipientPaymentFactsSource, &[], 1, [0; 32]),
        recipient.view(),
        selected,
        PaymentPlanningLimits {
            outcome_scope: PaymentOutcomeScope::CostBoundary,
            work_per_transition: 4096,
            ..Default::default()
        },
    )
    .map(|quote| quote.selected)
}

type CostObjects = Vec<(u64, u64)>;

#[derive(Clone, Copy)]
pub(super) enum AnnouncedCostBranch {
    Mana,
    Objects(&'static str),
}

pub(super) fn announced_cost_branch(
    recipient: &vizier_magic::PlayerView,
    pack: &vizier_magic::CardPack,
    payment: &VisibleManaPaymentDecision,
    steps: &[ScriptStep],
) -> Result<Option<(AnnouncedCostBranch, usize)>> {
    use vizier_content_magic::AdditionalCostDefinition;
    let Some(ScriptStep::Action(mode)) = steps.first() else {
        return Ok(None);
    };
    if mode.verb != ScriptVerb::Modes || mode.bot as u32 != payment.subject.0 {
        return Ok(None);
    }
    let view = recipient.view();
    let graph = recipient.recipient().graph();
    let Some(pending) = &graph.pending_payment else {
        return Ok(None);
    };
    let Some(ability) = (match pending.subject {
        SemanticPendingSubject::Cast(source) => view
            .players
            .iter()
            .flat_map(|player| &player.hand)
            .chain(view.zones.iter().flat_map(|zone| &zone.cards))
            .find(|card| card.handle == source.0)
            .and_then(|card| pack.spell_ability_definition(card.definition)),
        SemanticPendingSubject::CastFace { face, .. } => pack
            .catalog()
            .face(face)
            .into_iter()
            .flat_map(|face| &face.abilities)
            .filter_map(|id| pack.catalog().ability(*id))
            .find(|ability| ability.kind == vizier_content_magic::AbilityKind::Spell),
        _ => None,
    }) else {
        return Ok(None);
    };
    let label = mode.raw_arguments.trim().to_ascii_lowercase();
    let (amount, selected_object_branch, offer_label) = match ability.additional_costs.as_slice() {
        [
            AdditionalCostDefinition::Behold {
                subtype,
                or_pay: Some(amount),
                ..
            },
        ] => {
            let name = pack
                .catalog()
                .registries
                .subtypes
                .get(*subtype)
                .map(|entry| entry.external_id.to_ascii_lowercase());
            let selected = label
                .strip_prefix("behold a ")
                .or_else(|| label.strip_prefix("behold an "));
            (
                *amount,
                selected
                    .zip(name.as_deref())
                    .is_some_and(|(selected, actual)| selected == actual),
                "Behold",
            )
        }
        [AdditionalCostDefinition::SacrificePermanentOrPay { amount, .. }] => {
            let selected = label.starts_with("sacrifice ")
                && choices::ability_text(pack, ability.id).is_some_and(|text| {
                    text.to_ascii_lowercase()
                        .contains(&format!("{label} or pay"))
                });
            (*amount, selected, "Sacrifice or pay")
        }
        _ => return Ok(None),
    };
    let next = &steps[1..];
    if label == format!("pay {{{amount}}}") {
        // This branch completes with no selected object. A bare refusal of
        // Cantrip's object prompt observes that branch, before the spell is paid.
        let observes_no_choice = matches!(next.first(),
            Some(ScriptStep::Refused { action, .. })
                if action.bot == mode.bot && action.verb == ScriptVerb::Choose
                    && action.arguments.is_empty() && !action.text.contains('('));
        return Ok(Some((
            AnnouncedCostBranch::Mana,
            1 + usize::from(observes_no_choice),
        )));
    }
    if !selected_object_branch {
        return Ok(None);
    }
    Ok(Some((AnnouncedCostBranch::Objects(offer_label), 1)))
}

pub(super) fn announced_cost_objects(
    recipient: &vizier_magic::PlayerView,
    pack: &vizier_magic::CardPack,
    payment: &VisibleManaPaymentDecision,
    steps: &[ScriptStep],
    offer_label: &str,
) -> Result<Option<(CostObjects, usize)>> {
    if let Some((objects, consumed)) = staged_cost_objects(recipient, pack, payment, steps)? {
        if objects.len() != 1
            || !payment
                .sacrifices
                .iter()
                .any(|offer| offer.id == objects[0].1 && offer.label == offer_label)
        {
            return Err(ComplianceError::invalid(
                "the elected cost needs one matching object",
            ));
        }
        return Ok(Some((objects, consumed)));
    }
    Ok(None)
}

pub(super) fn staged_cost_objects(
    recipient: &vizier_magic::PlayerView,
    pack: &vizier_magic::CardPack,
    payment: &VisibleManaPaymentDecision,
    steps: &[ScriptStep],
) -> Result<Option<(CostObjects, usize)>> {
    let is_selection =
        |step: &ActionStep| step.bot as u32 == payment.subject.0 && step.verb == ScriptVerb::Choose;
    let count = steps
        .iter()
        .take_while(
            |step| matches!(step, ScriptStep::Refused { action, .. } if is_selection(action)),
        )
        .count();
    let Some(ScriptStep::Action(choice)) = steps.get(count) else {
        return Ok(None);
    };
    if !is_selection(choice) {
        return Ok(None);
    }
    for step in &steps[..count] {
        let ScriptStep::Refused { action, .. } = step else {
            unreachable!("only preceding refusal assertions")
        };
        verify_cost_object_refusal(recipient, pack, payment, action)?;
    }
    let names = choice.positional().collect::<Vec<_>>();
    let objects = sacrifice_offers(recipient, pack, payment, &names)?;
    Ok(Some((objects, count + 1)))
}

pub(super) fn verify_cost_object_refusal(
    recipient: &vizier_magic::PlayerView,
    pack: &vizier_magic::CardPack,
    payment: &VisibleManaPaymentDecision,
    action: &ActionStep,
) -> Result<()> {
    if cost_objects_offered(recipient, pack, payment, action)? {
        return Err(ComplianceError::invalid(format!(
            "cost objects were offered: {}",
            action.text
        )));
    }
    Ok(())
}

pub(crate) fn cost_object_refusal(
    recipient: &vizier_magic::PlayerView,
    pack: &vizier_magic::CardPack,
    step: &ActionStep,
) -> Result<Option<bool>> {
    let Some(payment) =
        recipient.view().payment.as_ref().filter(|payment| {
            payment.subject.0 == step.bot as u32 && !payment.sacrifices.is_empty()
        })
    else {
        return Ok(None);
    };
    cost_objects_offered(recipient, pack, payment, step).map(Some)
}

fn cost_objects_offered(
    recipient: &vizier_magic::PlayerView,
    pack: &vizier_magic::CardPack,
    payment: &VisibleManaPaymentDecision,
    action: &ActionStep,
) -> Result<bool> {
    let names = action.positional().collect::<Vec<_>>();
    if names.is_empty() && !action.text.contains('(') {
        return Ok(true);
    }
    let objects = match sacrifice_offers(recipient, pack, payment, &names) {
        Ok(objects) => objects,
        Err(error) if error.kind() == vizier_compliance::ComplianceErrorKind::Invalid => {
            return Ok(false);
        }
        Err(error) => return Err(error),
    };
    let ids = objects.iter().map(|&(_, id)| id).collect::<Vec<_>>();
    match inspect_payment_prefix(recipient, pack, &ids) {
        Ok(quote) => Ok(quote.additional_costs_complete),
        Err(SimulationError::InvalidAction) => Ok(false),
        Err(error) => Err(ComplianceError::unsupported(format!(
            "cost selection quote: {error:?}"
        ))),
    }
}

fn unpayable_waterbend(
    recipient: &vizier_magic::PlayerView,
) -> Option<&VisibleManaPaymentDecision> {
    let graph = recipient.recipient().graph();
    let pending = graph.pending_payment.as_ref()?;
    let payment = recipient.view().payment.as_ref()?;
    let player = graph
        .players
        .iter()
        .find(|player| player.id == payment.subject)?;
    // A payment instruction of a resolving program is offered only when the
    // payer can pay, so only an unpayable waterbend matches here.
    if !pending.instruction_payment
        || !payment.cancelable
        || player.unlimited_mana
        || !pending.selected_sources.is_empty()
        || !pending.selected_special_sources.is_empty()
        || !pending.offered_special_sources.is_empty()
        || !payment
            .sources
            .iter()
            .all(|source| source.ability == "Tap artifact or creature for waterbend")
    {
        return None;
    }
    let [requirement] = payment.remaining.as_slice() else {
        return None;
    };
    if requirement.kind != vizier_magic::VisibleManaRequirementKind::Generic {
        return None;
    }
    // Every helper contributes at most one. Count every offer and floating
    // unit as an upper bound, even if some of them could not coexist.
    let upper = payment.sources.len().saturating_add(payment.floating.len());
    (i64::try_from(upper).ok()? < requirement.amount).then_some(payment)
}

pub(crate) fn decline_unpayable_waterbend(
    scenario: &mut Scenario,
    actor: PlayerId,
) -> Result<bool> {
    let decision = scenario.read_recipient(actor, |recipient| {
        unpayable_waterbend(recipient).map(|payment| {
            (
                payment.subject,
                MagicCommand::ChoosePayment {
                    decision_id: payment.id,
                    decision_revision: payment.revision,
                    choice: ManaPaymentChoice::Cancel,
                },
            )
        })
    })?;
    let Some((subject, command)) = decision else {
        return Ok(false);
    };
    let outcome = scenario
        .clients
        .answer(&mut scenario.engine, actor, subject, command)?;
    choices::post_action(outcome)?;
    Ok(true)
}

pub(crate) fn bare_resolution_cost_available(
    recipient: &vizier_magic::PlayerView,
    pack: &vizier_magic::CardPack,
) -> Result<Option<bool>> {
    if !is_resolution(
        recipient
            .recipient()
            .graph()
            .pending_payment
            .as_ref()
            .map(|pending| pending.subject),
    ) {
        return Ok(None);
    }
    if unpayable_waterbend(recipient).is_some() {
        return Ok(Some(false));
    }
    if let Some(available) = vizier_magic::recipient_cumulative_payment_available(
        pack,
        &recipient
            .recipient()
            .search_request(&RecipientPaymentFactsSource, &[], 1, [0; 32]),
        recipient.view(),
        PaymentPlanningLimits {
            work_per_transition: 4096,
            ..Default::default()
        },
    )
    .map_err(|error| ComplianceError::unsupported(format!("cumulative payment quote: {error:?}")))?
    {
        return Ok(Some(available));
    }
    quote_resolution_cost(recipient, pack, &[]).map(|quote| Some(quote.is_some()))
}

fn quote_resolution_cost(
    recipient: &vizier_magic::PlayerView,
    pack: &vizier_magic::CardPack,
    sources: &[u64],
) -> Result<Option<vizier_magic::RecipientResolutionManaPayment>> {
    vizier_magic::fault_capture::arm();
    let result = quote_recipient_resolution_mana_payment(
        pack,
        &recipient
            .recipient()
            .search_request(&RecipientPaymentFactsSource, &[], 1, [0; 32]),
        recipient.view(),
        sources,
        PaymentPlanningLimits {
            work_per_transition: 4096,
            ..Default::default()
        },
    );
    let notes = vizier_magic::fault_capture::notes();
    vizier_magic::fault_capture::disarm();
    result.map_err(|error| {
        let context = notes
            .subject
            .map_or_else(String::new, |details| format!(" ({details})"));
        ComplianceError::unsupported(format!("staged payment quote: {error:?}{context}"))
    })
}

pub(super) fn staged_resolution_payment(
    recipient: &vizier_magic::PlayerView,
    pack: &vizier_magic::CardPack,
    sources: &[ManaSource],
    refusals: &[(usize, &ActionStep)],
    completion: &ActionStep,
) -> Result<Plan> {
    let ids = sources.iter().map(|source| source.id).collect::<Vec<_>>();
    let quote = |count| quote_resolution_cost(recipient, pack, &ids[..count]);
    let view = recipient.view();
    for &(count, refusal) in refusals {
        let offered = if let Some(x) = refusal.named("X") {
            view.variable.as_ref().is_some_and(|decision| {
                decision.variables.iter().any(|value| {
                    x.parse::<i64>().is_ok_and(|number| {
                        let value_requested = GameInt::new(number);
                        (value.minimum..=value.maximum).contains(&value_requested)
                    })
                })
            })
        } else {
            quote(count)?.is_some()
        };
        if offered {
            return Err(ComplianceError::invalid(format!(
                "payment was offered: {}",
                refusal.text
            )));
        }
    }
    let payment = quote(sources.len())?.ok_or_else(|| {
        ComplianceError::invalid("scripted sources cannot pay the resolution cost")
    })?;
    if let Some(expected) = completion.named("Spend").and_then(spent_kinds) {
        let counts = |kinds: Vec<(ManaKind, i64)>| {
            let mut counts = std::collections::BTreeMap::new();
            for (kind, amount) in kinds {
                *counts.entry(kind).or_insert(0) += amount;
            }
            counts
        };
        if counts(payment.spent) != counts(expected.into_iter().map(|kind| (kind, 1)).collect()) {
            return Err(ComplianceError::unsupported(
                "Vizier's exact payment spends a different combination of colors",
            ));
        }
    }
    Ok(Plan::Scripted(SimulationPaymentSelection {
        floating: payment.floating,
        ..scripted_sources(sources)
    }))
}

pub(super) fn commit_resolution_mana(
    scenario: &mut Scenario,
    actor: PlayerId,
    payment: &VisibleManaPaymentDecision,
    source: &SimulationManaActivation,
) -> Result<MagicOutcome> {
    let object = scenario.bind(actor, source.source.0)?;
    scenario.clients.answer(
        &mut scenario.engine,
        actor,
        payment.subject,
        MagicCommand::ChooseManaAbility {
            decision_id: payment.id,
            decision_revision: payment.revision,
            activation: vizier_magic::ManaAbilityActivation {
                source: object,
                ability_ordinal: source.ordinal,
                mana_kind: source.mana,
                sacrifice: None,
                counters_removed: source.counters_removed,
            },
        },
    )
}
