use super::{
    ArtifactError, CardDefinition, ColorSet, Decoder, Encoder, FaceDefinition, decode_id,
    decode_ids, decode_option_mana_kinds, decode_option_number, decode_type_line, encode_id,
    encode_ids, encode_option_colors, encode_option_mana_kinds, encode_option_number,
    encode_option_string, encode_type_line,
};

#[derive(Clone, Copy)]
pub(super) struct Features(u16, bool);

const KEYWORD_ORDINALS_MARKER: u32 = 0xCA7A_01AA;

pub(super) fn encode_header(
    encoder: &mut Encoder,
    faces: &crate::CatalogTable<FaceDefinition>,
) -> bool {
    let present = faces.iter().any(|face| !face.keyword_ordinals.is_empty());
    if present {
        encoder.u32(KEYWORD_ORDINALS_MARKER);
    }
    present
}

pub(super) fn decode_header<'a>(
    decoder: &mut Decoder<'a>,
    bytes: &'a [u8],
) -> Result<(bool, &'a [u8]), ArtifactError> {
    if bytes.get(..4) == Some(KEYWORD_ORDINALS_MARKER.to_le_bytes().as_slice()) {
        decoder.u32()?;
        Ok((true, &bytes[4..]))
    } else {
        Ok((false, bytes))
    }
}

impl Features {
    pub(super) fn from_flags(flags: [bool; 9], keyword_ordinals: bool) -> Self {
        Self(
            flags
                .into_iter()
                .enumerate()
                .fold(0, |bits, (index, enabled)| {
                    bits | (u16::from(enabled) << index)
                }),
            keyword_ordinals,
        )
    }

    pub(super) const fn with_splice(self, enabled: bool) -> Self {
        Self(self.0 | ((enabled as u16) << 9), self.1)
    }

    const fn splice(self) -> bool {
        self.0 & 512 != 0
    }

    const fn sneak(self) -> bool {
        self.0 & 256 != 0
    }

    const fn evoke(self) -> bool {
        self.0 & 64 != 0
    }

    const fn buyback(self) -> bool {
        self.0 & 32 != 0
    }

    const fn kicker(self) -> bool {
        self.0 & 1 != 0
    }
    const fn flashback(self) -> bool {
        self.0 & 2 != 0
    }
    const fn suspend(self) -> bool {
        self.0 & 4 != 0
    }
    const fn bestow(self) -> bool {
        self.0 & 16 != 0
    }
    const fn mutate(self) -> bool {
        self.0 & 128 != 0
    }
    const fn madness(self) -> bool {
        self.0 & 8 != 0
    }
}

pub(super) fn encode(
    encoder: &mut Encoder,
    face: &FaceDefinition,
    features: Features,
    is_transform: bool,
) -> Result<(), ArtifactError> {
    encode_id(encoder, face.id);
    encode_id(encoder, face.card);
    encode_option_string(encoder, face.oracle_id.as_deref())?;
    encode_id(encoder, face.name);
    encode_id(encoder, face.mana_cost);
    if features.kicker() {
        match face.kicker_cost {
            None => encoder.u8(0),
            Some(cost) => {
                // Tag 3 is a kicker cost, paid once, with other components.
                let components = !face.kicker_additional_costs.is_empty();
                encoder.u8(match (cost.repeatable, components) {
                    // Tag 4 is two kicker costs, each paid at most once.
                    _ if cost.second.is_some() => 4,
                    (_, true) => 3,
                    (true, false) => 2,
                    (false, false) => 1,
                });
                encode_id(encoder, cost.mana_cost);
                if let Some(second) = cost.second {
                    encode_id(encoder, second);
                }
                if components {
                    super::encode_vec(
                        encoder,
                        &face.kicker_additional_costs,
                        super::additional_cost::encode,
                    )?;
                }
            }
        }
    }
    if features.bestow() {
        encoder.option(face.bestow_cost.as_ref(), |encoder, cost| {
            encode_id(encoder, *cost);
            Ok(())
        })?;
    }
    if features.flashback() {
        encoder.option(face.flashback_cost.as_ref(), |encoder, cost| {
            encode_id(encoder, *cost);
            Ok(())
        })?;
    }
    if features.suspend() {
        encoder.option(face.suspend.as_ref(), |encoder, suspend| {
            encoder.u32(suspend.time_counters);
            encode_id(encoder, suspend.cost);
            Ok(())
        })?;
    }
    if features.madness() {
        encoder.option(face.madness_cost.as_ref(), |encoder, cost| {
            encode_id(encoder, *cost);
            Ok(())
        })?;
    }
    if features.buyback() {
        encoder.option(face.buyback.as_ref(), |encoder, buyback| {
            encode_id(encoder, buyback.mana_cost);
            super::encode_vec(
                encoder,
                &buyback.additional_costs,
                super::additional_cost::encode,
            )
        })?;
    }
    if features.evoke() {
        encoder.option(face.evoke_cost.as_ref(), |encoder, cost| {
            encode_id(encoder, *cost);
            Ok(())
        })?;
        super::encode_vec(
            encoder,
            &face.evoke_additional_costs,
            super::additional_cost::encode,
        )?;
    }
    if features.sneak() {
        encoder.option(face.sneak_cost.as_ref(), |encoder, cost| {
            encode_id(encoder, *cost);
            Ok(())
        })?;
    }
    if features.mutate() {
        encoder.option(face.mutate.as_ref(), |encoder, mutate| {
            encode_id(encoder, mutate.cost);
            encoder.bool(mutate.from_graveyard);
            Ok(())
        })?;
    }
    if features.splice() {
        super::encode_vec(encoder, &face.splice, super::splice::encode)?;
    }
    encoder.u8(face.colors.bits());
    encoder.bool(face.colors_are_explicit);
    encode_option_colors(encoder, face.color_indicator)?;
    encode_option_mana_kinds(encoder, face.produced_mana.as_deref())?;
    encode_type_line(encoder, &face.type_line)?;
    encode_option_number(encoder, face.power.as_ref())?;
    encode_option_number(encoder, face.toughness.as_ref())?;
    encode_option_number(encoder, face.loyalty.as_ref())?;
    encode_option_number(encoder, face.defense.as_ref())?;
    encode_ids(encoder, &face.abilities)?;
    if is_transform {
        encode_ids(encoder, &face.keywords)?;
    }
    if features.1 {
        super::encode_vec(encoder, &face.keyword_ordinals, |encoder, ordinal| {
            encoder.u32(*ordinal);
            Ok(())
        })?;
    }
    Ok(())
}

pub(super) fn decode(
    decoder: &mut Decoder<'_>,
    features: Features,
    cards: &[CardDefinition],
    split_keywords: [Option<crate::KeywordAbilityId>; 2],
) -> Result<FaceDefinition, ArtifactError> {
    let mut kicker_additional_costs = Vec::new();
    let mut face = FaceDefinition {
        gift: None,
        id: decode_id(decoder)?,
        card: decode_id(decoder)?,
        oracle_id: decoder.option(Decoder::string)?,
        name: decode_id(decoder)?,
        mana_cost: decode_id(decoder)?,
        kicker_cost: if features.kicker() {
            match decoder.u8()? {
                0 => None,
                tag @ (1..=4) => {
                    let mana_cost = decode_id(decoder)?;
                    let cost = crate::KickerCost {
                        mana_cost,
                        repeatable: tag == 2,
                        second: (tag == 4).then(|| decode_id(decoder)).transpose()?,
                    };
                    if tag == 3 {
                        kicker_additional_costs = decoder.vec(super::additional_cost::decode)?;
                    }
                    Some(cost)
                }
                tag => {
                    return Err(ArtifactError::UnknownTag {
                        kind: "kicker_cost",
                        tag: u32::from(tag),
                    });
                }
            }
        } else {
            None
        },
        kicker_additional_costs,
        bestow_cost: if features.bestow() {
            decoder.option(decode_id)?
        } else {
            None
        },
        disturb_cost: None,
        converted_cast_cost: None,
        converted_cast_ordinal: None,
        mayhem: None,
        freerunning_cost: None,
        freerunning_additional_costs: Vec::new(),
        prowl_cost: None,
        spectacle_cost: None,
        freerunning_ordinal: None,
        prowl_ordinal: None,
        spectacle_ordinal: None,
        escape: None,
        harmonize_cost: None,
        flashback_additional_costs: Vec::new(),
        flashback_cost: if features.flashback() {
            decoder.option(decode_id)?
        } else {
            None
        },
        suspend: if features.suspend() {
            decoder.option(|decoder| {
                Ok(crate::SuspendDefinition {
                    time_counters: decoder.u32()?,
                    cost: decode_id(decoder)?,
                })
            })?
        } else {
            None
        },
        miracle_cost: None,
        graveyard_discard_permission: None,
        madness_cost: if features.madness() {
            decoder.option(decode_id)?
        } else {
            None
        },
        buyback: if features.buyback() {
            decoder.option(|decoder| {
                Ok(crate::BuybackDefinition {
                    mana_cost: decode_id(decoder)?,
                    additional_costs: decoder.vec(super::additional_cost::decode)?,
                })
            })?
        } else {
            None
        },
        evoke_cost: if features.evoke() {
            decoder.option(decode_id)?
        } else {
            None
        },
        evoke_additional_costs: if features.evoke() {
            decoder.vec(super::additional_cost::decode)?
        } else {
            Vec::new()
        },
        sneak_cost: if features.sneak() {
            decoder.option(decode_id)?
        } else {
            None
        },
        mutate: if features.mutate() {
            decoder.option(|decoder| {
                Ok(crate::MutateDefinition {
                    cost: decode_id(decoder)?,
                    from_graveyard: decoder.bool()?,
                })
            })?
        } else {
            None
        },
        splice: if features.splice() {
            decoder.vec(super::splice::decode)?
        } else {
            Vec::new()
        },
        colors: ColorSet::from_bits(decoder.u8()?).map_err(|_| ArtifactError::InvalidReference)?,
        colors_are_explicit: decoder.bool()?,
        color_indicator: decoder.option(|decoder| {
            ColorSet::from_bits(decoder.u8()?).map_err(|_| ArtifactError::InvalidReference)
        })?,
        produced_mana: decode_option_mana_kinds(decoder)?,
        type_line: decode_type_line(decoder)?,
        power: decode_option_number(decoder)?,
        toughness: decode_option_number(decoder)?,
        loyalty: decode_option_number(decoder)?,
        defense: decode_option_number(decoder)?,
        abilities: decode_ids(decoder)?,
        keywords: Vec::new(),
        keyword_ordinals: Vec::new(),
    };
    let index = usize::try_from(face.card.index()).map_err(|_| ArtifactError::InvalidReference)?;
    let card = cards
        .get(index)
        .filter(|card| card.id == face.card)
        .or_else(|| {
            cards
                .binary_search_by_key(&face.card, |card| card.id)
                .ok()
                .map(|index| &cards[index])
        })
        .ok_or(ArtifactError::InvalidReference)?;
    face.keywords = if super::face_keyword_scope::separate_keywords(card, split_keywords) {
        decode_ids(decoder)?
    } else {
        card.keywords.clone()
    };
    if features.1 {
        face.keyword_ordinals = decoder.vec(Decoder::u32)?;
    }
    Ok(face)
}

pub(super) fn validate_faces(catalog: &super::DefinitionCatalog) -> Result<(), ArtifactError> {
    use super::{check_id, require_id, require_ids};
    let has_keyword_ordinals = catalog
        .faces
        .iter()
        .any(|face| !face.keyword_ordinals.is_empty());
    for (index, face) in catalog.faces.indexed() {
        check_id(face.id, index)?;
        require_id(face.card, &catalog.cards)?;
        require_id(face.name, catalog.registries.card_names.entries().len())?;
        require_id(face.mana_cost, &catalog.costs)?;
        if let Some(cost) = face.sneak_cost {
            require_id(cost, &catalog.costs)?;
        }
        if let Some(cost) = face.evoke_cost {
            super::require_id(cost, &catalog.costs)?;
        }
        super::validate_additional_costs(catalog, &face.evoke_additional_costs)?;
        if let Some(cost) = face.kicker_cost {
            require_id(cost.mana_cost, &catalog.costs)?;
            if let Some(second) = cost.second {
                if cost.repeatable {
                    return Err(ArtifactError::InvalidReference);
                }
                require_id(second, &catalog.costs)?;
            }
        }
        super::validate_additional_costs(catalog, &face.kicker_additional_costs)?;
        // Components belong to a kicker cost that is paid once.
        if !face.kicker_additional_costs.is_empty()
            && face
                .kicker_cost
                .is_none_or(|cost| cost.repeatable || cost.second.is_some())
        {
            return Err(ArtifactError::InvalidReference);
        }
        if let Some(cost) = face.bestow_cost {
            require_id(cost, &catalog.costs)?;
        }
        if let Some(buyback) = &face.buyback {
            require_id(buyback.mana_cost, &catalog.costs)?;
        }
        if let Some(escape) = &face.escape {
            require_id(escape.cost, &catalog.costs)?;
            if escape.exile_count == 0 {
                return Err(ArtifactError::InvalidReference);
            }
        }
        if let Some(cost) = face.converted_cast_cost {
            require_id(cost, &catalog.costs)?;
            let card = catalog
                .card(face.card)
                .ok_or(ArtifactError::InvalidReference)?;
            if card.layout != crate::Layout::Transform
                || card.faces.len() != 2
                || card.default_face != face.id
            {
                return Err(ArtifactError::InvalidReference);
            }
        }
        if let Some(cost) = face.disturb_cost {
            require_id(cost, &catalog.costs)?;
            let card = catalog
                .card(face.card)
                .ok_or(ArtifactError::InvalidReference)?;
            if card.layout != crate::Layout::Transform
                || card.faces.len() != 2
                || card.default_face != face.id
            {
                return Err(ArtifactError::InvalidReference);
            }
        }
        if let Some(cost) = face.miracle_cost {
            require_id(cost, &catalog.costs)?;
        }
        if let Some(cost) = face.freerunning_cost {
            require_id(cost, &catalog.costs)?;
        }
        if !face.freerunning_additional_costs.is_empty() {
            super::validate_additional_costs(catalog, &face.freerunning_additional_costs)?;
            if !face.freerunning_cost.is_some_and(|cost| {
                catalog
                    .cost(cost)
                    .is_some_and(|mana| mana.symbols.is_empty())
            }) || !matches!(
                face.freerunning_additional_costs.as_slice(),
                [crate::AdditionalCostDefinition::ReturnPermanentsToHand {
                    count: crate::NumberExpr::Constant(1..),
                    ..
                }]
            ) {
                return Err(ArtifactError::InvalidReference);
            }
        }
        if let Some(cost) = face.prowl_cost {
            require_id(cost, &catalog.costs)?;
        }
        if let Some(cost) = face.spectacle_cost {
            require_id(cost, &catalog.costs)?;
        }
        if let Some(cost) = face.mayhem.as_ref().and_then(|mayhem| mayhem.cost) {
            require_id(cost, &catalog.costs)?;
        }
        if let Some(cost) = face.harmonize_cost {
            require_id(cost, &catalog.costs)?;
        }
        if let Some(cost) = face.flashback_cost {
            require_id(cost, &catalog.costs)?;
        }
        super::validate_additional_costs(catalog, &face.flashback_additional_costs)?;
        validate_flashback_costs(&face.flashback_additional_costs, face)?;
        if let Some(suspend) = face.suspend {
            require_id(suspend.cost, &catalog.costs)?;
        }
        super::mutate::validate(catalog, face)?;
        super::splice::validate(catalog, face)?;
        require_ids(&face.abilities, &catalog.abilities)?;
        require_ids(&face.keywords, catalog.registries.keywords.entries().len())?;
        if has_keyword_ordinals && face.keyword_ordinals.len() != face.keywords.len() {
            return Err(ArtifactError::InvalidReference);
        }
    }
    Ok(())
}

/// Parts other than mana belong to a flashback cost, and several of them must
/// form a list that one payment takes.
fn validate_flashback_costs(
    costs: &[crate::AdditionalCostDefinition],
    face: &FaceDefinition,
) -> Result<(), ArtifactError> {
    if costs.is_empty()
        || face.flashback_cost.is_some() && (costs.len() == 1 || crate::cost_list_payable(costs))
    {
        Ok(())
    } else {
        Err(ArtifactError::InvalidReference)
    }
}
