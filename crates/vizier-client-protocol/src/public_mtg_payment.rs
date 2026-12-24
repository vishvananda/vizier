//! Whole-payment answers, including optional cost elections.
#![forbid(clippy::wildcard_enum_match_arm)]
#[allow(
    clippy::wildcard_imports,
    reason = "this private payment validator shares the parent's bounded helpers"
)]
use super::*;

pub(crate) fn validate_payment_answer(value: &mtg::ManaPaymentDecision) -> Result<(), FrameError> {
    positive_u64(
        required(value.decision.as_ref(), "payment.decision")?.value,
        "payment.decision",
    )?;
    positive_u64(value.decision_revision, "payment.revision")?;
    let choice = enum_value::<mtg::PaymentChoiceKind>(value.choice, "payment.choice")?;
    // A payment is made whole; the kinds that paid one part are refused.
    match choice {
        mtg::PaymentChoiceKind::Pay
        | mtg::PaymentChoiceKind::PayPhyrexianLife
        | mtg::PaymentChoiceKind::AutoPay
        | mtg::PaymentChoiceKind::Cancel
        | mtg::PaymentChoiceKind::Bargain
        | mtg::PaymentChoiceKind::Kick
        | mtg::PaymentChoiceKind::KickSecond
        | mtg::PaymentChoiceKind::Replicate
        | mtg::PaymentChoiceKind::Teamwork
        | mtg::PaymentChoiceKind::Buyback
        | mtg::PaymentChoiceKind::Assist
        | mtg::PaymentChoiceKind::Contribute => {}
        mtg::PaymentChoiceKind::Unspecified
        | mtg::PaymentChoiceKind::ActivateSource
        | mtg::PaymentChoiceKind::Commit
        | mtg::PaymentChoiceKind::Sacrifice
        | mtg::PaymentChoiceKind::SpendFloating
        | mtg::PaymentChoiceKind::Splice => {
            return invalid(FrameErrorKind::InvalidShape, "payment.choice");
        }
    }
    if (choice == mtg::PaymentChoiceKind::Assist) != value.assist_player.is_some()
        || (choice == mtg::PaymentChoiceKind::Contribute) != value.assist_amount.is_some()
        || value.assist_amount.is_some_and(|amount| amount < 0)
    {
        return invalid(FrameErrorKind::InvalidShape, "payment.assist");
    }
    if let Some(player) = &value.assist_player {
        positive_u32(player.value, "payment.assist_player")?;
    }
    if (choice == mtg::PaymentChoiceKind::PayPhyrexianLife) != (value.phyrexian_life > 0)
        || !value.phyrexian_life.is_multiple_of(2)
    {
        return invalid(FrameErrorKind::InvalidShape, "payment.phyrexian_life");
    }
    if value
        .payment_offer_ids
        .len()
        .saturating_add(value.prospective_sources.len())
        > MAX_PAYMENT_OFFERS
        || matches!(
            choice,
            mtg::PaymentChoiceKind::Cancel
                | mtg::PaymentChoiceKind::Assist
                | mtg::PaymentChoiceKind::Teamwork
                | mtg::PaymentChoiceKind::Bargain
                | mtg::PaymentChoiceKind::Kick
                | mtg::PaymentChoiceKind::KickSecond
                | mtg::PaymentChoiceKind::Buyback
        ) && !value.payment_offer_ids.is_empty()
    {
        return invalid(FrameErrorKind::InvalidShape, "payment.offers");
    }
    validate_prospective_sources(value, choice)?;
    validate_payment_triggered_mana(value, choice)?;
    bounded(value.counter_payments.len(), "payment.counter_payments")?;
    let mut counter_sources = BTreeSet::new();
    for counters in &value.counter_payments {
        let source = required(counters.source.as_ref(), "payment.counter_payments.source")?;
        if !matches!(
            choice,
            mtg::PaymentChoiceKind::Pay
                | mtg::PaymentChoiceKind::PayPhyrexianLife
                | mtg::PaymentChoiceKind::Contribute
        ) || !value.payment_offer_ids.contains(source)
            || !counter_sources.insert(source.value)
        {
            return invalid(FrameErrorKind::InvalidShape, "payment.counter_payments");
        }
    }
    bounded(
        value.floating_assignments.len(),
        "payment.floating_assignments",
    )?;
    let mut assigned = BTreeSet::new();
    for assignment in &value.floating_assignments {
        let offer = required(
            assignment.floating.as_ref(),
            "payment.floating_assignments.floating",
        )?;
        if !matches!(
            choice,
            mtg::PaymentChoiceKind::Pay | mtg::PaymentChoiceKind::PayPhyrexianLife
        ) || !value.payment_offer_ids.contains(offer)
            || !assigned.insert(offer.value)
        {
            return invalid(FrameErrorKind::InvalidShape, "payment.floating_assignments");
        }
    }
    // A whole Pay may spend one repeatable effect offer more than once (for
    // example Channel). The host checks which offered source can actually be
    // repeated. AutoPay names only sacrifices, which remain distinct.
    let mut seen = std::collections::BTreeSet::new();
    if choice == mtg::PaymentChoiceKind::Replicate {
        if value.payment_offer_ids.len() != 1
            || value.payment_offer_ids[0].value > u64::from(u32::MAX)
        {
            return invalid(FrameErrorKind::InvalidShape, "payment.replicate");
        }
        return Ok(());
    }
    for offer in &value.payment_offer_ids {
        positive_u64(offer.value, "payment.offer")?;
        if choice == mtg::PaymentChoiceKind::AutoPay && !seen.insert(offer.value) {
            return invalid(FrameErrorKind::InvalidShape, "payment.offers");
        }
    }
    Ok(())
}

/// Most offers one payment names: its sources, each floating mana it
/// spends and its sacrifices.
const MAX_PAYMENT_OFFERS: usize = 128;

fn validate_prospective_sources(
    value: &mtg::ManaPaymentDecision,
    choice: mtg::PaymentChoiceKind,
) -> Result<(), FrameError> {
    let drafts = &value.prospective_sources;
    if drafts.is_empty() {
        return Ok(());
    }
    if !matches!(
        choice,
        mtg::PaymentChoiceKind::Pay
            | mtg::PaymentChoiceKind::PayPhyrexianLife
            | mtg::PaymentChoiceKind::Contribute
    ) || !drafts
        .windows(2)
        .all(|pair| pair[0].source_index < pair[1].source_index)
    {
        return invalid(FrameErrorKind::InvalidShape, "payment.prospective_sources");
    }
    let mut sources = BTreeSet::new();
    for draft in drafts {
        let activation = required(
            draft.activation.as_ref(),
            "payment.prospective_sources.activation",
        )?;
        let source = view_handle(
            activation.source.as_ref(),
            "payment.prospective_sources.source",
        )?;
        if draft.source_index == 0
            || draft.source_index as usize >= value.payment_offer_ids.len() + drafts.len()
            || !sources.insert(source)
        {
            return invalid(FrameErrorKind::InvalidShape, "payment.prospective_sources");
        }
        if let Some(kind) = activation.mana_kind
            && enum_value::<mtg::ManaKind>(kind, "payment.prospective_sources.mana_kind")?
                == mtg::ManaKind::Unspecified
        {
            return invalid(
                FrameErrorKind::InvalidShape,
                "payment.prospective_sources.mana_kind",
            );
        }
        validate_triggered_mana(activation.triggered_mana.as_ref())?;
    }
    Ok(())
}

pub(super) fn validate_triggered_mana(
    value: Option<&mtg::ManaTriggeredSelections>,
) -> Result<(), FrameError> {
    let Some(value) = value else {
        return Ok(());
    };
    bounded(value.accepted.len(), "command.mana.triggered")?;
    let mut sources = BTreeSet::new();
    for reward in &value.accepted {
        let source = view_handle(reward.source.as_ref(), "command.mana.triggered.source")?;
        let ability = required(reward.ability.as_ref(), "command.mana.triggered.ability")?.value;
        positive_u32(reward.amount, "command.mana.triggered.amount")?;
        if let Some(kind) = reward.produced_kind
            && enum_value::<mtg::ManaKind>(kind, "command.mana.triggered.produced_kind")?
                == mtg::ManaKind::Unspecified
        {
            return invalid(
                FrameErrorKind::InvalidShape,
                "command.mana.triggered.produced_kind",
            );
        }
        if !sources.insert((source, ability)) {
            return invalid(FrameErrorKind::DuplicateKey, "command.mana.triggered");
        }
    }
    Ok(())
}

fn validate_payment_triggered_mana(
    value: &mtg::ManaPaymentDecision,
    choice: mtg::PaymentChoiceKind,
) -> Result<(), FrameError> {
    bounded(value.triggered_mana.len(), "payment.triggered_mana")?;
    if !value.triggered_mana.is_empty()
        && !matches!(
            choice,
            mtg::PaymentChoiceKind::Pay
                | mtg::PaymentChoiceKind::PayPhyrexianLife
                | mtg::PaymentChoiceKind::Contribute
        )
    {
        return invalid(FrameErrorKind::InvalidShape, "payment.triggered_mana");
    }
    let mut selected = BTreeSet::new();
    for reward in &value.triggered_mana {
        let source = required(reward.source.as_ref(), "payment.triggered_mana.source")?;
        if !value.payment_offer_ids.contains(source) || !selected.insert(source.value) {
            return invalid(
                FrameErrorKind::InvalidShape,
                "payment.triggered_mana.source",
            );
        }
        validate_triggered_mana(Some(required(
            reward.selections.as_ref(),
            "payment.triggered_mana.selections",
        )?))?;
    }
    Ok(())
}

pub(super) fn validate_payment_request(value: &mtg::ManaPaymentRequest) -> Result<(), FrameError> {
    bounded(value.assist_players.len(), "payment.assist_players")?;
    let mut assistants = BTreeSet::new();
    for player in &value.assist_players {
        positive_u32(player.value, "payment.assist_player")?;
        if !assistants.insert(player.value) {
            return invalid(FrameErrorKind::DuplicateKey, "payment.assist_player");
        }
    }
    if value.assist_maximum.is_some_and(|amount| amount <= 0) {
        return invalid(FrameErrorKind::InvalidAmount, "payment.assist_maximum");
    }
    bounded(value.remaining.len(), "payment.remaining")?;
    bounded(value.sources.len(), "payment.sources")?;
    bounded(value.sacrifices.len(), "payment.sacrifices")?;
    bounded(value.suggested_sources.len(), "payment.suggested_sources")?;
    unique_handles(&value.suggested_sources, "payment.suggested_sources")?;
    for requirement in &value.remaining {
        enum_value::<mtg::ManaRequirementKind>(requirement.kind, "payment.requirement.kind")?;
        if requirement.amount <= 0 {
            return invalid(FrameErrorKind::InvalidAmount, "payment.requirement.amount");
        }
    }
    let mut offers = BTreeSet::new();
    for source in &value.sources {
        let id = positive_u64(
            required(source.offer_id.as_ref(), "payment.source.offer_id")?.value,
            "payment.source.offer_id",
        )?;
        if !offers.insert(id) {
            return invalid(FrameErrorKind::DuplicateKey, "payment.source.offer_id");
        }
        if source.source.is_some() {
            view_handle(source.source.as_ref(), "payment.source.handle")?;
        } else {
            text(&source.cost, "payment.source.cost")?;
        }
        if source.sacrifice.is_some() {
            if source.source.is_none() || source.effect_handle.is_some() {
                return invalid(FrameErrorKind::InvalidShape, "payment.source.sacrifice");
            }
            view_handle(source.sacrifice.as_ref(), "payment.source.sacrifice")?;
        }
        let rewards = &source.triggered_mana_options;
        bounded(rewards.len(), "payment.source.triggered_mana")?;
        if !rewards.is_empty() && source.source.is_none() {
            return invalid(
                FrameErrorKind::InvalidShape,
                "payment.source.triggered_mana",
            );
        }
        let mut distinct = BTreeSet::new();
        for reward in rewards {
            let source = view_handle(
                reward.source.as_ref(),
                "payment.source.triggered_mana.source",
            )?;
            let ability = required(
                reward.ability.as_ref(),
                "payment.source.triggered_mana.ability",
            )?
            .value;
            positive_u32(reward.amount, "payment.source.triggered_mana.amount")?;
            if !distinct.insert((source, ability, reward.amount)) {
                return invalid(
                    FrameErrorKind::DuplicateKey,
                    "payment.source.triggered_mana",
                );
            }
        }
        text(&source.ability, "payment.source.ability")?;
        text(&source.output, "payment.source.output")?;
        optional_text(&source.restriction, "payment.source.restriction")?;
        optional_text(&source.cost, "payment.source.cost")?;
        if let Some(kind) = source.mana_kind {
            enum_value::<mtg::ManaKind>(kind, "payment.source.mana_kind")?;
        }
    }
    for sacrifice in &value.sacrifices {
        let id = positive_u64(
            required(sacrifice.offer_id.as_ref(), "payment.sacrifice.offer_id")?.value,
            "payment.sacrifice.offer_id",
        )?;
        if !offers.insert(id) {
            return invalid(FrameErrorKind::DuplicateKey, "payment.sacrifice.offer_id");
        }
        view_handle(sacrifice.object.as_ref(), "payment.sacrifice.object")?;
        text(&sacrifice.label, "payment.sacrifice.label")?;
    }
    helpers::validate_floating_offers(&value.floating, &mut offers)?;
    Ok(())
}
