//! Bind a cast’s initial payment elections and announced mana.
use super::{
    ActionStep, ComplianceError, DeclaredMana, LifeElection, ManaKind, ManaPaymentChoice,
    PaymentSelection, PlayerId, RecipientPaymentFactsSource, Result, Scenario, ScriptStep,
    ScriptVerb, SemanticPendingSubject, SimulationPaymentSelection, VisibleManaPaymentDecision,
    choices, exact_plan, inline_election, mana_kind, quote_restricted_mana_conversions,
    quote_scripted_payment, spend_floating,
};

pub(crate) fn supports(step: &ActionStep) -> bool {
    step.arguments.is_empty()
        || step.arguments.len() == 1
            && (step
                .named("X")
                .is_some_and(|value| value.parse::<u32>().is_ok())
                || step.named("Spend").and_then(spent_kinds).is_some()
                || step.named("Convoke").is_some()
                || step
                    .named("Times")
                    .is_some_and(|value| value.parse::<u32>().is_ok_and(|value| value > 0)))
}

pub(crate) fn supports_inline(step: &ActionStep) -> bool {
    if let Some(count) = step.named("Delve") {
        return step.verb == ScriptVerb::Cast
            && count.parse::<usize>().is_ok_and(|count| count <= 32)
            && step
                .arguments
                .iter()
                .all(|arg| matches!(arg.key.as_deref(), None | Some("Target" | "Delve")));
    }
    if let Some(tapped) = step.named("Tap") {
        return step.verb == ScriptVerb::Activate
            && !tapped.is_empty()
            && step.arguments.iter().all(|argument| {
                matches!(argument.key.as_deref(), Some("Tap" | "Ability" | "Color"))
            });
    }
    step.named("Spend").is_none_or(|text| {
        declared_mana(text).is_some_and(|payment| {
            step.verb == ScriptVerb::Cast || payment.iter().all(|unit| unit.as_kind.is_none())
        })
    }) && step
        .named("Kicked")
        .is_none_or(|value| inline_election_count(value).is_some())
        && !(step.named("Spend").is_some()
            && (step.named("Sacrifice").is_some() || step.named("Convoke").is_some()))
}

pub(crate) fn inline_election_count(value: &str) -> Option<u16> {
    value
        .parse::<u16>()
        .ok()
        .filter(|&count| count <= vizier_rules::MAXIMUM_BOUNDED_ITEMS)
}

pub(super) fn spent_kinds(text: &str) -> Option<Vec<ManaKind>> {
    declared_mana(text)?
        .into_iter()
        .map(|unit| (unit.as_kind.is_none() && unit.restriction.is_none()).then_some(unit.kind))
        .collect()
}

pub(super) fn declared_mana(text: &str) -> Option<Vec<DeclaredMana>> {
    let mut words = text
        .split(|c: char| c == ',' || c.is_whitespace())
        .filter(|word| !word.is_empty())
        .peekable();
    let mut result = Vec::new();
    let kind = |word: &str| mana_kind(word.trim_matches(['{', '}']));
    while let Some(word) = words.next() {
        let kind_spent = kind(word)?;
        let as_kind = if words
            .next_if(|word| word.eq_ignore_ascii_case("as"))
            .is_some()
        {
            Some(kind(words.next()?)?)
        } else {
            None
        };
        let restriction = [
            "Abilities",
            "ArtifactSpells",
            "CreatureSpells",
            "CumulativeUpkeep",
            "NotNonartifactSpells",
        ]
        .into_iter()
        .find(|label| {
            words
                .peek()
                .is_some_and(|word| word.eq_ignore_ascii_case(label))
        });
        if restriction.is_some() {
            words.next();
        }
        result.push(DeclaredMana {
            kind: kind_spent,
            as_kind,
            restriction,
        });
    }
    Some(result)
}

pub(super) fn spend_announced_mana(
    scenario: &mut Scenario,
    actor: PlayerId,
    declaration: &[DeclaredMana],
) -> Result<()> {
    use vizier_magic::state::{Color, CostComponentKind, ManaRequirement};

    let needs_assignment = declaration.iter().any(|mana| mana.as_kind.is_some());
    let pack = scenario.engine.card_pack().clone();
    let (choice, lineage, conversions, menu) = scenario.read_recipient(actor, |recipient| {
        let view = recipient.view();
        let graph = recipient.recipient().graph();
        let payment = view.payment.as_ref().ok_or_else(|| {
            ComplianceError::unsupported("named mana did not reach a payment decision")
        })?;
        let lineage = needs_assignment
            .then(|| pending_cast_lineage(recipient))
            .transpose()?;
        let conversions = if needs_assignment {
            quote_restricted_mana_conversions(
                &pack,
                &recipient.recipient().search_request(
                    &RecipientPaymentFactsSource,
                    &[],
                    1,
                    [0; 32],
                ),
            )
            .map_err(|error| {
                ComplianceError::unsupported(format!("named mana conversion: {error:?}"))
            })?
        } else {
            Default::default()
        };
        let mut selection =
            spend_floating(&pack, &graph.players, payment.subject, payment, declaration)?;
        let menu = if needs_assignment {
            crate::floating_assignment::select(
                recipient,
                &pack,
                &mut selection,
                declaration.iter().map(|mana| (mana.kind, mana.as_kind)),
            )?
        } else {
            None
        };
        let remaining = payment
            .remaining
            .iter()
            .try_fold(0_i64, |sum, requirement| {
                sum.checked_add(requirement.amount)
            });
        if !needs_assignment
            && remaining.is_some_and(|total| total > selection.floating.len() as i64)
        {
            // Cantrip spends the named mana first and then assigns the rest
            // from the pool. Keep every named pick fixed for the recipient's quote.
            let mut picks = Vec::new();
            for unit in &selection.floating {
                let offer = payment
                    .floating
                    .iter()
                    .find(|offer| offer.unit == *unit && !picks.contains(&offer.id))
                    .ok_or_else(|| ComplianceError::fault("missing selected floating mana"))?;
                picks.push(offer.id);
            }
            if let Some(plan) = quote_scripted_payment(recipient, &pack, view, &picks)?
                && plan
                    == (SimulationPaymentSelection {
                        floating: plan.floating.clone(),
                        ..Default::default()
                    })
            {
                selection.floating = plan.floating;
            }
        }
        Ok((
            ManaPaymentChoice::Pay(selection),
            lineage,
            conversions,
            menu,
        ))
    })??;
    inline_election(scenario, actor, choice)?;
    scenario.mana_assignment_menu = menu.map(|menu| (actor, menu));
    let Some(lineage) = lineage else {
        return Ok(());
    };
    let assigned = scenario
        .read_recipient(actor, |recipient| {
            let record = paid_cast_cost(recipient, lineage)?;
            let cost = record.locked.as_ref()?;
            let mut assigned = std::collections::BTreeMap::<_, i64>::new();
            for line in &record.payment.payments {
                let component = cost
                    .components
                    .iter()
                    .find(|component| component.id == line.requirement)?;
                let requirement = match component.kind {
                    CostComponentKind::Mana(ManaRequirement::Colored(color, _)) => {
                        Some(match color {
                            Color::White => ManaKind::White,
                            Color::Blue => ManaKind::Blue,
                            Color::Black => ManaKind::Black,
                            Color::Red => ManaKind::Red,
                            Color::Green => ManaKind::Green,
                        })
                    }
                    CostComponentKind::Mana(ManaRequirement::Colorless(_)) => {
                        Some(ManaKind::Colorless)
                    }
                    CostComponentKind::Mana(ManaRequirement::Generic(_)) => {
                        conversions.get(&(component.id, line.kind)).copied()
                    }
                    _ => None,
                };
                if let Some(required) = requirement.filter(|required| *required != line.kind) {
                    *assigned.entry((line.kind, required)).or_default() += line.amount.get();
                }
            }
            Some(assigned)
        })?
        .ok_or_else(|| {
            ComplianceError::unsupported("named mana assignment has no visible payment record")
        })?;
    let mut expected = std::collections::BTreeMap::<_, i64>::new();
    for mana in declaration {
        if let Some(required) = mana.as_kind.filter(|required| *required != mana.kind) {
            *expected.entry((mana.kind, required)).or_default() += 1;
        }
    }
    if assigned != expected {
        return Err(ComplianceError::invalid(format!(
            "spell payment used mana assignments {assigned:?}, expected {expected:?}",
        )));
    }
    Ok(())
}

pub(super) fn pending_cast_lineage(recipient: &vizier_magic::PlayerView) -> Result<u64> {
    let graph = recipient.recipient().graph();
    let source = match graph
        .pending_payment
        .as_ref()
        .map(|pending| pending.subject)
    {
        Some(
            SemanticPendingSubject::Cast(source)
            | SemanticPendingSubject::CastBack(source)
            | SemanticPendingSubject::CastFace { source, .. },
        ) => source,
        _ => {
            return Err(ComplianceError::unsupported(
                "named mana payment requires a spell cast",
            ));
        }
    };
    recipient
        .view()
        .zones
        .iter()
        .flat_map(|zone| &zone.cards)
        .find(|card| card.handle == source.0)
        .map(|card| card.lineage)
        .ok_or_else(|| {
            ComplianceError::unsupported("spell pending payment is not visible to its payer")
        })
}

pub(super) fn paid_cast_cost(
    recipient: &vizier_magic::PlayerView,
    lineage: u64,
) -> Option<&vizier_magic::SemanticPaidCost> {
    let item = recipient
        .view()
        .stack
        .iter()
        .find(|item| item.lineage == lineage)?;
    recipient
        .recipient()
        .graph()
        .stack
        .iter()
        .find(|entry| entry.object.0 == item.handle)?
        .references
        .paid_cost
        .as_ref()
}

pub(super) enum Election {
    Respond(ManaPaymentChoice),
    KeepBaseCost,
    Phyrexian(LifeElection),
}

fn phyrexian_election(
    recipient: &vizier_magic::PlayerView,
    pack: &vizier_magic::CardPack,
    payment: &VisibleManaPaymentDecision,
    step: &ActionStep,
) -> Option<LifeElection> {
    if !payment.phyrexian_life_available.is_available() || step.arguments.is_empty() {
        return None;
    }
    let graph = recipient.recipient().graph();
    let SemanticPendingSubject::Cast(source) = graph.pending_payment.as_ref()?.subject else {
        return None;
    };
    let card = graph
        .recipient_hand
        .iter()
        .find(|card| card.handle == source)?;
    let face = pack.default_face(card.definition)?;
    let colors = pack
        .catalog()
        .cost(face.mana_cost)?
        .symbols
        .iter()
        .filter_map(|symbol| {
            if let vizier_content_magic::ManaSymbol::Phyrexian(color) = symbol {
                Some(color)
            } else {
                None
            }
        })
        .collect::<Vec<_>>();
    let mut indices = step
        .positional()
        .map(str::parse::<usize>)
        .collect::<std::result::Result<Vec<_>, _>>()
        .ok()?;
    if indices.len() != step.arguments.len() {
        return None;
    }
    indices.sort_unstable();
    if indices.first() == Some(&0)
        || indices.last().is_none_or(|&last| last > colors.len())
        || indices.windows(2).any(|pair| pair[0] == pair[1])
        || indices.len() != colors.len() && colors.windows(2).any(|pair| pair[0] != pair[1])
    {
        return None;
    }
    Some(LifeElection {
        payer: payment.subject,
        authority: payment.authority,
        id: payment.id,
        revision: payment.revision,
        life: u32::try_from(indices.len()).ok()?.checked_mul(2)?,
    })
}

/// The printed threshold, bound to the actual casting proposal.
fn teamwork_threshold(
    recipient: &vizier_magic::PlayerView,
    pack: &vizier_magic::CardPack,
    subject: SemanticPendingSubject,
) -> Option<u16> {
    let SemanticPendingSubject::Cast(object) = subject else {
        return None;
    };
    let hand = &recipient.recipient().graph().recipient_hand;
    let card = hand.iter().find(|card| card.handle == object)?.definition;
    pack.abilities(card)
        .iter()
        .flat_map(|ability| &ability.programs.continuous)
        .filter_map(|program| pack.catalog().program(*program))
        .find_map(vizier_content_magic::decode_teamwork)
}

fn teamwork_answer(step: &ActionStep, threshold: u16) -> Option<bool> {
    if step.verb != ScriptVerb::Modes || step.arguments.len() != 1 {
        return None;
    }
    let label = step.positional().next()?;
    if label.eq_ignore_ascii_case("Cast without teamwork") {
        return Some(false);
    }
    let words = label.to_ascii_lowercase();
    (words.strip_prefix("teamwork ")?.parse::<u16>().ok()? == threshold).then_some(true)
}

/// When a cost has no effect on target legality, Vizier can present it
/// after targeting. Preserve the authored election and target together.
pub(crate) fn try_teamwork_after_target(
    scenario: &mut Scenario,
    actor: PlayerId,
    step: &ActionStep,
    next: Option<&ScriptStep>,
) -> Result<Option<usize>> {
    let pack = scenario.engine.card_pack().clone();
    if !scenario.read_recipient(actor, |recipient| {
        let view = recipient.view();
        let graph = recipient.recipient().graph();
        view.decision
            .as_ref()
            .is_some_and(|decision| decision.subject.0 == step.bot as u32)
            && graph
                .pending_targets
                .as_ref()
                .and_then(|pending| teamwork_threshold(recipient, &pack, pending.subject))
                .is_some_and(|threshold| teamwork_answer(step, threshold).is_some())
    })? {
        return Ok(None);
    }
    let Some(ScriptStep::Action(target)) = next.filter(
        |step| matches!(step, ScriptStep::Action(target) if target.verb == ScriptVerb::Target),
    ) else {
        return Err(ComplianceError::unsupported(
            "teamwork requires an adjacent explicit target",
        ));
    };
    if target.bot != step.bot || !choices::try_choice(scenario, actor, Some(target))? {
        return Err(ComplianceError::invalid(
            "scripted teamwork target is not offered",
        ));
    }
    if !try_announced_election(scenario, actor, step)? {
        return Err(ComplianceError::unsupported(
            "targeting did not expose a teamwork election",
        ));
    }
    Ok(Some(1))
}

fn flash_answer(step: &ActionStep) -> Option<bool> {
    let label = step.raw_arguments.trim();
    if label.eq_ignore_ascii_case("Flash:") {
        Some(true)
    } else if label.eq_ignore_ascii_case("Cast without flash") {
        Some(false)
    } else {
        None
    }
}

fn flash_cost_ability(
    recipient: &vizier_magic::PlayerView,
    pack: &vizier_magic::CardPack,
    subject: SemanticPendingSubject,
) -> Option<vizier_content_magic::AbilityDefId> {
    use vizier_content_magic::AdditionalCostDefinition;
    let SemanticPendingSubject::Cast(object) = subject else {
        return None;
    };
    let card = recipient
        .recipient()
        .graph()
        .recipient_hand
        .iter()
        .find(|row| row.handle == object)?;
    let mut abilities = pack
        .default_face(card.definition)?
        .abilities
        .iter()
        .filter(|id| {
            pack.catalog().ability(**id).is_some_and(|ability| {
                ability
                    .additional_costs
                    .iter()
                    .any(|cost| matches!(cost, AdditionalCostDefinition::Flash(_)))
            })
        });
    let only = *abilities.next()?;
    abilities.next().is_none().then_some(only)
}

/// Consume an adjacent target before applying the optional timing surcharge.
/// Paying that surcharge has no effect on the spell's target choices.
pub(crate) fn try_flash_after_target(
    scenario: &mut Scenario,
    actor: PlayerId,
    step: &ActionStep,
    next: Option<&ScriptStep>,
) -> Result<Option<usize>> {
    if flash_answer(step).is_none() {
        return Ok(None);
    }
    let pack = scenario.engine.card_pack().clone();
    let forced = scenario.read_recipient(actor, |recipient| {
        let decision = recipient.view().decision.as_ref().filter(|decision| {
            decision.subject.0 == step.bot as u32 && decision.authority == actor
        })?;
        let pending = recipient.recipient().graph().pending_targets.as_ref()?;
        flash_cost_ability(recipient, &pack, pending.subject)?;
        let [group] = decision.groups.as_slice() else {
            return None;
        };
        (group.minimum == 1 && group.maximum == 1 && group.division_total.is_none())
            .then_some(group.candidates.len() == 1)
    })?;
    let Some(forced) = forced else {
        return Ok(None);
    };
    let (target, consumed) = match next {
        Some(ScriptStep::Action(target))
            if target.verb == ScriptVerb::Target && target.bot == step.bot =>
        {
            (Some(target), 1)
        }
        _ if forced => (None, 0),
        _ => return Ok(None),
    };
    if !choices::try_choice(scenario, actor, target)? {
        return Err(ComplianceError::invalid(
            "the paid-flash spell's target is not offered",
        ));
    }
    if !try_announced_election(scenario, actor, step)? {
        return Err(ComplianceError::unsupported(
            "targeting did not expose the pending flash payment election",
        ));
    }
    Ok(Some(consumed))
}

pub(super) fn conspire_offer(
    pack: &vizier_magic::CardPack,
    payment: &VisibleManaPaymentDecision,
    step: &ActionStep,
) -> Option<vizier_content_magic::AbilityDefId> {
    use vizier_content_magic::TriggerCapture;
    if step.verb != ScriptVerb::Modes || step.bot as u32 != payment.subject.0 {
        return None;
    }
    let [ability] = payment.replicate_available.as_slice() else {
        return None;
    };
    (pack.catalog().ability(*ability)?.trigger.as_ref()?.captures == [TriggerCapture::ConspirePaid])
        .then_some(*ability)
}

pub(crate) fn conspire_refusal(
    scenario: &mut Scenario,
    actor: PlayerId,
    step: &ActionStep,
) -> Result<Option<bool>> {
    if !step.raw_arguments.trim().eq_ignore_ascii_case("Conspire:") {
        return Ok(None);
    }
    let pack = scenario.engine.card_pack().clone();
    let offer = scenario.read_recipient(actor, |recipient| {
        let payment = recipient.view().payment.as_ref()?;
        conspire_offer(&pack, payment, step)
    })?;
    let Some(ability) = offer else {
        return Ok(None);
    };
    let mut probe = choices::probe_fork(scenario)?;
    inline_election(&mut probe, actor, ManaPaymentChoice::Replicate { ability })?;
    probe.read_recipient(actor, |recipient| {
        let view = recipient.view();
        let Some(payment) = view.payment.as_ref() else {
            return Ok(None);
        };
        let mut taps = payment
            .sacrifices
            .iter()
            .filter(|offer| offer.label == "Tap")
            .map(|offer| (offer.object, offer.id))
            .collect::<Vec<_>>();
        taps.sort_unstable();
        taps.dedup_by_key(|(object, _)| *object);
        if taps.len() < 2 {
            return Ok(Some(false));
        }
        if taps.len() > 16 {
            return Err(ComplianceError::unsupported(
                "too many Conspire tap choices",
            ));
        }
        for (index, &first) in taps.iter().enumerate() {
            for &second in &taps[index + 1..] {
                if exact_plan(recipient, &pack, view, &[], &[first, second])?.is_some() {
                    return Ok(Some(true));
                }
            }
        }
        Ok(None)
    })?
}

pub(super) fn announced_election(
    recipient: &vizier_magic::PlayerView,
    pack: &vizier_magic::CardPack,
    payment: &VisibleManaPaymentDecision,
    step: &ActionStep,
) -> Option<Election> {
    if step.verb != ScriptVerb::Modes || step.bot as u32 != payment.subject.0 {
        return None;
    }
    if payment.teamwork_available.is_available()
        && let Some(subject) = recipient
            .recipient()
            .graph()
            .pending_payment
            .as_ref()
            .map(|pending| pending.subject)
        && let Some(threshold) = teamwork_threshold(recipient, pack, subject)
        && let Some(pay) = teamwork_answer(step, threshold)
    {
        return Some(if pay {
            Election::Respond(ManaPaymentChoice::Teamwork)
        } else if payment.teamwork_available.precedes_targets() {
            Election::Respond(ManaPaymentChoice::Pay(PaymentSelection::default()))
        } else {
            Election::KeepBaseCost
        });
    }
    if let Some(pay) = flash_answer(step)
        && let Some(pending) = &recipient.recipient().graph().pending_payment
        && let Some(ability) = flash_cost_ability(recipient, pack, pending.subject)
        && payment.replicate_available.contains(&ability)
    {
        return Some(if pay {
            Election::Respond(ManaPaymentChoice::Replicate { ability })
        } else {
            Election::KeepBaseCost
        });
    }
    let label = step.raw_arguments.trim();
    if let Some(ability) = conspire_offer(pack, payment, step) {
        if label.eq_ignore_ascii_case("Conspire:") {
            return Some(Election::Respond(ManaPaymentChoice::Replicate { ability }));
        }
        if label.eq_ignore_ascii_case("Cast without conspire")
            || label == "1"
                && !payment.kicker_available
                && !payment.teamwork_available.is_available()
                && !payment.buyback_available.is_available()
                && !payment.bargain_available.is_available()
                && !payment.phyrexian_life_available.is_available()
        {
            return Some(Election::KeepBaseCost);
        }
    }
    if label.eq_ignore_ascii_case("Bargain:") && payment.bargain_available.is_available() {
        return Some(Election::Respond(ManaPaymentChoice::Bargain));
    }
    if label.eq_ignore_ascii_case("Buyback:") && payment.buyback_available.is_available() {
        return Some(Election::Respond(ManaPaymentChoice::Buyback));
    }
    if label.is_empty() && payment.phyrexian_life_available.is_available()
        || label.eq_ignore_ascii_case("Cast without") && payment.bargain_available.is_available()
    {
        return Some(Election::KeepBaseCost);
    }
    phyrexian_election(recipient, pack, payment, step).map(Election::Phyrexian)
}

pub(crate) fn try_announced_election(
    scenario: &mut Scenario,
    actor: PlayerId,
    step: &ActionStep,
) -> Result<bool> {
    let election = scenario
        .clients
        .read(&scenario.engine, actor, |recipient| {
            let payment = recipient.view().payment.as_ref()?;
            announced_election(recipient, scenario.engine.card_pack(), payment, step)
        })?;
    match election {
        Some(Election::Respond(choice)) => inline_election(scenario, actor, choice).map(|()| true),
        // The default elects no life payment and no optional additional cost.
        Some(Election::KeepBaseCost) => Ok(true),
        Some(Election::Phyrexian(election)) => {
            scenario.life_election = Some(election);
            Ok(true)
        }
        None => Ok(false),
    }
}
