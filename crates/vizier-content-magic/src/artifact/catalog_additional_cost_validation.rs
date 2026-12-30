//! Validate catalog additional costs without changing their encoding.
use super::{
    AdditionalCostDefinition, ArtifactError, DefinitionCatalog, require_id,
    validate_target_predicate, validate_target_predicate_preserving_subtype_order, validation,
};

/// The costs of one ability. Only an activated ability that is no mana
/// ability pays with cards from the top of the library.
pub(super) fn validate_ability_costs(
    catalog: &DefinitionCatalog,
    ability: &crate::AbilityDefinition,
) -> Result<(), ArtifactError> {
    let activated = ability.kind == crate::AbilityKind::Activated
        && ability
            .activation
            .as_ref()
            .is_some_and(|activation| !activation.is_mana_ability);
    if !activated {
        return validate_additional_costs(catalog, &ability.additional_costs);
    }
    let others: Vec<_> = ability
        .additional_costs
        .iter()
        .filter(|cost| {
            !matches!(
                cost,
                AdditionalCostDefinition::MoveLibraryTop { count: 1.., .. }
            )
        })
        .cloned()
        .collect();
    validate_additional_costs(catalog, &others)
}

pub(super) fn validate_additional_costs(
    catalog: &DefinitionCatalog,
    costs: &[AdditionalCostDefinition],
) -> Result<(), ArtifactError> {
    for cost in costs {
        match cost {
            AdditionalCostDefinition::Counted {
                each,
                amount,
                reduces: _,
            } => {
                validate_counted(catalog, each, *amount)?;
            }
            // Only the validated battlefield activation owner may use this
            // cost until the casting and other consumers have their own proof.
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
                quality,
                or_pay,
                grants_flash,
                hand_only,
                exiled,
            } => {
                let plain = match quality {
                    crate::BeholdQuality::Subtype(subtype) => {
                        require_id(*subtype, catalog.registries.subtypes.entries().len())?;
                        true
                    }
                    // These forms have no other part.
                    crate::BeholdQuality::Creature | crate::BeholdQuality::CreatureOrWarped => {
                        or_pay.is_none() && !*grants_flash && !*hand_only && !*exiled
                    }
                };
                if !plain
                    || *grants_flash && (or_pay.is_some() || *hand_only)
                    || *exiled && (or_pay.is_some() || *grants_flash || *hand_only)
                {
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
            AdditionalCostDefinition::RemoveCountersExact {
                predicate,
                count: 1..,
                ..
            }
            | AdditionalCostDefinition::RemoveCounters { predicate, .. }
            | AdditionalCostDefinition::RemoveAnyCounters {
                predicate,
                count: 1..,
            }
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
            AdditionalCostDefinition::Alternatives {
                permanent,
                discard,
                otherwise,
            } => {
                let offered = usize::from(permanent.is_some())
                    + usize::from(discard.is_some())
                    + usize::from(otherwise.is_some());
                if offered < 2 || (permanent.is_none() && discard.is_none()) {
                    return Err(ArtifactError::InvalidReference);
                }
                match permanent {
                    Some(
                        crate::PermanentAlternative::Sacrifice(predicate)
                        | crate::PermanentAlternative::Tap(predicate),
                    ) => validate_target_predicate(
                        predicate,
                        catalog.registries.card_types.entries().len(),
                        catalog.registries.keywords.entries().len(),
                        catalog.registries.subtypes.entries().len(),
                        catalog.registries.supertypes.entries().len(),
                    )?,
                    Some(crate::PermanentAlternative::Blight(0)) => {
                        return Err(ArtifactError::InvalidReference);
                    }
                    Some(crate::PermanentAlternative::Blight(_)) | None => {}
                }
                if let Some(object) = discard.as_ref().and_then(|discard| discard.object.as_ref()) {
                    super::validate_matching_predicate(
                        &object.predicate,
                        &object.inputs,
                        catalog.registries.subtypes.entries().len(),
                    )?;
                }
                match otherwise {
                    Some(crate::ObjectlessAlternative::Mana(mana))
                        if mana.symbols.is_empty()
                            || mana.symbols.contains(&crate::ManaSymbol::Variable) =>
                    {
                        return Err(ArtifactError::InvalidReference);
                    }
                    Some(crate::ObjectlessAlternative::Life(0)) => {
                        return Err(ArtifactError::InvalidReference);
                    }
                    Some(
                        crate::ObjectlessAlternative::Mana(_)
                        | crate::ObjectlessAlternative::Life(_),
                    )
                    | None => {}
                }
            }
            AdditionalCostDefinition::DiscardMatching { count: 1.., object } => {
                super::validate_matching_predicate(
                    &object.predicate,
                    &object.inputs,
                    catalog.registries.subtypes.entries().len(),
                )?;
            }
            AdditionalCostDefinition::Blight(amount) if *amount > 0 => {}
            AdditionalCostDefinition::BlightX
            | AdditionalCostDefinition::CollectEvidence(_)
            | AdditionalCostDefinition::ExileXCardsFromYourGraveyard
            | AdditionalCostDefinition::DiscardXCards(_)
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
            | AdditionalCostDefinition::PutHandCardOnLibraryTop
            | AdditionalCostDefinition::DiscardLastCardDrawnThisTurn
            | AdditionalCostDefinition::ExileTopCardOfYourGraveyard
            | AdditionalCostDefinition::SacrificeGrantingObject
            | AdditionalCostDefinition::UnattachGrantingObject
            | AdditionalCostDefinition::TapGrantingObject
            | AdditionalCostDefinition::ExileGrantingObject
            | AdditionalCostDefinition::PutOpponentExiledCardIntoGraveyard
            | AdditionalCostDefinition::EachOtherPlayerGainsLife(1..)
            | AdditionalCostDefinition::PutExiledWithSourceIntoGraveyard { .. }
            | AdditionalCostDefinition::GraveyardCardsToLibraryBottom {
                count: 1..,
                source: false,
            }
            | AdditionalCostDefinition::GraveyardCardsToLibraryBottom {
                count: 1,
                source: true,
            }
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
            AdditionalCostDefinition::ExileCardsFromYourGraveyard {
                count, card_types, ..
            } if *count > 0 && card_types.windows(2).all(|pair| pair[0] < pair[1]) => {
                for card_type in card_types {
                    require_id(*card_type, catalog.registries.card_types.entries().len())?;
                }
            }
            AdditionalCostDefinition::ExileTopColoredCardsFromYourGraveyard {
                count,
                color,
                ..
            } => {
                let colored = match color {
                    crate::ManaColor::White
                    | crate::ManaColor::Blue
                    | crate::ManaColor::Black
                    | crate::ManaColor::Red
                    | crate::ManaColor::Green => true,
                    crate::ManaColor::Colorless => false,
                };
                if *count == 0 || !colored {
                    return Err(ArtifactError::InvalidReference);
                }
            }
            AdditionalCostDefinition::ExileTopTypedCardOfYourGraveyard(card_type) => {
                require_id(*card_type, catalog.registries.card_types.entries().len())?;
            }
            AdditionalCostDefinition::DiscardRandomCards(count) if *count > 0 => {}
            AdditionalCostDefinition::PayLife(count)
                if validation::valid_positive_cost_expression(count) => {}
            AdditionalCostDefinition::PayPlayerCounters {
                counter: crate::CounterKind::Energy,
                count,
            } if *count > 0 => {}
            AdditionalCostDefinition::ExileCardFromHand {
                color, count: 1, ..
            } if *color != Some(crate::ManaColor::Colorless) => {}
            AdditionalCostDefinition::DiscardCard { color, .. }
                if *color != crate::ManaColor::Colorless => {}
            AdditionalCostDefinition::RevealCardsFromHand { card, count: 1.. }
                if *card != crate::RevealedCard::Color(crate::ManaColor::Colorless) => {}
            AdditionalCostDefinition::DiscardHand
            | AdditionalCostDefinition::GraveyardCardsToLibraryBottom { .. }
            | AdditionalCostDefinition::MoveLibraryTop { .. }
            | AdditionalCostDefinition::Blight(_)
            | AdditionalCostDefinition::DiscardRandomCards(_)
            | AdditionalCostDefinition::SacrificePermanents { .. }
            | AdditionalCostDefinition::ExileCardsFromYourGraveyard { .. }
            | AdditionalCostDefinition::ExileCardsFromSingleGraveyard { .. }
            | AdditionalCostDefinition::TapPermanentCount { .. }
            | AdditionalCostDefinition::UntapPermanentCount { .. }
            | AdditionalCostDefinition::TapCreaturesTotalPower { .. }
            | AdditionalCostDefinition::GainLife { .. }
            | AdditionalCostDefinition::PayLife(_)
            | AdditionalCostDefinition::PayPlayerCounters { .. }
            | AdditionalCostDefinition::ReturnPermanentsToHand { .. }
            | AdditionalCostDefinition::SacrificePermanentWithManaValue { .. }
            | AdditionalCostDefinition::ExileCardFromHand { .. }
            | AdditionalCostDefinition::RevealCardsFromHand { .. }
            | AdditionalCostDefinition::DiscardPermanentsOfType { .. }
            | AdditionalCostDefinition::DiscardCard { .. }
            | AdditionalCostDefinition::DiscardMatching { .. }
            | AdditionalCostDefinition::RemoveCountersExact { .. }
            | AdditionalCostDefinition::EachOtherPlayerGainsLife(0)
            | AdditionalCostDefinition::RemoveAnyCounters { .. } => {
                return Err(ArtifactError::InvalidReference);
            }
        }
    }
    Ok(())
}

/// A counted cost holds the one-unit form of a part that states a count.
fn validate_counted(
    catalog: &DefinitionCatalog,
    each: &AdditionalCostDefinition,
    amount: crate::CostAmount,
) -> Result<(), ArtifactError> {
    // An optional part is paid as printed; the other amounts replace the
    // count of its one-unit form.
    let holds = match amount {
        crate::CostAmount::ChosenX
        | crate::CostAmount::All
        | crate::CostAmount::HalfLife
        | crate::CostAmount::AnyNumberBesideX => each.with_count(1).as_ref() == Some(each),
        crate::CostAmount::Chosen { least, most } => {
            most.is_none_or(|most| most > 0 && most >= least)
                && each.with_count(1).as_ref() == Some(each)
        }
        crate::CostAmount::Optional => !matches!(each, AdditionalCostDefinition::Counted { .. }),
    };
    if !holds {
        return Err(ArtifactError::InvalidReference);
    }
    validate_additional_costs(catalog, std::slice::from_ref(each))
}

#[cfg(test)]
mod colored_graveyard_tests {
    use super::*;

    #[test]
    fn colored_graveyard_cost_matches_object_count_policy() {
        use crate::{CatalogAssembler, SemanticRegistries, SemanticRegistry};
        use vizier_rules::{RulesetBuilder, SemanticNamespace};
        // No catalog rows are needed for a count and a printed color.
        let ruleset = RulesetBuilder::default().freeze().unwrap();
        let names = std::collections::BTreeSet::new();
        let catalog = CatalogAssembler::new(SemanticRegistries {
            supertypes: SemanticRegistry::from_ruleset(
                &ruleset,
                SemanticNamespace::Supertype,
                &names,
            )
            .unwrap(),
            card_types: SemanticRegistry::from_ruleset(
                &ruleset,
                SemanticNamespace::CardType,
                &names,
            )
            .unwrap(),
            subtypes: SemanticRegistry::from_ruleset(&ruleset, SemanticNamespace::Subtype, &names)
                .unwrap(),
            keywords: SemanticRegistry::from_ruleset(
                &ruleset,
                SemanticNamespace::KeywordAbility,
                &names,
            )
            .unwrap(),
            mechanics: SemanticRegistry::from_ruleset(
                &ruleset,
                SemanticNamespace::Mechanic,
                &names,
            )
            .unwrap(),
            card_names: SemanticRegistry::from_ruleset(
                &ruleset,
                SemanticNamespace::CardName,
                &names,
            )
            .unwrap(),
        })
        .finish()
        .unwrap();
        for count in [0, 1, 3, u16::MAX] {
            let existing = AdditionalCostDefinition::ExileCardsFromYourGraveyard {
                count,
                card_types: Vec::new(),
                exclude_source: false,
            };
            let expected = validate_additional_costs(&catalog, &[existing]).is_ok();
            assert_eq!(expected, count > 0);
            for color in [
                crate::ManaColor::White,
                crate::ManaColor::Blue,
                crate::ManaColor::Black,
                crate::ManaColor::Red,
                crate::ManaColor::Green,
            ] {
                for exclude_source in [false, true] {
                    let cost = AdditionalCostDefinition::ExileTopColoredCardsFromYourGraveyard {
                        count,
                        color,
                        exclude_source,
                    };
                    assert_eq!(
                        validate_additional_costs(&catalog, &[cost]).is_ok(),
                        expected
                    );
                }
            }
        }
        let colorless = AdditionalCostDefinition::ExileTopColoredCardsFromYourGraveyard {
            count: 1,
            color: crate::ManaColor::Colorless,
            exclude_source: false,
        };
        assert!(validate_additional_costs(&catalog, &[colorless]).is_err());
    }
}
