//! Format setup designates physical cards, not card definitions or eligibility:
//! commanders, and the lit numbers of Attraction cards.
use crate::ComplianceError;
use std::collections::BTreeMap;
use vizier_content_magic::CardDeckRestriction;
use vizier_core::{CheckedI64, ObjectId, PlayerId};
use vizier_magic::state::{
    ATTRACTION_LIGHTS, DesignationOccurrenceId, DesignationState, Duration, MagicStateRecord,
    ObjectState, RuleTag, RulesSource, Timestamp, TypedValue,
};
use vizier_protocol::vizier::test::compliance::v1 as proto;

pub(super) fn apply(
    record: &mut MagicStateRecord,
    state: &proto::StateDescriptor,
    players: &BTreeMap<String, PlayerId>,
    objects: &BTreeMap<String, ObjectId>,
    pack: &vizier_magic::CardPack,
) -> Result<(), ComplianceError> {
    for descriptor in &state.objects {
        let Some(player) = &descriptor.commander else {
            continue;
        };
        let player = *players
            .get(player)
            .ok_or_else(|| ComplianceError::invalid("unknown commander player"))?;
        let object = record
            .objects()
            .get(objects[&descriptor.alias])
            .ok_or_else(|| ComplianceError::fault("missing commander object"))?;
        let card = object
            .representation
            .card_like()
            .ok_or_else(|| ComplianceError::invalid("commander must be a physical card"))?;
        let [component] = card.components() else {
            return Err(ComplianceError::invalid(
                "commander setup requires one physical card",
            ));
        };
        let component = *component;
        let card = record
            .components
            .get(component)
            .ok_or_else(|| ComplianceError::fault("missing commander component"))?;
        if pack.can_be_commander(card.definition) != Some(true) {
            return Err(ComplianceError::invalid(
                "designated card is not eligible as commander",
            ));
        }
        let after = vizier_magic::state::commander::plan_designation(
            card,
            player,
            DesignationOccurrenceId(u64::from(component.index()) + 1),
            Timestamp(0),
        )
        .ok_or_else(|| {
            ComplianceError::invalid("commander must be owned by its designating player")
        })?;
        record
            .components
            .get_mut(component)
            .expect("checked component")
            .designations = after;
    }
    Ok(())
}

/// Rule 717.1: each Attraction card shows the lit numbers of one printing.
pub(super) fn light_attractions(
    record: &mut MagicStateRecord,
    state: &proto::StateDescriptor,
    objects: &BTreeMap<String, ObjectId>,
    pack: &vizier_magic::CardPack,
) -> Result<(), ComplianceError> {
    for descriptor in &state.objects {
        if descriptor.attraction_lights.is_empty() {
            continue;
        }
        let bits = descriptor
            .attraction_lights
            .iter()
            .fold(0_u8, |bits, number| bits | (1 << number));
        let component = record
            .objects()
            .get(objects[&descriptor.alias])
            .and_then(|object| object.representation.card_like())
            .and_then(|card| card.components().first().copied())
            .ok_or_else(|| ComplianceError::invalid("lit numbers belong to a physical card"))?;
        let card = record
            .components
            .get(component)
            .ok_or_else(|| ComplianceError::fault("missing Attraction component"))?;
        let printed = pack
            .catalog()
            .card(card.definition)
            .is_some_and(|definition| {
                definition
                    .deck_restrictions
                    .contains(&CardDeckRestriction::AttractionLights(bits))
            });
        if !printed {
            return Err(ComplianceError::invalid(
                "no printing of this card shows these lit numbers",
            ));
        }
        record
            .components
            .get_mut(component)
            .expect("checked component")
            .designations
            .push(DesignationState {
                id: DesignationOccurrenceId(u64::from(component.index()) + 1),
                kind: ATTRACTION_LIGHTS,
                slot: 0,
                value: TypedValue::Integer(CheckedI64::new(i64::from(bits))),
                source: RulesSource::Rule(RuleTag(717)),
                created_at: Timestamp(0),
                duration: Duration::Permanent,
            });
    }
    Ok(())
}

/// Rule 702.106a: a conspiracy with hidden agenda starts face down in the
/// command zone, with its secretly chosen name.
pub(super) fn hide_agenda(
    object: &mut ObjectState,
    names: &[String],
    pack: &vizier_magic::CardPack,
) -> Result<(), ComplianceError> {
    let [name] = names else {
        if names.is_empty() {
            return Ok(());
        }
        return Err(ComplianceError::unsupported(
            "a conspiracy with two chosen names",
        ));
    };
    let name = pack
        .catalog()
        .registries
        .card_names
        .id_for(name)
        .ok_or_else(|| ComplianceError::invalid("the pack has no card of the chosen name"))?;
    vizier_magic::state::agenda::hide(object, name)
        .ok_or_else(|| ComplianceError::invalid("a hidden agenda belongs to a physical card"))
}
