//! Validate catalog additional costs without changing their encoding.
use super::{
    AdditionalCostDefinition, ArtifactError, DefinitionCatalog, require_id,
    validate_target_predicate, validate_target_predicate_preserving_subtype_order, validation,
};

pub(super) fn validate_additional_costs(
    catalog: &DefinitionCatalog,
    costs: &[AdditionalCostDefinition],
) -> Result<(), ArtifactError> {
    for cost in costs {
        match cost {
            AdditionalCostDefinition::PutSourceCounters { count, .. } => {
                if *count == 0 {
                    return Err(ArtifactError::InvalidReference);
                }
            }
            AdditionalCostDefinition::SacrificePermanentOrPayMana { predicate, mana } => {
                if mana.symbols.is_empty()
                    || mana.symbols.iter().any(|symbol| {
                        !matches!(
                            symbol,
                            crate::ManaSymbol::Generic(_) | crate::ManaSymbol::Kind(_)
                        )
                    })
                {
                    return Err(ArtifactError::InvalidReference);
                }
                validate_target_predicate(
                    predicate,
                    catalog.registries.card_types.entries().len(),
                    catalog.registries.keywords.entries().len(),
                    catalog.registries.subtypes.entries().len(),
                    catalog.registries.supertypes.entries().len(),
                )?;
            }
            AdditionalCostDefinition::Flash(mana) => {
                if mana.symbols.is_empty() || mana.symbols.contains(&crate::ManaSymbol::Variable) {
                    return Err(ArtifactError::InvalidReference);
                }
            }
            AdditionalCostDefinition::Behold {
                subtype,
                or_pay,
                grants_flash,
            } => {
                require_id(*subtype, catalog.registries.subtypes.entries().len())?;
                if *grants_flash && or_pay.is_some() {
                    return Err(ArtifactError::InvalidReference);
                }
            }
            AdditionalCostDefinition::CraftMaterials(recipe) => {
                if !recipe.valid() {
                    return Err(ArtifactError::InvalidReference);
                }
                for material in &recipe.materials {
                    if let crate::craft::CraftMaterial::Subtype(id) = material {
                        require_id(*id, catalog.registries.subtypes.entries().len())?;
                    }
                }
            }
            AdditionalCostDefinition::RemoveSourceCounters { count, .. } => {
                if !validation::valid_nonnegative_cost_expression(count) {
                    return Err(ArtifactError::InvalidReference);
                }
            }
            AdditionalCostDefinition::RemoveCounters { predicate, .. }
            | AdditionalCostDefinition::SacrificePermanent(predicate)
            | AdditionalCostDefinition::ExilePermanent(predicate)
            | AdditionalCostDefinition::TapPermanent(predicate)
            | AdditionalCostDefinition::SacrificePermanentOrPay { predicate, .. }
            | AdditionalCostDefinition::SacrificeAnyNumber(predicate) => {
                validate_target_predicate(
                    predicate,
                    catalog.registries.card_types.entries().len(),
                    catalog.registries.keywords.entries().len(),
                    catalog.registries.subtypes.entries().len(),
                    catalog.registries.supertypes.entries().len(),
                )?;
            }
            AdditionalCostDefinition::TapPermanentCount { count, predicate }
            | AdditionalCostDefinition::UntapPermanentCount { count, predicate }
                if *count > 0 =>
            {
                validate_target_predicate(
                    predicate,
                    catalog.registries.card_types.entries().len(),
                    catalog.registries.keywords.entries().len(),
                    catalog.registries.subtypes.entries().len(),
                    catalog.registries.supertypes.entries().len(),
                )?;
            }
            AdditionalCostDefinition::TapCreaturesTotalPower {
                minimum_power,
                exclude_source,
            } if *minimum_power > 0 || *exclude_source => {}
            AdditionalCostDefinition::SacrificeAnotherPermanent(predicate) => {
                validate_target_predicate_preserving_subtype_order(
                    predicate,
                    catalog.registries.card_types.entries().len(),
                    catalog.registries.keywords.entries().len(),
                    catalog.registries.subtypes.entries().len(),
                    catalog.registries.supertypes.entries().len(),
                )?;
            }
            AdditionalCostDefinition::SacrificePermanents { predicate, count } if *count > 0 => {
                validate_target_predicate(
                    predicate,
                    catalog.registries.card_types.entries().len(),
                    catalog.registries.keywords.entries().len(),
                    catalog.registries.subtypes.entries().len(),
                    catalog.registries.supertypes.entries().len(),
                )?;
            }
            AdditionalCostDefinition::SacrificePermanentWithManaValue {
                predicate,
                mana_value: count,
            }
            | AdditionalCostDefinition::ReturnPermanentsToHand { predicate, count }
                if validation::valid_nonnegative_cost_expression(count) =>
            {
                validate_target_predicate(
                    predicate,
                    catalog.registries.card_types.entries().len(),
                    catalog.registries.keywords.entries().len(),
                    catalog.registries.subtypes.entries().len(),
                    catalog.registries.supertypes.entries().len(),
                )?;
            }
            AdditionalCostDefinition::Blight(amount) if *amount > 0 => {}

            AdditionalCostDefinition::CollectEvidence(_)
            | AdditionalCostDefinition::ExileXCardsFromYourGraveyard
            | AdditionalCostDefinition::SacrificeArtifactEnchantmentOrToken
            | AdditionalCostDefinition::SacrificeCreaturePowerAtLeast(_)
            | AdditionalCostDefinition::SacrificeAttachedCreature
            | AdditionalCostDefinition::Waterbend(_)
            | AdditionalCostDefinition::ExertSource
            | AdditionalCostDefinition::ReturnUnblockedAttacker
            | AdditionalCostDefinition::ForecastReveal { .. }
            | AdditionalCostDefinition::RevealSourceReturnUnblockedAttacker
            | AdditionalCostDefinition::TapAttachedPermanent
            | AdditionalCostDefinition::DiscardChosenCard
            | AdditionalCostDefinition::DiscardLastCardDrawnThisTurn
            | AdditionalCostDefinition::ExileTopCardOfYourGraveyard
            | AdditionalCostDefinition::GainLife {
                recipient: crate::TargetPredicate::OpponentPlayer,
                amount: crate::NumberExpr::Constant(1..=65_535),
            } => {}
            AdditionalCostDefinition::SacrificeTokenSubtype(subtype) => {
                require_id(*subtype, catalog.registries.subtypes.entries().len())?;
            }
            AdditionalCostDefinition::DiscardPermanentsOfType { count, .. } if *count > 0 => {}
            AdditionalCostDefinition::ExileCardsFromSingleGraveyard { count, card_types }
                if *count > 0
                    && !card_types.is_empty()
                    && card_types.windows(2).all(|pair| pair[0] < pair[1]) =>
            {
                for card_type in card_types {
                    require_id(*card_type, catalog.registries.card_types.entries().len())?;
                }
            }
            AdditionalCostDefinition::ExileCardsFromYourGraveyard { count, .. } if *count > 0 => {}
            AdditionalCostDefinition::DiscardRandomCards(count) if *count > 0 => {}
            AdditionalCostDefinition::PayLife(count)
                if validation::valid_positive_cost_expression(count) => {}
            AdditionalCostDefinition::ExileCardFromHand { color }
            | AdditionalCostDefinition::DiscardCard { color, .. }
                if *color != crate::ManaColor::Colorless => {}
            AdditionalCostDefinition::Blight(_)
            | AdditionalCostDefinition::DiscardRandomCards(_)
            | AdditionalCostDefinition::SacrificePermanents { .. }
            | AdditionalCostDefinition::ExileCardsFromYourGraveyard { .. }
            | AdditionalCostDefinition::ExileCardsFromSingleGraveyard { .. }
            | AdditionalCostDefinition::TapPermanentCount { .. }
            | AdditionalCostDefinition::UntapPermanentCount { .. }
            | AdditionalCostDefinition::TapCreaturesTotalPower { .. }
            | AdditionalCostDefinition::GainLife { .. }
            | AdditionalCostDefinition::PayLife(_)
            | AdditionalCostDefinition::ReturnPermanentsToHand { .. }
            | AdditionalCostDefinition::SacrificePermanentWithManaValue { .. }
            | AdditionalCostDefinition::ExileCardFromHand { .. }
            | AdditionalCostDefinition::DiscardPermanentsOfType { .. }
            | AdditionalCostDefinition::DiscardCard { .. } => {
                return Err(ArtifactError::InvalidReference);
            }
        }
    }
    Ok(())
}
