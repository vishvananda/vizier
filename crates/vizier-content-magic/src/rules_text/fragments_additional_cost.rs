use crate::{DefinitionCatalog, TargetPredicate};

use super::super::token::{NumberStyle, NumberToken, RulesTextErrorKind, RulesTextToken, TermCase};
use super::super::vocabulary::color_name;
use super::{TokenBuilder, indefinite_article, target_phrase};
#[path = "counter_removal_cost_render.rs"]
mod counter_removal;
#[path = "fragments_additional_cost_gain.rs"]
mod gain_life;
#[path = "cost_land_subtype_render.rs"]
mod land_subtype;
#[path = "fragments_additional_cost_return.rs"]
mod return_cost;

pub(super) fn append(
    catalog: &DefinitionCatalog,
    output: &mut TokenBuilder,
    additional_cost: &crate::AdditionalCostDefinition,
) -> Result<(), RulesTextErrorKind> {
    match additional_cost {
        crate::AdditionalCostDefinition::PutSourceCounters { .. } => {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "source counter placement requires an activation source",
            ));
        }
        crate::AdditionalCostDefinition::Flash(mana) => {
            super::super::paid_flash_render::append_cost(output, mana);
        }
        crate::AdditionalCostDefinition::ForecastReveal { creature_word } => {
            output.text(super::super::forecast_render::reveal_cost(*creature_word));
        }
        crate::AdditionalCostDefinition::SacrificeCreaturePowerAtLeast(power) => {
            output.text(format!(
                "Sacrifice a creature with power {power} or greater"
            ));
        }
        crate::AdditionalCostDefinition::SacrificeAttachedCreature => {
            output.text("Sacrifice enchanted creature");
        }
        crate::AdditionalCostDefinition::Waterbend(amount) => {
            output.text(format!("Waterbend {{{amount}}}"));
        }
        cost @ (crate::AdditionalCostDefinition::RemoveSourceCounters { .. }
        | crate::AdditionalCostDefinition::RemoveCounters { .. }) => {
            counter_removal::append(catalog, output, cost)?;
        }
        crate::AdditionalCostDefinition::SacrificeArtifactEnchantmentOrToken => {
            output.text("Sacrifice an artifact, enchantment, or token");
        }
        crate::AdditionalCostDefinition::Behold {
            quality,
            or_pay,
            exiled,
            ..
        } => {
            super::super::behold_render::append_cost(catalog, output, *quality, *or_pay)?;
            if *exiled {
                output.text(" and exile it");
            }
        }
        crate::AdditionalCostDefinition::CraftMaterials(recipe) => output.text(
            super::super::craft_render::material_cost_text(catalog, recipe)?,
        ),
        crate::AdditionalCostDefinition::Blight(amount) => append_blight(output, *amount),
        crate::AdditionalCostDefinition::BlightX => output.text("Blight X"),
        crate::AdditionalCostDefinition::SacrificePermanents { predicate, count } => {
            append_sacrifice_permanents(catalog, output, predicate, *count)?;
        }
        crate::AdditionalCostDefinition::ReturnUnblockedAttacker => {
            output.text("Return an unblocked attacker you control to its owner’s hand");
        }
        crate::AdditionalCostDefinition::RevealSourceReturnUnblockedAttacker => {
            output.text("Reveal this card from your hand, Return an unblocked attacking creature you control to its owner’s hand");
        }
        crate::AdditionalCostDefinition::ReturnPermanentsToHand { predicate, count } => {
            return_cost::append(catalog, output, predicate, count)?;
        }
        crate::AdditionalCostDefinition::SacrificeAnyNumber(predicate) => {
            append_sacrifice_any_number(catalog, output, predicate, true)?;
        }
        crate::AdditionalCostDefinition::CollectEvidence(requirement) => {
            let mut text = requirement.cost_text();
            if let Some(first) = text.get_mut(..1) {
                first.make_ascii_uppercase();
            }
            output.text(text);
        }
        crate::AdditionalCostDefinition::ExileXCardsFromYourGraveyard => {
            output.text("exile X cards from your graveyard");
        }
        crate::AdditionalCostDefinition::Counted {
            each,
            amount: crate::CostAmount::ChosenX,
            reduces: 0,
        } => append_x_cost(catalog, output, each)?,
        crate::AdditionalCostDefinition::DiscardXCards(permanent_type) => {
            output.text("discard X ");
            if let Some(permanent_type) = permanent_type {
                output.text(permanent_type.oracle_name().to_ascii_lowercase());
                output.text(" ");
            }
            output.text("cards");
        }
        crate::AdditionalCostDefinition::ExileCardsFromYourGraveyard {
            count,
            card_types,
            exclude_source,
        } => {
            append_graveyard_exile(output, *count, card_types, *exclude_source);
        }
        crate::AdditionalCostDefinition::ExileCardsFromSingleGraveyard { count, card_types } => {
            output.text("Exile ");
            output.token(RulesTextToken::Number(NumberToken {
                expression: crate::NumberExpr::Constant(i64::from(*count)),
                style: NumberStyle::Word,
            }));
            output.text(" ");
            super::append_card_type_list(output, card_types, "or");
            output.text(" cards from a single graveyard");
        }
        crate::AdditionalCostDefinition::MoveLibraryTop { count, destination } => {
            output.text(match destination {
                crate::LibraryTopDestination::Exile => "Exile the top ",
                crate::LibraryTopDestination::Graveyard => "Mill the top ",
            });
            output.text(count.to_string());
            output.text(" cards of your library");
        }
        crate::AdditionalCostDefinition::PutExiledWithSourceIntoGraveyard { creature } => {
            output.text(if *creature {
                "Put a creature card exiled with this object into its owner's graveyard"
            } else {
                "Put a card exiled with this object into its owner's graveyard"
            });
        }
        crate::AdditionalCostDefinition::PutOpponentExiledCardIntoGraveyard => {
            output.text("Put a card an opponent owns from exile into that player's graveyard");
        }
        crate::AdditionalCostDefinition::SacrificeGrantingObject => {
            output.text("Sacrifice the object that grants this ability");
        }
        crate::AdditionalCostDefinition::TapGrantingObject => {
            output.text("Tap the object that grants this ability");
        }
        crate::AdditionalCostDefinition::ExileGrantingObject => {
            output.text("Exile the object that grants this ability");
        }
        crate::AdditionalCostDefinition::UnattachGrantingObject => {
            output.text("Unattach the object that grants this ability");
        }
        crate::AdditionalCostDefinition::ExileTopCardOfYourGraveyard => {
            output.text("Exile the top card of your graveyard");
        }
        crate::AdditionalCostDefinition::ExileTopTypedCardOfYourGraveyard(card_type) => {
            output.text("Exile the top ");
            super::append_card_type_list(output, &[*card_type], "or");
            output.text(" card of your graveyard");
        }
        crate::AdditionalCostDefinition::ExileTopColoredCardsFromYourGraveyard {
            count,
            color,
            ..
        } => {
            output.text("Exile the top ");
            output.token(RulesTextToken::Number(NumberToken {
                expression: crate::NumberExpr::Constant(i64::from(*count)),
                style: NumberStyle::Word,
            }));
            output.text(" ");
            output.text(color_name(*color));
            output.text(if *count == 1 {
                " card of your graveyard"
            } else {
                " cards of your graveyard"
            });
        }
        crate::AdditionalCostDefinition::GraveyardCardsToLibraryBottom { count, source } => {
            if *source {
                output.text("Put this card from your graveyard on the bottom of your library");
            } else {
                output.text(format!(
                    "Put {count} cards from your graveyard on the bottom of your library"
                ));
            }
        }
        crate::AdditionalCostDefinition::SacrificePermanent(predicate) => {
            append_sacrifice_permanent(catalog, output, predicate)?;
        }
        crate::AdditionalCostDefinition::SacrificePermanentOrPayMana { predicate, mana } => {
            append_sacrifice_permanent(catalog, output, predicate)?;
            output.text(" or pay ");
            output.extend(mana.symbols.iter().cloned().map(RulesTextToken::ManaSymbol));
        }
        crate::AdditionalCostDefinition::SacrificePermanentOrPay { predicate, amount } => {
            append_sacrifice_permanent(catalog, output, predicate)?;
            output.text(format!(" or pay {{{amount}}}"));
        }
        crate::AdditionalCostDefinition::SacrificePermanentWithManaValue {
            predicate,
            mana_value,
        } => {
            output.text("Sacrifice ");
            output.text(indefinite_article(catalog, predicate));
            output.extend(sacrifice_target_phrase(catalog, predicate)?);
            output.text(" with mana value ");
            output.token(RulesTextToken::Number(NumberToken {
                expression: mana_value.clone(),
                style: NumberStyle::Digits,
            }));
        }
        crate::AdditionalCostDefinition::ExilePermanent(predicate) => {
            append_exile_cost(output, catalog, predicate)?;
        }
        crate::AdditionalCostDefinition::SacrificeAnotherPermanent(predicate) => {
            output.text("Sacrifice another ");
            output.extend(target_phrase(
                catalog,
                &crate::TargetGroupDefinition {
                    maximum_source_counter: None,
                    minimum: 1,
                    maximum: 1,
                    predicate: predicate.clone(),
                    distinct: true,
                    chooser: crate::TargetChooser::AbilityController,
                },
            )?);
        }
        crate::AdditionalCostDefinition::TapPermanent(predicate) => {
            append_tap_permanent_cost(output, catalog, predicate)?;
        }
        crate::AdditionalCostDefinition::TapPermanentCount { count, predicate } => {
            append_permanent_tap_count_cost(output, catalog, *count, predicate, true)?;
        }
        crate::AdditionalCostDefinition::UntapPermanentCount { count, predicate } => {
            append_permanent_tap_count_cost(output, catalog, *count, predicate, false)?;
        }
        crate::AdditionalCostDefinition::TapCreaturesTotalPower {
            minimum_power,
            exclude_source,
        } => {
            output.text(if *exclude_source {
                "Tap any number of other creatures you control with total power "
            } else {
                "Tap any number of creatures you control with total power "
            });
            output.token(RulesTextToken::Number(NumberToken {
                expression: crate::NumberExpr::Constant(i64::from(*minimum_power)),
                style: NumberStyle::Digits,
            }));
            output.text(" or more");
        }
        crate::AdditionalCostDefinition::ExertSource => output.text("Exert this creature"),
        crate::AdditionalCostDefinition::TapAttachedPermanent => output.text("Tap enchanted land"),
        crate::AdditionalCostDefinition::DiscardHand => output.text("Discard your hand"),
        crate::AdditionalCostDefinition::EachOtherPlayerGainsLife(amount) => {
            output.text("Have each other player gain ");
            output.text(amount.to_string());
            output.text(" life");
        }
        crate::AdditionalCostDefinition::DiscardChosenCard => output.text("Discard a card"),
        crate::AdditionalCostDefinition::PutHandCardOnLibraryTop => {
            output.text("Put a card from your hand on top of your library");
        }
        crate::AdditionalCostDefinition::DiscardPermanentsOfType {
            count,
            permanent_type,
        } => append_typed_discard(output, *count, *permanent_type),
        // A node-lowered ability prints its display template instead.
        crate::AdditionalCostDefinition::DiscardMatching { .. }
        | crate::AdditionalCostDefinition::Counted { .. }
        | crate::AdditionalCostDefinition::RemoveCountersExact { .. }
        | crate::AdditionalCostDefinition::RemoveAnyCounters { .. }
        | crate::AdditionalCostDefinition::Alternatives { .. } => {
            return Err(crate::RulesTextErrorKind::InvalidProgramShape(
                "object predicate cost",
            ));
        }
        crate::AdditionalCostDefinition::SacrificeTokenSubtype(subtype) => {
            output.text("Sacrifice a ");
            output.token(RulesTextToken::Subtype(*subtype, TermCase::Canonical));
            output.text(" token");
        }
        crate::AdditionalCostDefinition::DiscardLastCardDrawnThisTurn => {
            output.text("Discard the last card you drew this turn");
        }
        crate::AdditionalCostDefinition::DiscardRandomCards(count) => {
            output.text("Discard ");
            if *count == 1 {
                output.text("a card");
            } else {
                output.token(RulesTextToken::Number(NumberToken {
                    expression: crate::NumberExpr::Constant(i64::from(*count)),
                    style: NumberStyle::Word,
                }));
                output.text(" cards");
            }
            output.text(" at random");
        }
        crate::AdditionalCostDefinition::GainLife { recipient, amount } => {
            gain_life::append(output, recipient, amount)?;
        }
        crate::AdditionalCostDefinition::PayPlayerCounters {
            counter: crate::CounterKind::Energy,
            count,
        } => {
            output.text("Pay ");
            output.text("{E}".repeat(usize::from(*count)));
        }
        crate::AdditionalCostDefinition::PayPlayerCounters { .. } => {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "player counter cost",
            ));
        }
        crate::AdditionalCostDefinition::PayLife(count) => {
            output.text("Pay ");
            output.token(RulesTextToken::Number(NumberToken {
                expression: count.clone(),
                style: NumberStyle::Digits,
            }));
            output.text(" life");
        }
        crate::AdditionalCostDefinition::RevealCardsFromHand { card, count } => {
            output.text("Reveal ");
            output.text(count.to_string());
            output.text(" ");
            let power;
            output.text(match card {
                crate::RevealedCard::Color(color) => color_name(*color),
                crate::RevealedCard::Creature => "creature",
                crate::RevealedCard::ColorlessCreature => "colorless creature",
                crate::RevealedCard::Artifact => "artifact",
                crate::RevealedCard::ManaCostWithX => "{X}",
                crate::RevealedCard::CreaturePowerAtLeast(least) => {
                    power = format!("power {least} or greater creature");
                    power.as_str()
                }
                crate::RevealedCard::Any => "of your",
            });
            output.text(" cards from your hand");
        }
        crate::AdditionalCostDefinition::ExileCardFromHand {
            color,
            mana_value_x,
            count: _,
        } => {
            output.text("Exile a ");
            if let Some(color) = color {
                output.text(color_name(*color));
                output.text(" ");
            }
            output.text("card");
            if *mana_value_x {
                output.text(" with mana value X");
            }
            output.text(" from your hand");
        }
        crate::AdditionalCostDefinition::DiscardCard { color, nonmatching } => {
            output.text("Discard a ");
            if *nonmatching {
                output.text("non");
            }
            output.text(color_name(*color));
            output.text(" card");
        }
    }
    Ok(())
}

pub(super) fn append_after_source_sacrifice(
    catalog: &DefinitionCatalog,
    output: &mut TokenBuilder,
    additional_cost: &crate::AdditionalCostDefinition,
) -> Result<bool, RulesTextErrorKind> {
    let crate::AdditionalCostDefinition::SacrificeAnyNumber(predicate) = additional_cost else {
        return Ok(false);
    };
    append_sacrifice_any_number(catalog, output, predicate, false)?;
    Ok(true)
}

pub(super) fn append_activation_cost(
    catalog: &DefinitionCatalog,
    output: &mut TokenBuilder,
    source_disposition: crate::ActivationSourceDisposition,
    separator: &str,
    additional_cost: &crate::AdditionalCostDefinition,
) -> Result<(), RulesTextErrorKind> {
    if source_disposition == crate::ActivationSourceDisposition::Sacrifice
        && matches!(
            additional_cost,
            crate::AdditionalCostDefinition::SacrificeAnyNumber(_)
        )
    {
        output.text(" and ");
        let appended = append_after_source_sacrifice(catalog, output, additional_cost)?;
        debug_assert!(appended);
    } else {
        output.text(separator);
        append(catalog, output, additional_cost)?;
    }
    Ok(())
}

fn append_sacrifice_any_number(
    catalog: &DefinitionCatalog,
    output: &mut TokenBuilder,
    predicate: &TargetPredicate,
    include_verb: bool,
) -> Result<(), RulesTextErrorKind> {
    if include_verb {
        output.text("Sacrifice ");
    }
    output.text("any number of ");
    let target = crate::TargetGroupDefinition {
        maximum_source_counter: None,
        minimum: 0,
        maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
        predicate: predicate.clone(),
        distinct: true,
        chooser: crate::TargetChooser::AbilityController,
    };
    let mut phrase = target_phrase(catalog, &target)?;
    if matches!(
        predicate,
        TargetPredicate::SourceControllerPermanentTypes(_)
    ) {
        let mut plural = Vec::with_capacity(phrase.len().saturating_mul(2));
        for token in phrase.drain(..) {
            let card_type = matches!(&token, RulesTextToken::CardType(_, _));
            plural.push(token);
            if card_type {
                plural.push(RulesTextToken::Text("s".to_owned()));
            }
        }
        phrase = plural;
    }
    output.extend(phrase);
    Ok(())
}

fn append_permanent_tap_count_cost(
    output: &mut TokenBuilder,
    catalog: &DefinitionCatalog,
    count: u16,
    predicate: &TargetPredicate,
    tapped: bool,
) -> Result<(), RulesTextErrorKind> {
    output.text(if tapped { "Tap " } else { "Untap " });
    output.token(RulesTextToken::Number(NumberToken {
        expression: crate::NumberExpr::Constant(i64::from(count)),
        style: NumberStyle::Word,
    }));
    if let TargetPredicate::PermanentCharacteristics {
        required_types,
        required_colors,
        required_supertypes,
        required_subtypes,
        required_keywords,
        excluded_types,
        excluded_colors,
        excluded_supertypes,
        excluded_subtypes,
        excluded_keywords,
        controller: crate::TargetControllerRelation::SourceController,
        owner: crate::TargetOwnerRelation::Any,
        nontoken: false,
        attacking: None,
        exclude_source: false,
        comparisons,
    } = predicate
        && required_supertypes.is_empty()
        && required_keywords.is_empty()
        && excluded_types.is_empty()
        && excluded_colors.is_empty()
        && excluded_supertypes.is_empty()
        && excluded_subtypes.is_empty()
        && excluded_keywords.is_empty()
        && comparisons.is_empty()
    {
        let types = &catalog.registries.card_types;
        let state = if tapped { " untapped " } else { " tapped " };
        match (
            required_types.as_slice(),
            required_subtypes.as_slice(),
            required_colors.as_slice(),
        ) {
            ([kind], [], [] | [_]) if types.id_for("Creature") == Some(*kind) => {
                output.text(state);
                if let [color] = required_colors.as_slice() {
                    output.text(color_name(*color));
                    output.text(" ");
                }
                output.text(if count == 1 { "creature" } else { "creatures" });
            }
            ([kind], [], []) if types.id_for("Artifact") == Some(*kind) => {
                output.text(state);
                output.text(if count == 1 { "artifact" } else { "artifacts" });
            }
            (kinds, [kind], [])
                if kinds.is_empty() || matches!(kinds, [ty] if types.id_for("Land")==Some(*ty)) =>
            {
                output.text(state);
                let token = RulesTextToken::Subtype(*kind, TermCase::Canonical);
                if count == 1 {
                    output.token(token);
                } else {
                    super::super::subtype_plural::append(catalog, output, token)?;
                }
            }
            _ => {
                output.text(" permanents");
                return Ok(());
            }
        }
        output.text(" you control");
    } else {
        output.text(" permanents");
    }
    Ok(())
}

fn sacrifice_target_phrase(
    catalog: &DefinitionCatalog,
    predicate: &TargetPredicate,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    if let Some(tokens) = land_subtype::phrase(catalog, predicate) {
        return Ok(tokens);
    }
    target_phrase(
        catalog,
        &crate::TargetGroupDefinition {
            maximum_source_counter: None,
            minimum: 1,
            maximum: 1,
            predicate: predicate.clone(),
            distinct: true,
            chooser: crate::TargetChooser::AbilityController,
        },
    )
}

fn snow_land_sacrifice_phrase(
    catalog: &DefinitionCatalog,
    predicate: &TargetPredicate,
) -> Option<Vec<RulesTextToken>> {
    let land = catalog.registries.card_types.id_for("Land")?;
    let snow = catalog.registries.supertypes.id_for("Snow")?;
    let TargetPredicate::PermanentCharacteristics {
        required_types,
        required_supertypes,
        required_subtypes,
        required_keywords,
        required_colors,
        excluded_types,
        excluded_colors,
        excluded_supertypes,
        excluded_subtypes,
        excluded_keywords,
        controller: crate::TargetControllerRelation::SourceController,
        owner: crate::TargetOwnerRelation::Any,
        nontoken: false,
        attacking: None,
        exclude_source: false,
        comparisons,
    } = predicate
    else {
        return None;
    };
    if required_types != &[land]
        || required_supertypes != &[snow]
        || required_subtypes.len() > 1
        || !required_keywords.is_empty()
        || !required_colors.is_empty()
        || !excluded_types.is_empty()
        || !excluded_colors.is_empty()
        || !excluded_supertypes.is_empty()
        || !excluded_subtypes.is_empty()
        || !excluded_keywords.is_empty()
        || !comparisons.is_empty()
    {
        return None;
    }
    let mut output = TokenBuilder::default();
    output.text("snow");
    if let Some(subtype) = required_subtypes.first() {
        output.text(" ");
        output.token(RulesTextToken::Subtype(*subtype, TermCase::Canonical));
    } else {
        output.text(" land");
    }
    Some(output.finish())
}

fn append_typed_discard(
    output: &mut TokenBuilder,
    count: u16,
    permanent_type: crate::PermanentType,
) {
    output.text("Discard ");
    output.token(RulesTextToken::Number(NumberToken {
        expression: crate::NumberExpr::Constant(i64::from(count)),
        style: NumberStyle::Word,
    }));
    output.text(" ");
    output.text(permanent_type.oracle_name().to_ascii_lowercase());
    output.text(" cards");
}

fn append_blight(output: &mut TokenBuilder, amount: u16) {
    output.text("Blight ");
    output.token(RulesTextToken::Number(NumberToken {
        expression: crate::NumberExpr::Constant(i64::from(amount)),
        style: NumberStyle::Digits,
    }));
}

fn append_sacrifice_permanent(
    catalog: &DefinitionCatalog,
    output: &mut TokenBuilder,
    predicate: &TargetPredicate,
) -> Result<(), RulesTextErrorKind> {
    let red_or_white_creature = catalog
        .registries
        .card_types
        .id_for("Creature")
        .is_some_and(|creature| {
            matches!(
                predicate,
                TargetPredicate::PermanentTypeColors { card_types, colors }
                    if card_types == &[creature]
                        && colors == &[crate::ManaColor::White, crate::ManaColor::Red]
            )
        });
    let unrestricted_permanent = TargetPredicate::PermanentCharacteristics {
        required_types: Vec::new(),
        required_supertypes: Vec::new(),
        required_subtypes: Vec::new(),
        required_keywords: Vec::new(),
        required_colors: Vec::new(),
        excluded_types: Vec::new(),
        excluded_colors: Vec::new(),
        excluded_supertypes: Vec::new(),
        excluded_subtypes: Vec::new(),
        excluded_keywords: Vec::new(),
        controller: crate::TargetControllerRelation::SourceController,
        owner: crate::TargetOwnerRelation::Any,
        nontoken: false,
        attacking: None,
        exclude_source: false,
        comparisons: Vec::new(),
    };
    if *predicate == unrestricted_permanent {
        output.text("Sacrifice a permanent");
    } else if red_or_white_creature {
        output.text("Sacrifice a red or white creature");
    } else if matches!(
        predicate,
        TargetPredicate::UntappedCreatureControlledBy(
            crate::TargetControllerRelation::SourceController
        )
    ) {
        // Sacrifice already requires control; Oracle omits that redundant qualifier.
        output.text("Sacrifice an untapped creature");
    } else if let Some(tokens) = snow_land_sacrifice_phrase(catalog, predicate) {
        output.text("Sacrifice a ");
        output.extend(tokens);
    } else {
        output.text("Sacrifice ");
        output.text(indefinite_article(catalog, predicate));
        output.extend(sacrifice_target_phrase(catalog, predicate)?);
    }
    Ok(())
}

fn append_exile_cost(
    output: &mut TokenBuilder,
    catalog: &DefinitionCatalog,
    predicate: &crate::TargetPredicate,
) -> Result<(), RulesTextErrorKind> {
    let creature = catalog.registries.card_types.id_for("Creature").ok_or(
        RulesTextErrorKind::InvalidProgramShape("creature card type"),
    )?;
    match predicate {
        crate::TargetPredicate::SourceControllerPermanentTypes(types) if types == &[creature] => {
            output.text("Exile a creature you control");
        }
        crate::TargetPredicate::SourceControllerZoneCards { zone, card_types }
            if *zone == crate::AbilityZone::Graveyard && card_types == &[creature] =>
        {
            output.text("Exile a creature card from your graveyard");
        }
        _ => {
            output.text("Exile ");
            output.text(indefinite_article(catalog, predicate));
            output.extend(target_phrase(
                catalog,
                &crate::TargetGroupDefinition {
                    maximum_source_counter: None,
                    minimum: 1,
                    maximum: 1,
                    predicate: predicate.clone(),
                    distinct: true,
                    chooser: crate::TargetChooser::AbilityController,
                },
            )?);
        }
    }
    Ok(())
}

fn append_tap_permanent_cost(
    output: &mut TokenBuilder,
    catalog: &DefinitionCatalog,
    predicate: &TargetPredicate,
) -> Result<(), RulesTextErrorKind> {
    if let TargetPredicate::PermanentCharacteristics {
        required_supertypes,
        required_subtypes,
        required_keywords,
        excluded_types,
        excluded_colors,
        excluded_subtypes,
        controller: crate::TargetControllerRelation::SourceController,
        owner: crate::TargetOwnerRelation::Any,
        nontoken: false,
        attacking: None,
        exclude_source: false,
        comparisons,
        ..
    } = predicate
        && (!required_supertypes.is_empty() || !required_subtypes.is_empty())
        && required_keywords.is_empty()
        && excluded_types.is_empty()
        && excluded_colors.is_empty()
        && excluded_subtypes.is_empty()
        && comparisons.is_empty()
    {
        output.text("Tap an untapped ");
        if required_subtypes.is_empty() {
            output.extend(target_phrase(
                catalog,
                &crate::TargetGroupDefinition {
                    maximum_source_counter: None,
                    minimum: 1,
                    maximum: 1,
                    predicate: predicate.clone(),
                    distinct: true,
                    chooser: crate::TargetChooser::AbilityController,
                },
            )?);
        } else {
            super::append_subtypes(output, required_subtypes, " or ");
            output.text(" you control");
        }
    } else {
        output.text("Tap an untapped ");
        output.extend(target_phrase(
            catalog,
            &crate::TargetGroupDefinition {
                maximum_source_counter: None,
                minimum: 1,
                maximum: 1,
                predicate: predicate.clone(),
                distinct: true,
                chooser: crate::TargetChooser::AbilityController,
            },
        )?);
    }
    Ok(())
}

fn append_sacrifice_permanents(
    catalog: &DefinitionCatalog,
    output: &mut TokenBuilder,
    predicate: &TargetPredicate,
    count: u16,
) -> Result<(), RulesTextErrorKind> {
    output.text("Sacrifice ");
    output.token(RulesTextToken::Number(NumberToken {
        expression: crate::NumberExpr::Constant(i64::from(count)),
        style: NumberStyle::Word,
    }));
    output.text(" ");
    let phrase = if let Some(tokens) = land_subtype::phrase(catalog, predicate) {
        tokens
    } else {
        target_phrase(
            catalog,
            &crate::TargetGroupDefinition {
                maximum_source_counter: None,
                minimum: count,
                maximum: count,
                predicate: predicate.clone(),
                distinct: true,
                chooser: crate::TargetChooser::AbilityController,
            },
        )?
    };
    let suffix = super::super::noun_plural::suffix(catalog, &phrase);
    output.extend(phrase);
    if count != 1 {
        output.text(suffix);
    }
    Ok(())
}

/// "Sacrifice X Mountains", "pay X {E}": one for each of the announced X.
fn append_x_cost(
    catalog: &DefinitionCatalog,
    output: &mut TokenBuilder,
    each: &crate::AdditionalCostDefinition,
) -> Result<(), RulesTextErrorKind> {
    if let crate::AdditionalCostDefinition::PayPlayerCounters {
        counter: crate::CounterKind::Energy,
        count: 1,
    } = each
    {
        output.text("pay X {E}");
        return Ok(());
    }
    if *each == crate::AdditionalCostDefinition::Waterbend(1) {
        output.text("waterbend {X}");
        return Ok(());
    }
    // "Exile X cards from your graveyard": one card for each of the X. A cast
    // from the graveyard leaves its own card out, which the text does not say.
    if let crate::AdditionalCostDefinition::ExileCardsFromYourGraveyard {
        count: 1,
        card_types,
        exclude_source: _,
    } = each
        && card_types.is_empty()
    {
        output.text("exile X cards from your graveyard");
        return Ok(());
    }
    let crate::AdditionalCostDefinition::SacrificePermanents {
        predicate,
        count: 1,
    } = each
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape("counted cost"));
    };
    output.text("sacrifice X ");
    let phrase = if let Some(tokens) = land_subtype::phrase(catalog, predicate) {
        tokens
    } else {
        target_phrase(
            catalog,
            &crate::TargetGroupDefinition {
                maximum_source_counter: None,
                minimum: 1,
                maximum: 1,
                predicate: predicate.clone(),
                distinct: true,
                chooser: crate::TargetChooser::AbilityController,
            },
        )?
    };
    let suffix = super::super::noun_plural::suffix(catalog, &phrase);
    output.extend(phrase);
    output.text(suffix);
    Ok(())
}

fn append_graveyard_exile(
    output: &mut TokenBuilder,
    count: u16,
    card_types: &[crate::CardTypeId],
    exclude_source: bool,
) {
    output.text("Exile ");
    output.token(RulesTextToken::Number(NumberToken {
        expression: crate::NumberExpr::Constant(i64::from(count)),
        style: NumberStyle::Word,
    }));
    if exclude_source {
        output.text(" other");
    }
    if !card_types.is_empty() {
        output.text(" ");
        super::append_card_type_list(output, card_types, "or");
    }
    output.text(if count == 1 {
        " card from your graveyard"
    } else {
        " cards from your graveyard"
    });
}
