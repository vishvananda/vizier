//! A pinned payment edge invokes its companion without a historical step capture.
#![forbid(clippy::wildcard_enum_match_arm)]
use vizier_content_magic::{AbilityDefinition, DefinitionCatalog, ResolutionPaymentCost};

pub(super) fn companion(ability: &AbilityDefinition, catalog: &DefinitionCatalog) -> bool {
    catalog
        .intrinsic_abilities(ability.owner)
        .is_some_and(|intrinsic| {
            !intrinsic.contains(&ability.id)
                && intrinsic
                    .iter()
                    .filter_map(|id| catalog.ability(*id))
                    .filter_map(|parent| parent.resolution_payment.as_ref())
                    .any(|payment| match &payment.cost {
                        ResolutionPaymentCost::FixedReflexive {
                            reflexive_ordinal, ..
                        } => {
                            *reflexive_ordinal == ability.ordinal
                                && payment.payer
                                    == vizier_content_magic::TriggerPlayer::AbilityController
                                && payment.effect_on
                                    == vizier_content_magic::ResolutionPaymentOutcome::Paid
                        }
                        ResolutionPaymentCost::PlayerCounters { .. }
                        | ResolutionPaymentCost::Fixed(_)
                        | ResolutionPaymentCost::CostList { .. }
                        | ResolutionPaymentCost::AnyAmount
                        | ResolutionPaymentCost::AnyLife { .. }
                        | ResolutionPaymentCost::DynamicGeneric(_)
                        | ResolutionPaymentCost::SourceCounters { .. }
                        | ResolutionPaymentCost::MoveSelectedPermanents { .. }
                        | ResolutionPaymentCost::MoveSelectedCards { .. }
                        | ResolutionPaymentCost::PerSelectedPermanent { .. }
                        | ResolutionPaymentCost::PerSourceCounter { .. }
                        | ResolutionPaymentCost::SourcePowerLife
                        | ResolutionPaymentCost::PerSourceCounterLife { .. }
                        | ResolutionPaymentCost::PerSourceCounterPlacement { .. }
                        | ResolutionPaymentCost::PerSourceCounterAndLife { .. }
                        | ResolutionPaymentCost::DiscardCards { .. }
                        | ResolutionPaymentCost::MillCards { .. }
                        | ResolutionPaymentCost::FixedPlayerCounters { .. }
                        | ResolutionPaymentCost::Life { .. }
                        | ResolutionPaymentCost::CollectEvidence { .. }
                        | ResolutionPaymentCost::AnteTopCardOfLibrary => false,
                    })
        })
}
