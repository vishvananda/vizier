#![forbid(clippy::wildcard_enum_match_arm)]

use super::super::{WireErrorKind, bounded};
use super::{
    CardComponentState, ComponentOrigin, CurrentCharacteristics, EventSeq, LastKnownState,
    ManaExpiry, ManaKind, ManaUnit, OwnerBindingState, RelationEndpoint, RelationKind,
    RelationSnapshot, RelationState, Timestamp, VisibilityScope, WireError, core,
    decode_ability_definition_id, decode_card_id, decode_card_name_id, decode_color_set,
    decode_component_id, decode_component_owner, decode_designation, decode_duration,
    decode_entity, decode_game_id, decode_keyword_ability_id, decode_lki_id,
    decode_mana_restriction_id, decode_mana_rider_id, decode_object, decode_object_id,
    decode_owner_binding_id, decode_owner_binding_kind_id, decode_player, decode_reference,
    decode_region_id, decode_seat_id, decode_source, decode_team_id, decode_text_word_substitution,
    decode_type_line, encode_ability_definition_id, encode_card_id, encode_card_name_id,
    encode_component_id, encode_component_owner, encode_designation, encode_duration,
    encode_entity, encode_game_id, encode_keyword_ability_id, encode_lki_id,
    encode_mana_restriction_id, encode_mana_rider_id, encode_object, encode_object_id,
    encode_owner_binding_id, encode_owner_binding_kind_id, encode_player, encode_reference,
    encode_region_id, encode_seat_id, encode_source, encode_team_id, encode_text_word_substitution,
    encode_type_line, required, wire,
};
use crate::state::{ManaCastRestriction, ManaCombination, ManaPick};
use vizier_content_magic::LandType;
#[path = "object_characteristics_mana.rs"]
mod mana_replacement;
use mana_replacement::{decode_mana_replacement, encode_mana_replacement};

pub(crate) fn encode_component(value: &CardComponentState) -> wire::CardComponentState {
    let CardComponentState {
        id,
        owner,
        definition,
        origin,
        current_object,
        designations,
    } = value;
    wire::CardComponentState {
        id: Some(encode_component_id(*id)),
        owner: Some(encode_component_owner(*owner)),
        definition: Some(encode_card_id(*definition)),
        origin: Some(encode_origin(*origin)),
        current_object: current_object.map(encode_object_id),
        designations: designations.iter().map(encode_designation).collect(),
    }
}

pub(crate) fn decode_component(
    value: wire::CardComponentState,
) -> Result<CardComponentState, WireError> {
    Ok(CardComponentState {
        id: decode_component_id(value.id, "component.id")?,
        owner: decode_component_owner(required(value.owner, "component.owner")?)?,
        definition: decode_card_id(value.definition, "component.definition")?,
        origin: decode_origin(required(value.origin, "component.origin")?)?,
        current_object: value.current_object.map(decode_object_id).transpose()?,
        designations: value
            .designations
            .into_iter()
            .map(decode_designation)
            .collect::<Result<_, _>>()?,
    })
}

pub(crate) fn encode_origin(value: ComponentOrigin) -> wire::ComponentOrigin {
    use wire::component_origin::Kind;
    wire::ComponentOrigin {
        kind: Some(match value {
            ComponentOrigin::Deck { seat, slot } => Kind::Deck(wire::DeckOrigin {
                seat: Some(encode_seat_id(seat)),
                slot,
            }),
            ComponentOrigin::OutsideGame => Kind::OutsideGame(wire::Empty {}),
            ComponentOrigin::CreatedByRule { event } => {
                Kind::CreatedByRule(core::EventSeq { value: event.0 })
            }
            ComponentOrigin::CarriedIntoRestart { event } => {
                Kind::CarriedIntoRestart(core::EventSeq { value: event.0 })
            }
            ComponentOrigin::Scenario { slot } => Kind::ScenarioSlot(slot),
        }),
    }
}

pub(crate) fn decode_origin(value: wire::ComponentOrigin) -> Result<ComponentOrigin, WireError> {
    use wire::component_origin::Kind;
    match required(value.kind, "component_origin.kind")? {
        Kind::Deck(value) => Ok(ComponentOrigin::Deck {
            seat: decode_seat_id(value.seat, "component_origin.deck.seat")?,
            slot: value.slot,
        }),
        Kind::OutsideGame(_) => Ok(ComponentOrigin::OutsideGame),
        Kind::CreatedByRule(value) => Ok(ComponentOrigin::CreatedByRule {
            event: EventSeq(value.value),
        }),
        Kind::CarriedIntoRestart(value) => Ok(ComponentOrigin::CarriedIntoRestart {
            event: EventSeq(value.value),
        }),
        Kind::ScenarioSlot(slot) => Ok(ComponentOrigin::Scenario { slot }),
    }
}

pub(crate) fn encode_owner_binding(value: &OwnerBindingState) -> wire::OwnerBindingState {
    let OwnerBindingState {
        id,
        game,
        kind,
        effective_owner,
        source,
        changed_at,
        retired_at,
    } = value;
    wire::OwnerBindingState {
        id: Some(encode_owner_binding_id(*id)),
        game: Some(encode_game_id(*game)),
        kind: Some(encode_owner_binding_kind_id(*kind)),
        effective_owner: Some(encode_player(*effective_owner)),
        source: Some(encode_source(source)),
        changed_at: Some(core::EventSeq {
            value: changed_at.0,
        }),
        retired_at: retired_at.map(|value| core::EventSeq { value: value.0 }),
    }
}

pub(crate) fn decode_owner_binding(
    value: wire::OwnerBindingState,
) -> Result<OwnerBindingState, WireError> {
    Ok(OwnerBindingState {
        id: decode_owner_binding_id(value.id, "owner_binding.id")?,
        game: decode_game_id(value.game, "game")?,
        kind: decode_owner_binding_kind_id(value.kind, "owner_binding.kind")?,
        effective_owner: decode_player(required(
            value.effective_owner,
            "owner_binding.effective_owner",
        )?),
        source: decode_source(required(value.source, "owner_binding.source")?)?,
        changed_at: EventSeq(required(value.changed_at, "owner_binding.changed_at")?.value),
        retired_at: value.retired_at.map(|value| EventSeq(value.value)),
    })
}

pub(crate) fn encode_mana(value: &ManaUnit) -> wire::ManaUnit {
    let ManaUnit {
        kind,
        amount,
        source,
        produced_by,
        restrictions,
        cast_only,
        riders,
        snow,
        expires,
    } = value;
    wire::ManaUnit {
        kind: encode_mana_kind(*kind),
        amount: amount.get(),
        source: Some(encode_reference(source)),
        produced_by: Some(core::EventSeq {
            value: produced_by.0,
        }),
        restrictions: restrictions
            .iter()
            .copied()
            .map(encode_mana_restriction_id)
            .collect(),
        riders: riders.iter().copied().map(encode_mana_rider_id).collect(),
        snow: *snow,
        expiry: encode_mana_expiry(*expires),
        cast_only: cast_only
            .as_ref()
            .map(|restriction| wire::ManaCastRestriction {
                spell: restriction.spell.as_ref().map(encode_reference),
            }),
    }
}

pub(crate) fn decode_mana(value: wire::ManaUnit) -> Result<ManaUnit, WireError> {
    Ok(ManaUnit {
        kind: decode_mana_kind(value.kind)?,
        amount: value.amount.into(),
        source: decode_reference(required(value.source, "mana.source")?)?,
        produced_by: EventSeq(required(value.produced_by, "mana.produced_by")?.value),
        restrictions: value
            .restrictions
            .into_iter()
            .map(|value| decode_mana_restriction_id(Some(value), "mana.restrictions"))
            .collect::<Result<_, _>>()?,
        cast_only: value
            .cast_only
            .map(|restriction| {
                Ok::<_, WireError>(ManaCastRestriction {
                    spell: restriction.spell.map(decode_reference).transpose()?,
                })
            })
            .transpose()?,
        riders: value
            .riders
            .into_iter()
            .map(|value| decode_mana_rider_id(Some(value), "mana.riders"))
            .collect::<Result<_, _>>()?,
        snow: value.snow,
        expires: decode_mana_expiry(value.expiry)?,
    })
}

/// The kind field of an activation. A combination leaves it empty.
pub(crate) fn encode_pick_kind(value: Option<ManaPick>) -> Option<i32> {
    value.and_then(ManaPick::kind).map(encode_mana_kind)
}

// Combinations occupy only the low 30 bits. With the kind present, use a
// distinct tag and one byte naming the chosen replacement outcome.
const REPLACEMENT_PICK: u32 = 1 << 30;

/// The combination or replacement-order field of an activation.
pub(crate) fn encode_pick_combination(value: Option<ManaPick>) -> Option<u32> {
    match value {
        Some(ManaPick::Combination(combination)) => Some(combination.code()),
        Some(ManaPick::Replacement { amount_index, .. }) => {
            Some(REPLACEMENT_PICK | u32::from(amount_index))
        }
        Some(ManaPick::Kind(_)) | None => None,
    }
}

/// A replacement pick names its kind. A mixed combination must omit it.
pub(crate) fn decode_mana_pick(
    kind: Option<i32>,
    combination: Option<u32>,
) -> Result<Option<ManaPick>, WireError> {
    match (kind, combination) {
        (kind, None) => Ok(kind.map(decode_mana_kind).transpose()?.map(ManaPick::Kind)),
        (None, Some(code)) => ManaCombination::from_code(code)
            .map(|combination| Some(ManaPick::Combination(combination)))
            .ok_or_else(|| {
                WireError::new(super::super::WireErrorKind::UnknownEnum, "mana.combination")
            }),
        (Some(kind), Some(code)) if code & !0xff == REPLACEMENT_PICK => {
            Ok(Some(ManaPick::Replacement {
                kind: decode_mana_kind(kind)?,
                amount_index: code.to_le_bytes()[0],
            }))
        }
        (Some(_), Some(_)) => Err(WireError::new(
            super::super::WireErrorKind::UnknownEnum,
            "mana.combination",
        )),
    }
}

pub(crate) const fn encode_mana_kind(value: ManaKind) -> i32 {
    match value {
        ManaKind::White => wire::ManaKind::White as i32,
        ManaKind::Blue => wire::ManaKind::Blue as i32,
        ManaKind::Black => wire::ManaKind::Black as i32,
        ManaKind::Red => wire::ManaKind::Red as i32,
        ManaKind::Green => wire::ManaKind::Green as i32,
        ManaKind::Colorless => wire::ManaKind::Colorless as i32,
    }
}

pub(crate) fn decode_mana_kind(value: i32) -> Result<ManaKind, WireError> {
    match wire::ManaKind::try_from(value) {
        Ok(wire::ManaKind::White) => Ok(ManaKind::White),
        Ok(wire::ManaKind::Blue) => Ok(ManaKind::Blue),
        Ok(wire::ManaKind::Black) => Ok(ManaKind::Black),
        Ok(wire::ManaKind::Red) => Ok(ManaKind::Red),
        Ok(wire::ManaKind::Green) => Ok(ManaKind::Green),
        Ok(wire::ManaKind::Colorless) => Ok(ManaKind::Colorless),
        Ok(wire::ManaKind::Unspecified) | Err(_) => Err(WireError::new(
            super::super::WireErrorKind::UnknownEnum,
            "mana.kind",
        )),
    }
}

pub(crate) const fn encode_mana_expiry(value: ManaExpiry) -> i32 {
    match value {
        ManaExpiry::Step => wire::ManaExpiry::Step as i32,
        ManaExpiry::Phase => wire::ManaExpiry::Phase as i32,
        ManaExpiry::Turn => wire::ManaExpiry::Turn as i32,
        ManaExpiry::Never => wire::ManaExpiry::Never as i32,
    }
}

pub(crate) fn decode_mana_expiry(value: i32) -> Result<ManaExpiry, WireError> {
    match wire::ManaExpiry::try_from(value) {
        Ok(wire::ManaExpiry::Step) => Ok(ManaExpiry::Step),
        Ok(wire::ManaExpiry::Phase) => Ok(ManaExpiry::Phase),
        Ok(wire::ManaExpiry::Turn) => Ok(ManaExpiry::Turn),
        Ok(wire::ManaExpiry::Never) => Ok(ManaExpiry::Never),
        Ok(wire::ManaExpiry::Unspecified) | Err(_) => Err(WireError::new(
            super::super::WireErrorKind::UnknownEnum,
            "mana.expiry",
        )),
    }
}

pub(crate) fn encode_relation(value: &RelationState) -> wire::RelationState {
    let RelationState {
        id,
        game,
        kind,
        from,
        to,
        source,
        created_at,
        duration,
    } = value;
    wire::RelationState {
        id: Some(encode_entity(*id)),
        game: Some(encode_game_id(*game)),
        kind: encode_relation_kind(*kind),
        from: Some(encode_endpoint(*from)),
        to: Some(encode_endpoint(*to)),
        source: Some(encode_source(source)),
        created_at: created_at.0,
        duration: Some(encode_duration(duration)),
    }
}

pub(crate) fn decode_relation(value: wire::RelationState) -> Result<RelationState, WireError> {
    Ok(RelationState {
        id: decode_entity(required(value.id, "relation.id")?)?,
        game: decode_game_id(value.game, "game")?,
        kind: decode_relation_kind(value.kind)?,
        from: decode_endpoint(required(value.from, "relation.from")?)?,
        to: decode_endpoint(required(value.to, "relation.to")?)?,
        source: decode_source(required(value.source, "relation.source")?)?,
        created_at: Timestamp(value.created_at),
        duration: decode_duration(required(value.duration, "relation.duration")?)?,
    })
}

pub(crate) const fn encode_relation_kind(value: RelationKind) -> i32 {
    match value {
        RelationKind::Attachment => wire::RelationKind::Attachment as i32,
        RelationKind::Paired => wire::RelationKind::Paired as i32,
        RelationKind::Protector => wire::RelationKind::Protector as i32,
        RelationKind::Goad => wire::RelationKind::Goad as i32,
        RelationKind::Creator => wire::RelationKind::Creator as i32,
        RelationKind::CombatOpponent => wire::RelationKind::CombatOpponent as i32,
        RelationKind::CombatBandmate => wire::RelationKind::CombatBandmate as i32,
        RelationKind::CombatAttacking => wire::RelationKind::CombatAttacking as i32,
        RelationKind::CombatBlocking => wire::RelationKind::CombatBlocking as i32,
        RelationKind::RingBearer => wire::RelationKind::RingBearer as i32,
        RelationKind::AttackingPlayer => wire::RelationKind::AttackingPlayer as i32,
        RelationKind::Goaded => wire::RelationKind::Goaded as i32,
    }
}

pub(crate) fn decode_relation_kind(value: i32) -> Result<RelationKind, WireError> {
    match wire::RelationKind::try_from(value) {
        Ok(wire::RelationKind::Attachment) => Ok(RelationKind::Attachment),
        Ok(wire::RelationKind::Paired) => Ok(RelationKind::Paired),
        Ok(wire::RelationKind::Protector) => Ok(RelationKind::Protector),
        Ok(wire::RelationKind::Goad) => Ok(RelationKind::Goad),
        Ok(wire::RelationKind::Creator) => Ok(RelationKind::Creator),
        Ok(wire::RelationKind::CombatOpponent) => Ok(RelationKind::CombatOpponent),
        Ok(wire::RelationKind::CombatBandmate) => Ok(RelationKind::CombatBandmate),
        Ok(wire::RelationKind::CombatAttacking) => Ok(RelationKind::CombatAttacking),
        Ok(wire::RelationKind::CombatBlocking) => Ok(RelationKind::CombatBlocking),
        Ok(wire::RelationKind::RingBearer) => Ok(RelationKind::RingBearer),
        Ok(wire::RelationKind::AttackingPlayer) => Ok(RelationKind::AttackingPlayer),
        Ok(wire::RelationKind::Goaded) => Ok(RelationKind::Goaded),
        Ok(wire::RelationKind::Unspecified) | Err(_) => Err(WireError::new(
            super::super::WireErrorKind::UnknownEnum,
            "relation.kind",
        )),
    }
}

pub(crate) fn encode_endpoint(value: RelationEndpoint) -> wire::RelationEndpoint {
    use wire::relation_endpoint::Kind;
    wire::RelationEndpoint {
        kind: Some(match value {
            RelationEndpoint::Object(value) => Kind::Object(encode_object_id(value)),
            RelationEndpoint::Component(value) => Kind::Component(encode_component_id(value)),
            RelationEndpoint::Player(value) => Kind::Player(encode_player(value)),
            RelationEndpoint::Team(value) => Kind::Team(encode_team_id(value)),
            RelationEndpoint::Region(value) => Kind::Region(encode_region_id(value)),
            RelationEndpoint::Effect(value) => Kind::Effect(encode_entity(value)),
        }),
    }
}

pub(crate) fn decode_endpoint(
    value: wire::RelationEndpoint,
) -> Result<RelationEndpoint, WireError> {
    use wire::relation_endpoint::Kind;
    match required(value.kind, "relation_endpoint.kind")? {
        Kind::Object(value) => decode_object_id(value).map(RelationEndpoint::Object),
        Kind::Component(value) => Ok(RelationEndpoint::Component(decode_component_id(
            Some(value),
            "relation_endpoint.component",
        )?)),
        Kind::Player(value) => Ok(RelationEndpoint::Player(decode_player(value))),
        Kind::Team(value) => Ok(RelationEndpoint::Team(decode_team_id(
            Some(value),
            "relation_endpoint.team",
        )?)),
        Kind::Region(value) => Ok(RelationEndpoint::Region(decode_region_id(
            Some(value),
            "relation_endpoint.region",
        )?)),
        Kind::Effect(value) => decode_entity(value).map(RelationEndpoint::Effect),
    }
}

pub(crate) fn encode_lki(value: &LastKnownState) -> wire::LastKnownState {
    let LastKnownState {
        id,
        game,
        observed_at,
        object,
        effective_owner,
        characteristics,
        relations,
        visibility,
    } = value;
    wire::LastKnownState {
        id: Some(encode_lki_id(*id)),
        game: Some(encode_game_id(*game)),
        observed_at: Some(core::EventSeq {
            value: observed_at.0,
        }),
        object: Some(encode_object(object)),
        effective_owner: Some(encode_player(*effective_owner)),
        characteristics: Some(encode_characteristics(characteristics)),
        relations: relations.iter().map(encode_relation_snapshot).collect(),
        visibility: Some(encode_visibility_scope(visibility)),
    }
}

pub(crate) fn decode_lki(value: wire::LastKnownState) -> Result<LastKnownState, WireError> {
    Ok(LastKnownState {
        id: decode_lki_id(value.id, "lki.id")?,
        game: decode_game_id(value.game, "game")?,
        observed_at: EventSeq(required(value.observed_at, "lki.observed_at")?.value),
        object: decode_object(required(value.object, "lki.object")?)?,
        effective_owner: decode_player(required(value.effective_owner, "lki.owner")?),
        characteristics: vizier_core::Shared::new(decode_characteristics(required(
            value.characteristics,
            "lki.characteristics",
        )?)?),
        relations: value
            .relations
            .into_iter()
            .map(decode_relation_snapshot)
            .collect::<Result<_, WireError>>()?,
        visibility: decode_visibility_scope(required(value.visibility, "lki.visibility")?)?,
    })
}

pub(crate) fn encode_relation_snapshot(value: &RelationSnapshot) -> wire::RelationSnapshot {
    let RelationSnapshot { kind, from, to } = value;
    wire::RelationSnapshot {
        kind: encode_relation_kind(*kind),
        from: Some(encode_endpoint(*from)),
        to: Some(encode_endpoint(*to)),
    }
}

pub(crate) fn decode_relation_snapshot(
    value: wire::RelationSnapshot,
) -> Result<RelationSnapshot, WireError> {
    Ok(RelationSnapshot {
        kind: decode_relation_kind(value.kind)?,
        from: decode_endpoint(required(value.from, "relation_snapshot.from")?)?,
        to: decode_endpoint(required(value.to, "relation_snapshot.to")?)?,
    })
}

pub(crate) fn encode_visibility_scope(value: &VisibilityScope) -> wire::VisibilityScope {
    use wire::visibility_scope::Kind;

    let kind = match value {
        VisibilityScope::Public => Kind::Public(wire::Empty {}),
        VisibilityScope::Players(players) => Kind::Players(wire::PlayerList {
            values: players.iter().copied().map(encode_player).collect(),
        }),
        VisibilityScope::Private => Kind::Private(wire::Empty {}),
    };
    wire::VisibilityScope { kind: Some(kind) }
}

pub(crate) fn decode_visibility_scope(
    value: wire::VisibilityScope,
) -> Result<VisibilityScope, WireError> {
    use wire::visibility_scope::Kind;

    match required(value.kind, "visibility_scope.kind")? {
        Kind::Public(_) => Ok(VisibilityScope::Public),
        Kind::Players(players) => Ok(VisibilityScope::Players(
            players.values.into_iter().map(decode_player).collect(),
        )),
        Kind::Private(_) => Ok(VisibilityScope::Private),
    }
}

pub(crate) fn encode_characteristics(
    value: &CurrentCharacteristics,
) -> wire::CurrentCharacteristics {
    let CurrentCharacteristics {
        name,
        colors,
        type_line,
        abilities,
        keywords,
        controller,
        power,
        toughness,
        base,
        loyalty,
        defense,
        text_substitutions,
        mana_replacements,
        landwalk_land_types,
        landwalk_snow_land_types,
    } = value;
    wire::CurrentCharacteristics {
        name: Some(encode_card_name_id(*name)),
        color_bits: u32::from(colors.bits()),
        type_line: Some(encode_type_line(type_line)),
        abilities: abilities
            .iter()
            .copied()
            .map(encode_ability_definition_id)
            .collect(),
        keywords: keywords
            .iter()
            .copied()
            .map(encode_keyword_ability_id)
            .collect(),
        controller: controller.map(encode_player),
        power: power.map(vizier_core::CheckedI64::get),
        toughness: toughness.map(vizier_core::CheckedI64::get),
        base_power: base.map(|(power, _)| power.get()),
        base_toughness: base.map(|(_, toughness)| toughness.get()),
        loyalty: loyalty.map(vizier_core::CheckedI64::get),
        defense: defense.map(vizier_core::CheckedI64::get),
        text_substitutions: text_substitutions
            .iter()
            .copied()
            .map(encode_text_word_substitution)
            .collect(),
        mana_replacements: mana_replacements
            .iter()
            .copied()
            .map(encode_mana_replacement)
            .collect(),
        landwalk_land_types: landwalk_land_types
            .iter()
            .copied()
            .map(|land_type| i32::from(land_type.tag()))
            .collect(),
        landwalk_snow_land_types: landwalk_snow_land_types
            .iter()
            .copied()
            .map(|land_type| i32::from(land_type.tag()))
            .collect(),
    }
}

pub(crate) fn decode_characteristics(
    value: wire::CurrentCharacteristics,
) -> Result<CurrentCharacteristics, WireError> {
    let type_counts = value.type_line.as_ref().map_or([0; 3], |line| {
        [
            line.supertypes.len(),
            line.card_types.len(),
            line.subtypes.len(),
        ]
    });
    bounded(
        type_counts
            .into_iter()
            .chain([
                value.abilities.len(),
                value.keywords.len(),
                value.text_substitutions.len(),
                value.mana_replacements.len(),
                value.landwalk_land_types.len(),
                value.landwalk_snow_land_types.len(),
            ])
            .fold(0usize, usize::saturating_add),
        "characteristics.collections",
    )?;
    Ok(CurrentCharacteristics {
        name: decode_card_name_id(value.name, "characteristics.name")?,
        colors: decode_color_set(value.color_bits)?,
        type_line: decode_type_line(required(value.type_line, "characteristics.type_line")?)?,
        abilities: value
            .abilities
            .into_iter()
            .map(|value| decode_ability_definition_id(Some(value), "characteristics.abilities"))
            .collect::<Result<_, _>>()?,
        keywords: value
            .keywords
            .into_iter()
            .map(|value| decode_keyword_ability_id(Some(value), "characteristics.keywords"))
            .collect::<Result<_, _>>()?,
        controller: value.controller.map(decode_player),
        power: value.power.map(Into::into),
        toughness: value.toughness.map(Into::into),
        base: decode_base(value.base_power, value.base_toughness)?,
        loyalty: value.loyalty.map(Into::into),
        defense: value.defense.map(Into::into),
        text_substitutions: value
            .text_substitutions
            .into_iter()
            .map(decode_text_word_substitution)
            .collect::<Result<_, _>>()?,
        mana_replacements: value
            .mana_replacements
            .into_iter()
            .map(decode_mana_replacement)
            .collect::<Result<_, _>>()?,
        landwalk_land_types: value
            .landwalk_land_types
            .into_iter()
            .map(|value| decode_land_type(value, "characteristics.landwalk_land_types"))
            .collect::<Result<_, _>>()?,
        landwalk_snow_land_types: value
            .landwalk_snow_land_types
            .into_iter()
            .map(|value| decode_land_type(value, "characteristics.landwalk_snow_land_types"))
            .collect::<Result<_, _>>()?,
    })
}

fn decode_base(
    power: Option<i64>,
    toughness: Option<i64>,
) -> Result<Option<(vizier_core::CheckedI64, vizier_core::CheckedI64)>, WireError> {
    match (power, toughness) {
        (Some(power), Some(toughness)) => Ok(Some((power.into(), toughness.into()))),
        (None, None) => Ok(None),
        (Some(_), None) | (None, Some(_)) => Err(WireError::new(
            WireErrorKind::MissingField,
            "characteristics.base",
        )),
    }
}

fn decode_land_type(value: i32, field: &'static str) -> Result<LandType, WireError> {
    LandType::from_runtime_tag(i64::from(value))
        .ok_or_else(|| WireError::new(WireErrorKind::UnknownEnum, field))
}

#[cfg(test)]
mod tests {
    use vizier_content_magic::{BasicLandType, CardNameId, ColorSet, ManaColor, TypeLine};

    use super::*;
    use crate::state::{Color, TextWordSubstitution};

    #[test]
    fn combat_opponent_relation_kind_round_trips() {
        let encoded = encode_relation_kind(RelationKind::CombatOpponent);
        assert_eq!(
            decode_relation_kind(encoded).expect("combat-opponent relation kind"),
            RelationKind::CombatOpponent
        );
    }

    #[test]
    fn land_tap_replacement_wire_separates_orders_and_rejects_unknown_tags() {
        let kind = Some(encode_mana_kind(ManaKind::Black));
        for amount_index in [0, 1, 255] {
            let pick = Some(ManaPick::Replacement {
                kind: ManaKind::Black,
                amount_index,
            });
            let code = encode_pick_combination(pick);
            assert_eq!(encode_pick_kind(pick), kind);
            assert_eq!(decode_mana_pick(kind, code).unwrap(), pick);
            assert!(decode_mana_pick(None, code).is_err());
            assert!(decode_mana_pick(Some(i32::MAX), code).is_err());
        }
        for code in [0, 65, REPLACEMENT_PICK | 256, u32::MAX] {
            assert!(decode_mana_pick(kind, Some(code)).is_err());
        }
    }

    #[test]
    fn mana_cast_restriction_round_trips_and_refuses_invalid_references() {
        let mut unit = ManaUnit {
            kind: ManaKind::Colorless,
            amount: 1.into(),
            source: crate::state::ObjectReference::Live(vizier_core::ObjectId::from_parts(0, 1)),
            produced_by: EventSeq(2),
            restrictions: Vec::new(),
            riders: Vec::new(),
            snow: false,
            cast_only: None,
            expires: ManaExpiry::Step,
        };
        let spell = crate::state::ObjectReference::Live(vizier_core::ObjectId::from_parts(1, 2));
        let unrestricted = encode_mana(&unit);
        for spell in [None, Some(spell)] {
            unit.cast_only = Some(ManaCastRestriction { spell });
            let encoded = encode_mana(&unit);
            assert_ne!(encoded, unrestricted);
            assert_eq!(decode_mana(encoded).unwrap(), unit);
        }
        let mut invalid = encode_mana(&unit);
        invalid.cast_only.as_mut().unwrap().spell = Some(wire::ObjectReference::default());
        assert!(decode_mana(invalid).is_err());
    }

    #[test]
    fn current_characteristics_preserve_typed_text_substitutions() {
        let expected = characteristics();
        assert_eq!(
            decode_characteristics(encode_characteristics(&expected)).expect("characteristics"),
            expected
        );
    }

    fn characteristics() -> CurrentCharacteristics {
        CurrentCharacteristics {
            name: CardNameId::from_index(4),
            colors: ColorSet::from_bits(0b1_0010).expect("colors"),
            type_line: TypeLine {
                supertypes: vizier_content_magic::TypeList::default(),
                card_types: vizier_content_magic::TypeList::default(),
                subtypes: vizier_content_magic::TypeList::default(),
            },
            abilities: vizier_content_magic::TypeList::default(),
            keywords: vizier_content_magic::TypeList::default(),
            controller: Some(vizier_core::PlayerId(1)),
            power: None,
            toughness: None,
            base: None,
            loyalty: None,
            defense: None,
            text_substitutions: vec![
                TextWordSubstitution::BasicLandType {
                    from: BasicLandType::Island,
                    to: BasicLandType::Forest,
                },
                TextWordSubstitution::Color {
                    from: Color::Red,
                    to: Color::Green,
                },
            ],
            mana_replacements: vec![
                (BasicLandType::Forest, ManaColor::Green),
                (BasicLandType::Island, ManaColor::Red),
                (BasicLandType::Forest, ManaColor::Green),
                (BasicLandType::Plains, ManaColor::Colorless),
            ],
            landwalk_land_types: vec![LandType::Island, LandType::Desert],
            landwalk_snow_land_types: vec![LandType::Plains, LandType::PowerPlant],
        }
    }

    #[test]
    fn current_characteristics_reject_unknown_and_excess_mana_landwalk_facts() {
        use super::super::super::{MAXIMUM_COLLECTION_ITEMS, WireErrorKind};
        let valid = encode_characteristics(&characteristics());
        for invalid in [0, 999] {
            for index in 0..4 {
                let mut value = valid.clone();
                match index {
                    0 => value.mana_replacements[0].land_type = invalid,
                    1 => value.mana_replacements[0].mana_kind = invalid,
                    2 => value.landwalk_land_types[0] = invalid,
                    3 => value.landwalk_snow_land_types[0] = invalid,
                    _ => unreachable!(),
                }
                assert_eq!(
                    decode_characteristics(value).unwrap_err().kind,
                    WireErrorKind::UnknownEnum
                );
            }
        }
        let mut value = valid;
        value.landwalk_land_types = vec![0; MAXIMUM_COLLECTION_ITEMS + 1];
        assert_eq!(
            decode_characteristics(value).unwrap_err().kind,
            WireErrorKind::CollectionTooLarge
        );
    }
}
