//! Format setup designates physical cards, not card definitions or eligibility.
use crate::ComplianceError;
use std::collections::BTreeMap;
use vizier_core::{ObjectId, PlayerId};
use vizier_magic::state::{DesignationOccurrenceId, MagicStateRecord, Timestamp};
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
