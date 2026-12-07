//! Exercise the published prospective payment path in real-card compliance.

use super::{Boundary, ComplianceError, boundary_error};
use prost::Message;
use std::collections::BTreeMap;
use vizier_core::ObjectId;
use vizier_magic::{
    MagicCommand, MagicEngine, MagicOutcome, MagicView, ManaAbilityActivation, ManaPaymentChoice,
    PaymentPart, PaymentSelection, PendingManaPaymentDecision, SemanticSelectedManaSource,
    SimulationAction, SimulationActionKind, SimulationPaymentSelection, ViewerProjection,
    VisibleManaPaymentDecision,
};
use vizier_protocol::vizier::{core::v1 as core, mtg::v2 as mtg};

impl Boundary {
    pub(in crate::execute) fn prospective_payment_sources(
        &mut self,
        engine: &MagicEngine,
        pending: &PendingManaPaymentDecision,
        selected: &PaymentSelection,
        source: ObjectId,
    ) -> Result<Vec<ManaAbilityActivation>, ComplianceError> {
        if self.projections.is_empty() {
            return Ok(native_sources(engine, selected, source));
        }
        let views = self.observe(engine)?;
        let view = views
            .get(&pending.authority)
            .ok_or_else(|| ComplianceError::fault("missing payment view"))?;
        let payment = view
            .view()
            .payment
            .as_ref()
            .ok_or_else(|| ComplianceError::fault("missing payment offer"))?;
        let projection = self
            .projections
            .get_mut(&pending.authority)
            .ok_or_else(|| ComplianceError::fault("missing payment projection"))?;
        let Some(handle) = projection.issued_handle(source) else {
            return Ok(Vec::new());
        };
        let bound = engine
            .player_view_action_for_command(
                projection,
                pending.authority,
                &MagicCommand::ChoosePayment {
                    decision_id: pending.id,
                    decision_revision: pending.expected_revision,
                    choice: ManaPaymentChoice::Pay(selected.clone()),
                },
            )
            .map_err(|error| boundary_error("prospective prefix binding", error, None))?;
        let SimulationActionKind::Pay(selected) = bound.kind else {
            return Err(ComplianceError::fault("expected a payment action"));
        };
        let prefix = draft(payment, &selected)?;
        let facts = vizier_magic::RecipientPaymentFactsSource;
        let quote = vizier_magic::prepare_recipient_payment_prefix_with_prospective(
            engine.card_pack(),
            &view.recipient().search_request(&facts, &[], 1, [0; 32]),
            view.view(),
            &prefix.issued,
            &prefix.counters,
            &prefix.prospective,
            vizier_magic::PaymentPlanningLimits {
                outcome_scope: vizier_magic::PaymentOutcomeScope::CostBoundary,
                ..vizier_magic::PaymentPlanningLimits::default()
            },
        )
        .map_err(|error| boundary_error("prospective payment quote", error, None))?;
        Ok(quote
            .prospective
            .into_iter()
            .filter(|pick| pick.source.source.0 == handle && pick.quote.is_ok())
            .map(|pick| ManaAbilityActivation {
                source,
                ability_ordinal: pick.source.ability_ordinal,
                mana_kind: pick.source.mana_kind,
                sacrifice: None,
                counters_removed: None,
            })
            .collect())
    }
}

fn native_sources(
    engine: &MagicEngine,
    selected: &PaymentSelection,
    source: ObjectId,
) -> Vec<ManaAbilityActivation> {
    let mut staged = engine.clone();
    let parts = selected
        .sacrifices
        .iter()
        .copied()
        .map(PaymentPart::Sacrifice)
        .chain(
            selected
                .special_sources
                .iter()
                .copied()
                .map(PaymentPart::Special),
        )
        .chain(selected.sources.iter().copied().map(|activation| {
            selected
                .triggered_mana
                .get(&activation.source)
                .map_or(PaymentPart::Source(activation), |accepted| {
                    PaymentPart::SourceWithRewards(activation, accepted.clone())
                })
        }));
    if !parts.into_iter().all(|part| {
        matches!(
            staged.stage_payment_for_fixture(part),
            MagicOutcome::SuspendedPayment(_)
        )
    }) {
        return Vec::new();
    }
    staged
        .pending_payment()
        .into_iter()
        .flat_map(|decision| decision.sources)
        .filter(|offer| {
            offer.source == source && engine.can_prepare_prospective_mana_source(*offer)
        })
        .collect()
}

struct Draft {
    issued: Vec<u64>,
    counters: BTreeMap<u64, u32>,
    prospective: Vec<(u32, SemanticSelectedManaSource)>,
}

fn draft(
    payment: &VisibleManaPaymentDecision,
    selection: &SimulationPaymentSelection,
) -> Result<Draft, ComplianceError> {
    let mut draft = Draft {
        issued: Vec::new(),
        counters: BTreeMap::new(),
        prospective: Vec::new(),
    };
    for (index, source) in selection.sources.iter().enumerate() {
        if let Some(offer) = payment.sources.iter().find(|offer| {
            offer.source == Some(source.source.0)
                && offer.ability_ordinal == source.ordinal
                && offer.mana_kind == source.mana
                && offer.sacrifice == source.sacrifice.map(|target| target.0)
        }) {
            draft.issued.push(offer.id);
            if let Some(count) = source.counters_removed {
                draft.counters.insert(offer.id, count);
            }
        } else {
            draft.prospective.push((
                u32::try_from(index)
                    .map_err(|_| ComplianceError::invalid("payment source position"))?,
                SemanticSelectedManaSource {
                    source: source.source,
                    ability_ordinal: source.ordinal,
                    mana_kind: source.mana,
                    sacrifice: source.sacrifice,
                    counters_removed: source.counters_removed,
                },
            ));
        }
    }
    for effect in &selection.special_sources {
        draft.issued.push(
            payment
                .sources
                .iter()
                .find(|offer| offer.effect_handle == Some(*effect))
                .ok_or_else(|| ComplianceError::invalid("unbound payment effect"))?
                .id,
        );
    }
    for unit in &selection.floating {
        draft.issued.push(
            payment
                .floating
                .iter()
                .find(|offer| offer.unit == *unit && !draft.issued.contains(&offer.id))
                .ok_or_else(|| ComplianceError::invalid("unbound floating mana pick"))?
                .id,
        );
    }
    for sacrifice in &selection.sacrifices {
        draft.issued.push(
            payment
                .sacrifices
                .iter()
                .find(|offer| offer.object == sacrifice.0)
                .ok_or_else(|| ComplianceError::invalid("unbound payment sacrifice"))?
                .id,
        );
    }
    Ok(draft)
}

pub(super) fn verify_dispatch(
    engine: &MagicEngine,
    projection: &ViewerProjection,
    view: &MagicView,
    command: &MagicCommand,
    action: &SimulationAction,
) -> Result<(), ComplianceError> {
    let MagicCommand::ChoosePayment {
        choice: ManaPaymentChoice::Pay(selection),
        ..
    } = command
    else {
        return Ok(());
    };
    if !selection
        .sources
        .iter()
        .copied()
        .any(|source| engine.can_prepare_prospective_mana_source(source))
    {
        return Ok(());
    }
    let payment = view
        .payment
        .as_ref()
        .ok_or_else(|| ComplianceError::fault("missing payment view"))?;
    let SimulationActionKind::Pay(semantic) = &action.kind else {
        return Err(ComplianceError::fault("expected a payment action"));
    };
    let picks = draft(payment, semantic)?;
    if picks.prospective.is_empty() {
        return Ok(());
    }
    let mut issued = selection.clone();
    for (index, _) in picks.prospective.iter().rev() {
        issued.sources.remove(*index as usize);
    }
    let encoded = picks
        .prospective
        .iter()
        .map(|(source_index, source)| {
            vizier_magic_wire::encode_prospective_mana_pick(*source_index, *source)
        })
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| {
            ComplianceError::fault(format!("encode prospective payment: {error:?}"))
        })?;
    let answer = mtg::ManaPaymentDecision {
        decision: Some(core::DecisionId {
            value: payment.id.0,
        }),
        decision_revision: payment.revision.0,
        choice: mtg::PaymentChoiceKind::Pay as i32,
        payment_offer_ids: picks
            .issued
            .into_iter()
            .map(|value| mtg::ManaSourceOfferId { value })
            .collect(),
        prospective_sources: encoded,
        ..Default::default()
    };
    let decoded = mtg::ManaPaymentDecision::decode(answer.encode_to_vec().as_slice())
        .map_err(|error| ComplianceError::fault(format!("decode prospective payment: {error}")))?;
    if decoded != answer {
        return Err(ComplianceError::fault(
            "prospective payment changed during round trip",
        ));
    }
    reject_forged(
        engine,
        projection,
        payment,
        &issued,
        &decoded.prospective_sources,
    )?;
    vizier_magic_wire::bind_prospective_mana_payment(
        engine,
        payment,
        &mut issued,
        decoded.prospective_sources,
        |handle| projection.resolve(handle),
    )
    .map_err(|error| {
        ComplianceError::recipient_rejected(format!("bind prospective payment: {error:?}"))
    })?;
    if issued != *selection {
        return Err(ComplianceError::fault(
            "prospective binding changed the requested payment",
        ));
    }
    Ok(())
}

fn reject_forged(
    engine: &MagicEngine,
    projection: &ViewerProjection,
    payment: &VisibleManaPaymentDecision,
    issued: &PaymentSelection,
    sources: &[mtg::ProspectiveManaSourcePick],
) -> Result<(), ComplianceError> {
    let accepts = |view: &VisibleManaPaymentDecision, draft| {
        let mut selection = issued.clone();
        let accepted = vizier_magic_wire::bind_prospective_mana_payment(
            engine,
            view,
            &mut selection,
            draft,
            |handle| projection.resolve(handle),
        )
        .is_ok();
        accepted || selection != *issued
    };
    let mut wrong_source = sources.to_vec();
    wrong_source[0]
        .activation
        .as_mut()
        .expect("encoded activation")
        .source = Some(core::ViewHandle { value: u64::MAX });
    let mut wrong_ordinal = sources.to_vec();
    wrong_ordinal[0]
        .activation
        .as_mut()
        .expect("encoded activation")
        .ability_ordinal = u32::MAX;
    let mut stale = payment.clone();
    stale.revision = vizier_core::StateRevision(payment.revision.0.saturating_add(1));
    if accepts(payment, wrong_source)
        || accepts(payment, wrong_ordinal)
        || accepts(&stale, sources.to_vec())
    {
        return Err(ComplianceError::fault(
            "accepted a forged prospective mana source",
        ));
    }
    Ok(())
}
