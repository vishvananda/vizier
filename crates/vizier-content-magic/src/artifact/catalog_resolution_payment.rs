#![forbid(clippy::wildcard_enum_match_arm)]

#[allow(
    clippy::wildcard_imports,
    reason = "private codec shard shares the canonical catalog encoders"
)]
use super::*;

pub(in crate::artifact) fn encode_resolution_payment(
    encoder: &mut Encoder,
    payment: Option<&crate::ResolutionPaymentDefinition>,
) -> Result<(), ArtifactError> {
    encoder.option(payment, |encoder, payment| {
        match &payment.cost {
            crate::ResolutionPaymentCost::FixedReflexive {
                cost,
                reflexive_ordinal,
            } => {
                encoder.u8(22);
                encode_id(encoder, *cost);
                encoder.u32(*reflexive_ordinal);
            }
            crate::ResolutionPaymentCost::PlayerCounters {
                counter,
                minimum,
                reflexive_ordinal,
            } => {
                encoder.u8(23);
                encoder.u8(super::super::counter_kind_tag(*counter));
                encoder.u16(*minimum);
                encoder.u32(*reflexive_ordinal);
            }
            crate::ResolutionPaymentCost::Fixed(cost) => {
                encoder.u8(1);
                encode_id(encoder, *cost);
            }
            crate::ResolutionPaymentCost::AnyAmount => encoder.u8(2),
            crate::ResolutionPaymentCost::AnyLife { optional } => {
                encoder.u8(30);
                encoder.bool(*optional);
            }
            crate::ResolutionPaymentCost::SourceCounters { counter, amount } => {
                encoder.u8(8);
                encoder.u8(super::super::counter_kind_tag(*counter));
                encode_resolution_number_expression(encoder, amount)?;
            }
            crate::ResolutionPaymentCost::DynamicGeneric(expression) => {
                encoder.u8(6);
                encode_resolution_number_expression(encoder, expression)?;
            }
            crate::ResolutionPaymentCost::PerSelectedPermanent { cost, selection } => {
                // No consumer prices a predicate selection per permanent.
                if selection.object.is_some() {
                    return Err(ArtifactError::InvalidReference);
                }
                let extended = !selection.excluded_keywords.is_empty();
                let includes_required_subtypes = !selection.required_subtypes.is_empty();
                encoder.u8(if includes_required_subtypes {
                    17
                } else if extended {
                    11
                } else {
                    3
                });
                encode_id(encoder, *cost);
                encode_resolution_selection(
                    encoder,
                    selection,
                    extended || includes_required_subtypes,
                    includes_required_subtypes,
                )?;
            }
            crate::ResolutionPaymentCost::MoveSelectedPermanents {
                destination,
                selection,
                quantity_variable,
                minimum,
                maximum,
                exact_source_counter,
                mandatory,
            } => {
                let keywords = !selection.excluded_keywords.is_empty() || *mandatory;
                let subtypes = !selection.required_subtypes.is_empty() || *mandatory;
                let counter_scaled = exact_source_counter.is_some();
                if let Some(object) = &selection.object {
                    // A predicate selection states every field itself.
                    if counter_scaled {
                        return Err(ArtifactError::InvalidReference);
                    }
                    encoder.u8(27);
                    encoder.bool(*mandatory);
                    encoder.u8(ability_zone_tag(*destination));
                    encode_resolution_selection(encoder, selection, true, true)?;
                    encode_selection_predicate(encoder, object)?;
                } else {
                    encoder.u8(if *mandatory {
                        24
                    } else {
                        ice::move_selected_tag(keywords, counter_scaled, subtypes)
                    });
                    encoder.u8(ability_zone_tag(*destination));
                    encode_resolution_selection(
                        encoder,
                        selection,
                        keywords || subtypes,
                        subtypes,
                    )?;
                }
                encoder.u16(*quantity_variable);
                encoder.u16(*minimum);
                encoder.u16(*maximum);
                ice::encode_counter(encoder, *exact_source_counter);
            }
            crate::ResolutionPaymentCost::MoveSelectedCards {
                zone,
                owner,
                object,
                count,
                destination,
            } => {
                encoder.u8(28);
                encoder.u8(ability_zone_tag(*zone));
                encoder.u8(match owner {
                    crate::TargetOwnerRelation::Any => 1,
                    crate::TargetOwnerRelation::SourceController => 2,
                    crate::TargetOwnerRelation::OpponentOfSourceController => 3,
                });
                encoder.option(object.as_ref(), encode_selection_predicate)?;
                encoder.u16(*count);
                encoder.u8(ability_zone_tag(*destination));
            }
            crate::ResolutionPaymentCost::CostList { mana, parts } => {
                encoder.u8(29);
                encoder.option(mana.as_ref(), |encoder, mana| {
                    encode_id(encoder, *mana);
                    Ok(())
                })?;
                super::super::encode_vec(encoder, parts, super::super::additional_cost::encode)?;
            }
            crate::ResolutionPaymentCost::DiscardCards { count } => {
                encoder.u8(4);
                encoder.u16(*count);
            }
            crate::ResolutionPaymentCost::MillCards { count } => {
                encoder.u8(25);
                encoder.u16(*count);
            }
            crate::ResolutionPaymentCost::PerSourceCounter { cost, counter } => {
                encoder.u8(5);
                encode_id(encoder, *cost);
                encoder.u8(super::super::counter_kind_tag(*counter));
            }
            crate::ResolutionPaymentCost::SourcePowerLife => encoder.u8(49),
            crate::ResolutionPaymentCost::PerSourceCounterLife { amount, counter } => {
                encoder.u8(15);
                encoder.u16(*amount);
                encoder.u8(super::super::counter_kind_tag(*counter));
            }
            cost @ crate::ResolutionPaymentCost::PerSourceCounterPlacement { .. } => {
                counter_placement::encode(encoder, cost);
            }
            crate::ResolutionPaymentCost::PerSourceCounterAndLife {
                cost,
                counter,
                life,
            } => compound_payment::encode(encoder, *cost, *counter, *life),
            crate::ResolutionPaymentCost::FixedPlayerCounters { counter, amount } => {
                encoder.u8(26);
                encoder.u8(super::super::counter_kind_tag(*counter));
                encoder.u16(*amount);
            }
            crate::ResolutionPaymentCost::Life { amount } => {
                encoder.u8(7);
                encoder.u16(*amount);
            }
            crate::ResolutionPaymentCost::CollectEvidence {
                exile_event_card,
                minimum_mana_value,
                reflexive_ordinal,
            } => {
                if *exile_event_card && reflexive_ordinal.is_some() {
                    return Err(ArtifactError::InvalidReference);
                }
                encoder.u8(if *exile_event_card { 31 } else { 21 });
                encoder.u16(*minimum_mana_value);
                encoder.bool(reflexive_ordinal.is_some());
                if let Some(ordinal) = reflexive_ordinal {
                    encoder.u32(*ordinal);
                }
            }
            crate::ResolutionPaymentCost::AnteTopCardOfLibrary => encoder.u8(10),
        }
        encode_trigger_player(encoder, payment.payer);
        encoder.u8(match payment.effect_on {
            crate::ResolutionPaymentOutcome::Paid => 1,
            crate::ResolutionPaymentOutcome::Declined => 2,
        });
        encode_option_id(encoder, payment.preparation_program)?;
        encode_option_id(encoder, payment.alternate_program)?;
        Ok(())
    })
}

pub(in crate::artifact) fn decode_resolution_payment(
    decoder: &mut Decoder<'_>,
) -> Result<Option<crate::ResolutionPaymentDefinition>, ArtifactError> {
    decoder.option(|decoder| {
        let cost = match decoder.u8()? {
            22 => crate::ResolutionPaymentCost::FixedReflexive {
                cost: decode_id(decoder)?,
                reflexive_ordinal: decoder.u32()?,
            },
            23 => super::reflexive_payment::decode(decoder, 23)?,
            1 => crate::ResolutionPaymentCost::Fixed(decode_id(decoder)?),
            2 => crate::ResolutionPaymentCost::AnyAmount,
            30 => crate::ResolutionPaymentCost::AnyLife {
                optional: decoder.bool()?,
            },
            8 => crate::ResolutionPaymentCost::SourceCounters {
                counter: super::super::decode_counter_kind(decoder.u8()?)?,
                amount: decode_resolution_number_expression(decoder)?,
            },
            6 => crate::ResolutionPaymentCost::DynamicGeneric(decode_resolution_number_expression(
                decoder,
            )?),
            3 => crate::ResolutionPaymentCost::PerSelectedPermanent {
                cost: decode_id(decoder)?,
                selection: decode_resolution_selection(decoder, false, false)?,
            },
            11 => crate::ResolutionPaymentCost::PerSelectedPermanent {
                cost: decode_id(decoder)?,
                selection: decode_resolution_selection(decoder, true, false)?,
            },
            17 => crate::ResolutionPaymentCost::PerSelectedPermanent {
                cost: decode_id(decoder)?,
                selection: decode_resolution_selection(decoder, true, true)?,
            },
            24 => crate::ResolutionPaymentCost::MoveSelectedPermanents {
                mandatory: true,
                destination: decode_ability_zone(decoder.u8()?)?,
                selection: decode_resolution_selection(decoder, true, true)?,
                quantity_variable: decoder.u16()?,
                minimum: decoder.u16()?,
                maximum: decoder.u16()?,
                exact_source_counter: None,
            },
            27 => {
                let mandatory = decoder.bool()?;
                let destination = decode_ability_zone(decoder.u8()?)?;
                let mut selection = decode_resolution_selection(decoder, true, true)?;
                selection.object = Some(decode_selection_predicate(decoder)?);
                crate::ResolutionPaymentCost::MoveSelectedPermanents {
                    mandatory,
                    destination,
                    selection,
                    quantity_variable: decoder.u16()?,
                    minimum: decoder.u16()?,
                    maximum: decoder.u16()?,
                    exact_source_counter: None,
                }
            }
            tag @ (9 | 12 | 18) => crate::ResolutionPaymentCost::MoveSelectedPermanents {
                destination: decode_ability_zone(decoder.u8()?)?,
                selection: decode_resolution_selection(decoder, tag != 9, tag == 18)?,
                quantity_variable: decoder.u16()?,
                minimum: decoder.u16()?,
                maximum: decoder.u16()?,
                exact_source_counter: None,
                mandatory: false,
            },
            tag @ (13 | 14 | 19) => {
                ice::decode_counter_scaled_move_selected(decoder, tag == 14, tag == 19)?
            }
            28 => crate::ResolutionPaymentCost::MoveSelectedCards {
                zone: decode_ability_zone(decoder.u8()?)?,
                owner: match decoder.u8()? {
                    1 => crate::TargetOwnerRelation::Any,
                    2 => crate::TargetOwnerRelation::SourceController,
                    3 => crate::TargetOwnerRelation::OpponentOfSourceController,
                    tag => return Err(unknown("card payment owner", tag)),
                },
                object: decoder.option(decode_selection_predicate)?,
                count: decoder.u16()?,
                destination: decode_ability_zone(decoder.u8()?)?,
            },
            4 => crate::ResolutionPaymentCost::DiscardCards {
                count: decoder.u16()?,
            },
            25 => crate::ResolutionPaymentCost::MillCards {
                count: decoder.u16()?,
            },
            5 => crate::ResolutionPaymentCost::PerSourceCounter {
                cost: decode_id(decoder)?,
                counter: super::super::decode_counter_kind(decoder.u8()?)?,
            },
            49 => crate::ResolutionPaymentCost::SourcePowerLife,
            15 => crate::ResolutionPaymentCost::PerSourceCounterLife {
                amount: decoder.u16()?,
                counter: super::super::decode_counter_kind(decoder.u8()?)?,
            },
            20 => counter_placement::decode(decoder)?,
            16 => compound_payment::decode(decoder)?,
            26 => crate::ResolutionPaymentCost::FixedPlayerCounters {
                counter: super::super::decode_counter_kind(decoder.u8()?)?,
                amount: decoder.u16()?,
            },
            7 => crate::ResolutionPaymentCost::Life {
                amount: decoder.u16()?,
            },
            tag @ (21 | 31) => super::reflexive_payment::decode(decoder, tag)?,
            10 => crate::ResolutionPaymentCost::AnteTopCardOfLibrary,
            29 => crate::ResolutionPaymentCost::CostList {
                mana: decoder.option(decode_id)?,
                parts: decoder.vec(super::super::additional_cost::decode)?,
            },
            tag => return Err(unknown("resolution payment cost", tag)),
        };
        let payer = decode_trigger_player(decoder)?;
        let effect_on = match decoder.u8()? {
            1 => crate::ResolutionPaymentOutcome::Paid,
            2 => crate::ResolutionPaymentOutcome::Declined,
            tag => return Err(unknown("resolution payment outcome", tag)),
        };
        Ok(crate::ResolutionPaymentDefinition {
            cost,
            payer,
            effect_on,
            preparation_program: decode_option_id(decoder)?,
            alternate_program: decode_option_id(decoder)?,
        })
    })
}
