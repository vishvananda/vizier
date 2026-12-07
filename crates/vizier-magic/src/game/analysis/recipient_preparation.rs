//! Per-offer recommendations and standalone previews from one recipient root.
use super::recipient_payment::{
    materialize_position_with, plan_position_with, preview_position_with,
};
use super::recipient_preview_projection::PreviewProjection;
use super::{
    PaymentOutcomeScope, PaymentPlanningLimits, PaymentPosition, PaymentTransition,
    RecipientPaymentReport, SemanticSearchRequest, SimulationAction, SimulationActionKind,
    SimulationError,
};
use crate::{
    ActionOffer, AnalysisHandle, CardPack, ManaAbilityActivation, VisibleActionKind, VisibleMana,
};
use vizier_core::PlayerId;

pub struct RecipientPreparation {
    pub payments: Vec<RecipientPreparedOffer>,
    pub mana: Vec<RecipientPreparedMana>,
}

pub struct RecipientPreparedOffer {
    /// The offered announcement committed without a separate payment decision.
    /// This is affordability evidence, never a synthetic payment command.
    pub announcement_complete: bool,
    pub offer_id: u64,
    pub action: Option<SimulationAction>,
    pub report: Result<RecipientPaymentReport, SimulationError>,
    /// Semantic comparison only, never command authority. None requires user
    /// confirmation; public identity loss cannot fall back to source handles.
    pub comparison_key: Option<vizier_core::Hash256>,
}

pub struct RecipientPreparedMana {
    pub offer_id: u64,
    pub action: SimulationAction,
    pub after: Result<RecipientResourcePreview, SimulationError>,
}

/// Complete visible resource values, not label-derived deltas. Zone membership
/// and permanent status retain the loaded view's recipient object identities.
pub struct RecipientResourcePreview {
    pub players: Vec<RecipientPlayerResources>,
    pub permanents: Vec<RecipientPermanentResources>,
    pub zones: Vec<RecipientZoneResources>,
}
pub struct RecipientPlayerResources {
    pub id: PlayerId,
    pub life: i64,
    pub mana: VisibleMana,
}
pub struct RecipientPermanentResources {
    pub handle: AnalysisHandle,
    pub tapped: bool,
    pub damage: i64,
    pub counters: Vec<(u32, i64)>,
    pub lineage: u64,
    pub definition: crate::VisiblePermanentDefinition,
    pub owner: PlayerId,
    pub controller: PlayerId,
    pub power: Option<i64>,
    pub toughness: Option<i64>,
    pub face_down: bool,
    pub colors: Vec<vizier_content_magic::ManaColor>,
    pub detail: crate::VisiblePermanentDetail,
}
pub struct RecipientCardResources {
    pub handle: AnalysisHandle,
    pub lineage: u64,
    pub definition: vizier_content_magic::CardDefId,
    pub owner: PlayerId,
}
pub struct RecipientZoneResources {
    pub kind: crate::state::ZoneKind,
    pub owner: Option<PlayerId>,
    pub count: u32,
    pub cards: Vec<AnalysisHandle>,
    pub card_faces: Vec<RecipientCardResources>,
}

/// Prepare independent announcements and next mana choices from a staged prefix.
/// A batch with no payment or mana offer needs no root. Otherwise the root is
/// reconstructed once. Production rules execute each fork; a choice, changed
/// actor or exceeded bound is an explicit coverage error.
///
/// # Errors
/// Rejects invalid roots, prefixes, budgets and unbound offered identities.
pub fn prepare_recipient_interactions(
    pack: &CardPack,
    request: &SemanticSearchRequest<'_>,
    view: &crate::MagicView,
    limits: PaymentPlanningLimits,
) -> Result<RecipientPreparation, SimulationError> {
    let offers = &view.actions;
    let variable_quote = view.variable.is_some()
        && matches!(
            request.prefix,
            [SimulationAction {
                kind: SimulationActionKind::ChooseVariables(_),
                ..
            }]
        );
    if offers.len() > 1024
        || !variable_quote
            && request.prefix.iter().any(|action| {
                !matches!(
                    action.kind,
                    SimulationActionKind::ActivateMana { .. }
                        | SimulationActionKind::ActivateSpecialMana(_)
                )
            })
    {
        return Err(SimulationError::InvalidAction);
    }
    if request.graph.cardpack_hash != pack.canonical_hash() {
        return Err(SimulationError::InvalidObservation);
    }
    if !variable_quote
        && view.payment.is_none()
        && !offers.iter().any(|offer| {
            matches!(
                offer.kind,
                VisibleActionKind::CastSpell
                    | VisibleActionKind::PlayBackFace
                    | VisibleActionKind::ActivateAbility
                    | VisibleActionKind::ActivateManaAbility
                    | VisibleActionKind::TakeSpecialAction
            )
        })
    {
        return Ok(RecipientPreparation {
            payments: Vec::new(),
            mana: Vec::new(),
        });
    }
    let mut projection = PreviewProjection::new(view);
    let (position, limits) = match materialize_position_with(pack, request, limits, |position| {
        projection.observe(position)
    }) {
        Ok(root) => root,
        Err(SimulationError::OpaqueCardIdentity)
            if request.prefix.is_empty()
                && limits.outcome_scope == super::PaymentOutcomeScope::CostBoundary
                && request.graph.has_opaque_row() =>
        {
            return unavailable_preparation(view);
        }
        Err(error) => return Err(error),
    };
    let context = position.context()?;
    let root_queries = if view.payment.is_some()
        || offers.iter().any(|offer| {
            matches!(
                offer.kind,
                VisibleActionKind::CastSpell | VisibleActionKind::ActivateAbility
            )
        }) {
        super::recipient_payment::validate_cost_queries(&position, limits.outcome_scope)
    } else {
        Ok(())
    };
    let mut text_cache = vizier_content_magic::RulesTextCache::default();
    let mut result = RecipientPreparation {
        payments: Vec::new(),
        mana: Vec::new(),
    };
    if variable_quote {
        let mut comparison_key = None;
        let report = preview_position_with(position, limits, true, |root, pay, settled| {
            comparison_key = super::recipient_payment_comparison::key(root, pay, settled, view);
        });
        result.payments.push(RecipientPreparedOffer {
            announcement_complete: false,
            offer_id: view
                .variable
                .as_ref()
                .ok_or(SimulationError::InvalidObservation)?
                .id
                .0,
            action: Some(
                request
                    .prefix
                    .first()
                    .ok_or(SimulationError::InvalidAction)?
                    .clone(),
            ),
            report,
            comparison_key,
        });
        return Ok(result);
    }
    if let Some(payment) = &view.payment {
        let mut comparison_key = None;
        let report = root_queries.and_then(|()| {
            plan_position_with(&position, limits, |root, pay, settled| {
                comparison_key = super::recipient_payment_comparison::key(root, pay, settled, view);
            })
        });
        result.payments.push(RecipientPreparedOffer {
            announcement_complete: false,
            offer_id: payment.id.0,
            action: None,
            report,
            comparison_key,
        });
    }
    for offer in offers {
        let Some(kind) = offered_kind(offer)? else {
            continue;
        };
        if let SimulationActionKind::ActivateSpecialMana(handle) = &kind {
            let effect = context.effect(*handle)?;
            if crate::game::life_paid_mana::permission(position.engine(), effect).is_none() {
                continue;
            }
        }
        let action = SimulationAction {
            player: request.graph.viewer,
            kind,
        };
        if matches!(
            action.kind,
            SimulationActionKind::Cast(_)
                | SimulationActionKind::PlayBackFace(_)
                | SimulationActionKind::ActivateAbility { .. }
        ) {
            let mut comparison_key = None;
            let mut announcement_complete = false;
            let report = root_queries
                .and_then(|()| step(&position, &action, limits))
                .and_then(|next| {
                    if next.engine().in_flight.is_none() {
                        // Production execution already committed the announcement.
                        // Do not invent a Pay action or forecast spell resolution.
                        announcement_complete = true;
                        return Ok(RecipientPaymentReport {
                            plan: None,
                            candidates: 1,
                            nodes: 1,
                            truncated: false,
                        });
                    }
                    preview_position_with(next, limits, true, |root, pay, settled| {
                        comparison_key =
                            super::recipient_payment_comparison::key(root, pay, settled, view);
                    })
                });
            result.payments.push(RecipientPreparedOffer {
                announcement_complete,
                offer_id: offer.id,
                action: Some(action),
                report,
                comparison_key,
            });
        } else {
            let offer_queries = match &action.kind {
                SimulationActionKind::ActivateMana {
                    source,
                    ordinal,
                    mana,
                    ..
                } if limits.outcome_scope == PaymentOutcomeScope::CostBoundary => position
                    .engine()
                    .validate_recipient_mana_activation_query(ManaAbilityActivation {
                        source: context.object(*source)?,
                        ability_ordinal: *ordinal,
                        mana_kind: *mana,
                        sacrifice: None,
                        counters_removed: None,
                    }),
                SimulationActionKind::ActivateSpecialMana(_)
                    if limits.outcome_scope == PaymentOutcomeScope::CostBoundary =>
                {
                    Ok(())
                }
                _ => root_queries,
            };
            let after = offer_queries
                .and_then(|()| step(&position, &action, limits))
                .and_then(|next| {
                    if !position.kept_priority_in(&next) {
                        return Err(SimulationError::InvalidAction);
                    }
                    resources(&next, projection.fork()?, &mut text_cache)
                });
            result.mana.push(RecipientPreparedMana {
                offer_id: offer.id,
                action,
                after,
            });
        }
    }
    Ok(result)
}

/// The hidden face prevents construction of an exact cost world. Keep the
/// issued actions available for manual dispatch without claiming a quote.
fn unavailable_preparation(
    view: &crate::MagicView,
) -> Result<RecipientPreparation, SimulationError> {
    let mut result = RecipientPreparation {
        payments: Vec::new(),
        mana: Vec::new(),
    };
    if let Some(payment) = &view.payment {
        result.payments.push(RecipientPreparedOffer {
            announcement_complete: false,
            offer_id: payment.id.0,
            action: None,
            report: Err(SimulationError::OpaqueCardIdentity),
            comparison_key: None,
        });
    }
    for offer in &view.actions {
        let Some(kind) = offered_kind(offer)? else {
            continue;
        };
        let action = SimulationAction {
            player: view.viewer,
            kind,
        };
        if matches!(
            action.kind,
            SimulationActionKind::Cast(_)
                | SimulationActionKind::PlayBackFace(_)
                | SimulationActionKind::ActivateAbility { .. }
        ) {
            result.payments.push(RecipientPreparedOffer {
                announcement_complete: false,
                offer_id: offer.id,
                action: Some(action),
                report: Err(SimulationError::OpaqueCardIdentity),
                comparison_key: None,
            });
        } else {
            result.mana.push(RecipientPreparedMana {
                offer_id: offer.id,
                action,
                after: Err(SimulationError::OpaqueCardIdentity),
            });
        }
    }
    Ok(result)
}

fn offered_kind(offer: &ActionOffer) -> Result<Option<SimulationActionKind>, SimulationError> {
    Ok(Some(match offer.kind {
        VisibleActionKind::CastSpell => SimulationActionKind::Cast(source(offer)?),
        VisibleActionKind::PlayBackFace => SimulationActionKind::PlayBackFace(source(offer)?),
        VisibleActionKind::ActivateAbility => SimulationActionKind::ActivateAbility {
            source: source(offer)?,
            ordinal: ordinal(offer)?,
        },
        VisibleActionKind::ActivateManaAbility => SimulationActionKind::ActivateMana {
            source: source(offer)?,
            ordinal: ordinal(offer)?,
            mana: offer.mana_kind,
            accepted: None,
        },
        VisibleActionKind::TakeSpecialAction => SimulationActionKind::ActivateSpecialMana(
            offer.effect_handle.ok_or(SimulationError::InvalidAction)?,
        ),
        _ => return Ok(None),
    }))
}

fn source(offer: &ActionOffer) -> Result<AnalysisHandle, SimulationError> {
    offer
        .source
        .map(AnalysisHandle)
        .ok_or(SimulationError::InvalidAction)
}
fn ordinal(offer: &ActionOffer) -> Result<u32, SimulationError> {
    offer.ability_ordinal.ok_or(SimulationError::InvalidAction)
}
fn step(
    position: &PaymentPosition,
    action: &SimulationAction,
    limits: PaymentPlanningLimits,
) -> Result<PaymentPosition, SimulationError> {
    if limits
        .deadline
        .is_some_and(crate::bot_search::Deadline::passed)
    {
        return Err(SimulationError::WorkBudget);
    }
    match position.fork_after(action, limits.work_per_transition)? {
        PaymentTransition::Complete { position, .. } => Ok(position),
        PaymentTransition::Illegal { .. } => Err(SimulationError::InvalidAction),
        PaymentTransition::WorkLimit { .. } => Err(SimulationError::WorkBudget),
    }
}
pub(super) fn resources(
    position: &PaymentPosition,
    projection: crate::ViewerProjection,
    text_cache: &mut vizier_content_magic::RulesTextCache,
) -> Result<RecipientResourcePreview, SimulationError> {
    let context = position.preview_context(projection)?;
    let view = &context.view;
    let recipes = context.preview_text(position.engine())?;
    Ok(RecipientResourcePreview {
        players: view
            .players
            .iter()
            .map(|player| RecipientPlayerResources {
                id: player.id,
                life: player.life,
                mana: player.mana,
            })
            .collect(),
        permanents: view
            .battlefield
            .iter()
            .map(|row| {
                let mut detail = view
                    .permanent_details
                    .iter()
                    .find(|detail| detail.handle == row.handle)
                    .cloned()
                    .ok_or(SimulationError::IncompleteKnowledge)?;
                detail.handle = context.handle(row.handle)?.0;
                detail.attachments = detail
                    .attachments
                    .iter()
                    .map(|handle| context.handle(*handle).map(|handle| handle.0))
                    .collect::<Result<_, _>>()?;
                if let Some(recipe) = recipes.get(&row.handle) {
                    if text_cache.len() >= 256 {
                        *text_cache = vizier_content_magic::RulesTextCache::default();
                    }
                    (detail.rules_text, detail.rules_text_complete) = recipe.render_with(
                        position.engine().pack.catalog(),
                        position.engine().pack.canonical_hash(),
                        text_cache,
                    );
                }
                Ok(RecipientPermanentResources {
                    handle: context.handle(row.handle)?,
                    tapped: row.tapped,
                    damage: row.damage,
                    counters: detail
                        .counters
                        .iter()
                        .map(|counter| (counter.kind, counter.amount))
                        .collect(),
                    lineage: row.lineage,
                    definition: row.definition,
                    owner: row.owner,
                    controller: row.controller,
                    power: row.power,
                    toughness: row.toughness,
                    face_down: row.face_down,
                    colors: row.colors.clone(),
                    detail,
                })
            })
            .collect::<Result<_, SimulationError>>()?,
        zones: view
            .zones
            .iter()
            .map(|zone| {
                Ok(RecipientZoneResources {
                    kind: zone.kind,
                    owner: zone.owner,
                    count: zone.count,
                    cards: zone
                        .cards
                        .iter()
                        .map(|card| context.handle(card.handle))
                        .collect::<Result<_, SimulationError>>()?,
                    card_faces: zone
                        .cards
                        .iter()
                        .map(|card| {
                            Ok(RecipientCardResources {
                                handle: context.handle(card.handle)?,
                                lineage: card.lineage,
                                definition: card.definition,
                                owner: card.owner,
                            })
                        })
                        .collect::<Result<_, SimulationError>>()?,
                })
            })
            .collect::<Result<_, SimulationError>>()?,
    })
}
