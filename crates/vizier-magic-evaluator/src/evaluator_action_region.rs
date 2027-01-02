const fn is_region_action(kind: ActionKind) -> bool {
    matches!(
        kind,
        ActionKind::RevealCreatureWithCountersAndHexproof
            | ActionKind::SearchBasicLandToBattlefield
            | ActionKind::RegionCardSelection
            | ActionKind::SearchRegion
            | ActionKind::WarpExileSource
            | ActionKind::ExileTopForPlay
            | ActionKind::OfferPlays
            | ActionKind::RegisterTopExilePlayGrant
            | ActionKind::RandomlyExileTopCards
            | ActionKind::ShuffleLibrary
            | ActionKind::ShuffleGraveyard
            | ActionKind::ReorderLibraryObjects
            | ActionKind::ReorderRegionTop
            | ActionKind::ChooseInspectedLibraryTopPlacement
            | ActionKind::InspectedLibraryCardToHand
            | ActionKind::PublicLibraryPileChoice
            | ActionKind::MayShuffleLibrary
            | ActionKind::MoveTargetsToRegionInChosenOrder
            | ActionKind::OrderRegionCardsIntoRegion
            | ActionKind::RepeatedRegionCardChoiceWithOptionalManaPayment
    )
}

/// The second optional operand of an offer of plays: the subtype that the
/// spell must have, or the object that it must share a card type with.
fn offered_restriction(
    registers: &RegisterFile,
    bounds: &[Register],
) -> Result<(Option<String>, Option<crate::state::ObjectReference>), EvaluationError> {
    Ok(match bounds.get(1) {
        Some(object) if object.value_type == ValueType::Object => {
            let object = super::object_value(registers, object.index)?;
            (None, Some(object.clone()))
        }
        Some(word) => {
            let word = super::subtype_value(registers, word.index)?;
            (Some(word.to_owned()), None)
        }
        None => (None, None),
    })
}

fn evaluate_region_action(
    kind: ActionKind,
    inputs: &[Register],
    registers: &RegisterFile,
    item_bound: u16,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let action = match (kind, inputs) {
        (ActionKind::PublicLibraryPileChoice, [controller, count, opponent_separates]) => {
            let count = u16::try_from(int_value(registers, count.index)?)
                .ok()
                .filter(|count| {
                    *count > 0
                        && *count == item_bound
                        && *count <= vizier_rules::library_pile_action::MAX_CARDS
                })
                .ok_or(EvaluationError::UnsupportedAction(kind))?;
            CoreActionEffect::PublicLibraryPiles(crate::state::PublicLibraryPileRequest {
                controller: player_value(registers, controller.index)?,
                count,
                opponent_separates: bool_value(registers, opponent_separates.index)?,
                window: Vec::new(),
                phase: crate::state::PublicLibraryPilePhase::Reveal,
            })
        }
        (
            ActionKind::RevealCreatureWithCountersAndHexproof,
            [player, library, battlefield, count, counters],
        ) => {
            let player = player_value(registers, player.index)?;
            let count = u16::try_from(int_value(registers, count.index)?)
                .ok()
                .filter(|v| *v > 0 && *v <= vizier_rules::MAXIMUM_BOUNDED_ITEMS)
                .ok_or(EvaluationError::UnsupportedAction(kind))?;
            let counters = u16::try_from(int_value(registers, counters.index)?)
                .map_err(|_| EvaluationError::UnsupportedAction(kind))?;
            CoreActionEffect::RegionCardSelection(crate::state::RegionCardMoveInstruction {
                player,
                source: region_value(registers, library.index)?,
                destination: region_value(registers, battlefield.index)?,
                card_types: vizier_content_magic::PermanentType::Creature.runtime_bit(),
                revealed_top: Some((count, counters)),
                entering_aura: None,
            })
        }

        (ActionKind::RegionCardSelection, [player, source, destination, types]) => {
            let mask = int_value(registers, types.index)?;
            CoreActionEffect::RegionCardSelection(crate::state::RegionCardMoveInstruction {
                revealed_top: None,
                entering_aura: None,
                player: player_value(registers, player.index)?,
                source: region_value(registers, source.index)?,
                destination: region_value(registers, destination.index)?,
                card_types: u8::try_from(mask)
                    .map_err(|_| EvaluationError::InvalidActionCount(mask))?,
            })
        }
        (ActionKind::SearchBasicLandToBattlefield, [player, tapped]) => {
            CoreActionEffect::SearchBasicLandToBattlefield {
                player: player_value(registers, player.index)?,
                tapped: bool_value(registers, tapped.index)?,
            }
        }
        (
            ActionKind::SearchRegion,
            [library_owner, decision_player, source, destination, count],
        ) => {
            let count_value = int_value(registers, count.index)?;
            let count = u16::try_from(count_value)
                .ok()
                .filter(|value| (1..=MAXIMUM_BOUNDED_ITEMS).contains(value))
                .ok_or(EvaluationError::InvalidActionCount(count_value))?;
            CoreActionEffect::SearchRegion {
                library_owner: player_value(registers, library_owner.index)?,
                decision_player: player_value(registers, decision_player.index)?,
                source: region_value(registers, source.index)?,
                destination: region_value(registers, destination.index)?,
                count,
            }
        }
        (ActionKind::WarpExileSource, [source]) => CoreActionEffect::WarpExileSource {
            target: super::target_value(registers, source.index)?.clone(),
        },
        (ActionKind::RegisterTopExilePlayGrant, [player]) if item_bound == 1 => {
            CoreActionEffect::RegisterTopExilePlayGrant {
                player: player_value(registers, player.index)?,
            }
        }
        (ActionKind::OfferPlays, [player, cards, terms, plays, types, bounds @ ..]) => {
            let code = int_value(registers, terms.index)?;
            let mask = int_value(registers, types.index)?;
            let maximum_mana_value = bounds
                .first()
                .map(|maximum| int_value(registers, maximum.index))
                .transpose()?;
            let (subtype, shares_card_type) = offered_restriction(registers, bounds)?;
            let count = int_value(registers, plays.index)?;
            let offered = object_set_value(registers, cards.index)?;
            // A card that left is no longer the card that the instruction
            // named (rule 400.7). No play gives no offer.
            let cards = if count > 0 {
                offered
                    .iter()
                    .filter_map(|reference| match reference {
                        crate::state::ObjectReference::Live(card) => Some(*card),
                        crate::state::ObjectReference::LastKnown(_) => None,
                    })
                    .collect::<std::collections::BTreeSet<_>>()
                    .into_iter()
                    .collect()
            } else {
                Vec::new()
            };
            effects.push(ProgramEffect::OfferPlays {
                player: player_value(registers, player.index)?,
                cards,
                plays: u16::try_from(
                    count.clamp(1, i64::from(vizier_rules::MAXIMUM_OFFERED_PLAYS)),
                )
                .map_err(|_| EvaluationError::InvalidActionCount(count))?,
                offer: crate::state::OfferCast {
                    terms: vizier_rules::OfferTerms::from_code(code)
                        .ok_or(EvaluationError::InvalidActionCount(code))?,
                    face: u32::try_from(mask)
                        .ok()
                        .and_then(vizier_rules::OfferFace::from_code)
                        .ok_or(EvaluationError::InvalidActionCount(mask))?,
                    subtype,
                    maximum_mana_value,
                    shares_card_type,
                },
            });
            return Ok(());
        }
        (ActionKind::ExileTopForPlay, [player, count] | [player, count, _]) => {
            let value = int_value(registers, count.index)?;
            let player = player_value(registers, player.index)?;
            if let [_, _, duration] = inputs {
                if value < 0 {
                    return Err(EvaluationError::InvalidActionCount(value));
                }
                CoreActionEffect::ExileTopForPlay {
                    player,
                    count: value,
                    maximum: item_bound,
                    duration: duration_value(registers, duration.index)?,
                }
            } else {
                if value <= 0 || value != i64::from(item_bound) {
                    return Err(EvaluationError::InvalidActionCount(value));
                }
                effects.push(ProgramEffect::ExileTopAndPlay {
                    player,
                    count: item_bound,
                });
                return Ok(());
            }
        }
        (ActionKind::RandomlyExileTopCards, [player, source, destination, look, count]) => {
            let look_value = int_value(registers, look.index)?;
            let count_value = int_value(registers, count.index)?;
            let look = u16::try_from(look_value)
                .ok()
                .filter(|value| (1..=MAXIMUM_BOUNDED_ITEMS).contains(value))
                .ok_or(EvaluationError::InvalidActionCount(look_value))?;
            let count = u16::try_from(count_value)
                .ok()
                .filter(|value| (1..=look).contains(value))
                .ok_or(EvaluationError::InvalidActionCount(count_value))?;
            CoreActionEffect::RandomlyExileTopCards {
                player: player_value(registers, player.index)?,
                source: region_value(registers, source.index)?,
                destination: region_value(registers, destination.index)?,
                look,
                count,
            }
        }
        (ActionKind::ShuffleGraveyard, [player]) => {
            CoreActionEffect::ShuffleGraveyard(player_value(registers, player.index)?)
        }
        (ActionKind::ShuffleLibrary, [player]) => CoreActionEffect::ShuffleLibrary(
            crate::state::LibraryShuffle::whole(player_value(registers, player.index)?),
        ),
        (ActionKind::ShuffleLibrary, [player, objects]) => {
            let objects = object_set_value(registers, objects.index)?;
            if objects.len() > usize::from(item_bound) {
                return Err(EvaluationError::SelectionBoundExceeded {
                    actual: objects.len(),
                    maximum: item_bound,
                });
            }
            CoreActionEffect::ShuffleLibrary(crate::state::LibraryShuffle {
                player: player_value(registers, player.index)?,
                excluded: objects
                    .iter()
                    .filter_map(|reference| match reference {
                        ObjectReference::Live(object) => Some(*object),
                        ObjectReference::LastKnown(_) => None,
                    })
                    .collect(),
            })
        }
        (ActionKind::ReorderLibraryObjects, [player, objects, bottom, random @ ..]) => {
            let random = match random {
                [] => false,
                [random] => bool_value(registers, random.index)?,
                _ => return Err(EvaluationError::UnsupportedAction(kind)),
            };
            let objects = object_set_value(registers, objects.index)?;
            if objects.len() > usize::from(item_bound) {
                return Err(EvaluationError::SelectionBoundExceeded {
                    actual: objects.len(),
                    maximum: item_bound,
                });
            }
            CoreActionEffect::ReorderLibrary(crate::state::LibraryReorder {
                deck: crate::state::ReorderedDeck::Library,
                player: player_value(registers, player.index)?,
                objects: objects
                    .iter()
                    .filter_map(|reference| match reference {
                        ObjectReference::Live(object) => Some(*object),
                        ObjectReference::LastKnown(_) => None,
                    })
                    .collect(),
                end: if bool_value(registers, bottom.index)? {
                    crate::state::LibraryEnd::Bottom
                } else {
                    crate::state::LibraryEnd::Top
                },
                random,
            })
        }
        (ActionKind::InspectedLibraryCardToHand, [player, count, disposition]) => {
            use vizier_content_magic::inspected_library_hand::Remainder;
            let value = int_value(registers, count.index)?;
            let count = u16::try_from(value)
                .ok()
                .filter(|count| (1..=MAXIMUM_BOUNDED_ITEMS).contains(count) && *count == item_bound)
                .ok_or(EvaluationError::InvalidActionCount(value))?;
            CoreActionEffect::InspectedLibraryCardToHand {
                player: player_value(registers, player.index)?,
                count,
                remainder: if disposition.value_type == ValueType::Region {
                    Remainder::Graveyard(region_value(registers, disposition.index)?)
                } else {
                    Remainder::bottom(bool_value(registers, disposition.index)?)
                },
            }
        }
        (
            ActionKind::ChooseInspectedLibraryTopPlacement,
            [player, filter, tapped] | [player, filter, tapped, _],
        ) => {
            use vizier_content_magic::inspected_top_placement::Fallback;

            let operand = int_value(registers, filter.index)?;
            let card_type =
                vizier_content_magic::inspected_top_placement::card_type_from_operand(operand)
                    .filter(|_| item_bound == 1)
                    .ok_or(EvaluationError::UnsupportedAction(kind))?;
            let fallback = match inputs {
                [_, _, _, may_bottom] if !bool_value(registers, may_bottom.index)? => {
                    Fallback::Keep
                }
                _ => Fallback::MayBottom,
            };
            CoreActionEffect::ChooseInspectedLibraryTopPlacement {
                player: player_value(registers, player.index)?,
                card_type,
                tapped: bool_value(registers, tapped.index)?,
                fallback,
            }
        }
        (ActionKind::ReorderRegionTop, [player, source, count, destination]) => {
            let count_value = int_value(registers, count.index)?;
            let count = u16::try_from(count_value)
                .ok()
                .filter(|value| (1..=MAXIMUM_BOUNDED_ITEMS).contains(value))
                .ok_or(EvaluationError::InvalidActionCount(count_value))?;
            CoreActionEffect::ReorderRegionTop {
                player: player_value(registers, player.index)?,
                region: region_value(registers, source.index)?,
                count,
                destination: Some(region_value(registers, destination.index)?),
            }
        }
        (ActionKind::ReorderRegionTop, [player, region, count]) => {
            let count_value = int_value(registers, count.index)?;
            let count = u16::try_from(count_value)
                .ok()
                .filter(|value| *value <= MAXIMUM_BOUNDED_ITEMS)
                .ok_or(EvaluationError::InvalidActionCount(count_value))?;
            CoreActionEffect::ReorderRegionTop {
                player: player_value(registers, player.index)?,
                region: region_value(registers, region.index)?,
                count,
                destination: None,
            }
        }
        (ActionKind::MayShuffleLibrary, [player, library_owner]) => {
            CoreActionEffect::MayShuffleLibrary {
                player: player_value(registers, player.index)?,
                library_owner: player_value(registers, library_owner.index)?,
            }
        }
        (ActionKind::MoveTargetsToRegionInChosenOrder, [player, targets, destination]) => {
            let targets = target_set_value(registers, targets.index)?;
            if targets.len() > usize::from(item_bound) {
                return Err(EvaluationError::SelectionBoundExceeded {
                    actual: targets.len(),
                    maximum: item_bound,
                });
            }
            CoreActionEffect::MoveTargetsToRegionInChosenOrder {
                player: player_value(registers, player.index)?,
                targets: targets.to_vec(),
                destination: region_value(registers, destination.index)?,
            }
        }
        (ActionKind::OrderRegionCardsIntoRegion, [player, source, destination, count]) => {
            let count_value = int_value(registers, count.index)?;
            let count = u16::try_from(count_value)
                .ok()
                .filter(|value| (1..=MAXIMUM_BOUNDED_ITEMS).contains(value))
                .ok_or(EvaluationError::InvalidActionCount(count_value))?;
            CoreActionEffect::OrderRegionCardsIntoRegion {
                player: player_value(registers, player.index)?,
                source: region_value(registers, source.index)?,
                destination: region_value(registers, destination.index)?,
                count,
            }
        }
        (
            ActionKind::RepeatedRegionCardChoiceWithOptionalManaPayment,
            [
                chooser,
                recipient,
                source,
                destination,
                mana_kind_register,
                mana_amount,
            ],
        ) => CoreActionEffect::RepeatedRegionCardChoiceWithOptionalManaPayment {
            chooser: player_value(registers, chooser.index)?,
            recipient: player_value(registers, recipient.index)?,
            source: region_value(registers, source.index)?,
            destination: region_value(registers, destination.index)?,
            mana_kind: mana_kind(int_value(registers, mana_kind_register.index)?)?,
            mana_amount: positive_mana_amount(int_value(registers, mana_amount.index)?)?,
        },
        _ => return Err(EvaluationError::UnsupportedAction(kind)),
    };
    effects.push(ProgramEffect::CoreAction(action));
    Ok(())
}

mod resource_payment {
    //! Evaluate the typed discard or sacrifice instruction.
    use super::{
        ActionKind, CoreActionEffect, EvaluationError, ProgramEffect, Register, RegisterFile,
        bool_value, int_value, player_value,
    };

    pub(super) fn evaluate(
        inputs: &[Register],
        registers: &RegisterFile,
        item_bound: u16,
        effects: &mut Vec<ProgramEffect>,
    ) -> Result<(), EvaluationError> {
        let [player, resource, loss, optional] = inputs else {
            return Err(EvaluationError::UnsupportedAction(
                ActionKind::PayResourceOrLoseLife,
            ));
        };
        let tag = int_value(registers, resource.index)?;
        let resource = u8::try_from(tag)
            .ok()
            .and_then(vizier_rules::ResourcePaymentKind::from_tag)
            .ok_or(EvaluationError::InvalidActionCount(tag))?;
        let life_loss = int_value(registers, loss.index)?;
        let optional = bool_value(registers, optional.index)?;
        if item_bound != resource.maximum_objects() || !resource.allows_terms(life_loss, optional) {
            return Err(EvaluationError::InvalidActionCount(life_loss));
        }
        effects.push(ProgramEffect::ResourcePayment(
            crate::state::ResourcePaymentInstruction {
                player: player_value(registers, player.index)?,
                resource,
                life_loss,
                optional,
            },
        ));
        Ok(())
    }

    pub(in crate::action) mod venture {
        use super::{CoreActionEffect, EvaluationError, ProgramEffect, RegisterFile, player_value};
        use vizier_rules::{ActionKind, Register};
        pub(in crate::action) fn evaluate(
            kind: ActionKind,
            inputs: &[Register],
            registers: &RegisterFile,
            effects: &mut Vec<ProgramEffect>,
        ) -> Result<(), EvaluationError> {
            let [player] = inputs else {
                return Err(EvaluationError::UnsupportedAction(
                    ActionKind::VentureIntoDungeon,
                ));
            };
            effects.push(ProgramEffect::CoreAction(CoreActionEffect::Venture {
                entrance: if kind == ActionKind::VentureIntoUndercity {
                    crate::state::dungeon::DungeonEntrance::Undercity
                } else {
                    crate::state::dungeon::DungeonEntrance::Ordinary
                },
                player: player_value(registers, player.index)?,
            }));
            Ok(())
        }

        pub(in crate::action) fn evaluate_draw_cast(
            inputs: &[Register],
            registers: &RegisterFile,
            bound: u16,
            effects: &mut Vec<ProgramEffect>,
        ) -> Result<(), EvaluationError> {
            let [player, count, choice] = inputs else {
                return Err(EvaluationError::UnsupportedAction(ActionKind::RevealedDraw));
            };
            let count = u16::try_from(super::int_value(registers, count.index)?)
                .map_err(|_| EvaluationError::UnsupportedAction(ActionKind::RevealedDraw))?;
            if count == 0 || count > bound {
                return Err(EvaluationError::UnsupportedAction(ActionKind::RevealedDraw));
            }
            let value = super::int_value(registers, choice.index)?;
            let choice = vizier_rules::RevealedDrawDisposition::from_operand(value)
                .ok_or(EvaluationError::InvalidActionCount(value))?;
            evaluate_disposition(
                player_value(registers, player.index)?,
                count,
                choice,
                effects,
            )?;
            Ok(())
        }

        pub(in crate::action) fn evaluate_disposition(
            player: vizier_core::PlayerId,
            count: u16,
            disposition: vizier_rules::RevealedDrawDisposition,
            effects: &mut Vec<ProgramEffect>,
        ) -> Result<(), EvaluationError> {
            match disposition {
                vizier_rules::RevealedDrawDisposition::MayCastWithoutManaCost => {
                    effects.push(ProgramEffect::DrawCast { player, count });
                }
                vizier_rules::RevealedDrawDisposition::DiscardUnlessCardTypes(
                    allowed_type_mask,
                ) => {
                    let known = vizier_content_magic::PermanentType::ALL
                        .iter()
                        .fold(0, |mask, kind| mask | kind.runtime_bit());
                    if count != 1 || allowed_type_mask == 0 || allowed_type_mask & !known != 0 {
                        return Err(EvaluationError::InvalidActionCount(i64::from(
                            allowed_type_mask,
                        )));
                    }
                    effects.push(ProgramEffect::DrawRevealDiscardUnlessCardTypes {
                        player,
                        allowed_type_mask,
                    });
                }
            }
            Ok(())
        }
    }
}
