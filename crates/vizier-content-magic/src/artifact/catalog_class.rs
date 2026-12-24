use super::{ArtifactError, Decoder, Encoder, decode_trigger_event, trigger_event_tag};
use crate::TriggerEventKind;
pub(in crate::artifact::catalog) fn encode_class_event(
    encoder: &mut Encoder,
    event: TriggerEventKind,
) {
    encoder.u8(trigger_event_tag(event));
    if let TriggerEventKind::LastCounterRemoved(counter)
    | TriggerEventKind::CountersPlaced(counter)
    | TriggerEventKind::CounterPlaced(counter)
    | TriggerEventKind::CounterRemoved(counter)
    | TriggerEventKind::CountersRemoved(counter) = event
    {
        encoder.u8(counter.tag());
    }
    if let TriggerEventKind::ClassLevel(level) | TriggerEventKind::SagaChapter(level) = event {
        encoder.u32(level);
    }
    if let TriggerEventKind::DungeonRoomEntered(room) = event {
        encoder.u16(room.0);
    }
    if let TriggerEventKind::PlayerAction(action) = event {
        encoder.u8(action.tag());
    }
    if let TriggerEventKind::ObjectAct(act) = event {
        encoder.u8(act.tag());
    }
}
pub(in crate::artifact::catalog) fn decode_class_event(
    decoder: &mut Decoder<'_>,
) -> Result<TriggerEventKind, ArtifactError> {
    let event = decode_trigger_event(decoder.u8()?)?;
    Ok(match event {
        TriggerEventKind::LastCounterRemoved(_) => TriggerEventKind::LastCounterRemoved(
            crate::CounterKind::from_runtime_tag(i64::from(decoder.u8()?))
                .ok_or(ArtifactError::InvalidReference)?,
        ),
        TriggerEventKind::CountersPlaced(_) => TriggerEventKind::CountersPlaced(
            crate::CounterKind::from_runtime_tag(i64::from(decoder.u8()?))
                .ok_or(ArtifactError::InvalidReference)?,
        ),
        TriggerEventKind::CounterPlaced(_) => TriggerEventKind::CounterPlaced(
            crate::CounterKind::from_runtime_tag(i64::from(decoder.u8()?))
                .ok_or(ArtifactError::InvalidReference)?,
        ),
        TriggerEventKind::CounterRemoved(_) => TriggerEventKind::CounterRemoved(
            crate::CounterKind::from_runtime_tag(i64::from(decoder.u8()?))
                .ok_or(ArtifactError::InvalidReference)?,
        ),
        TriggerEventKind::CountersRemoved(_) => TriggerEventKind::CountersRemoved(
            crate::CounterKind::from_runtime_tag(i64::from(decoder.u8()?))
                .ok_or(ArtifactError::InvalidReference)?,
        ),
        TriggerEventKind::ClassLevel(_) => TriggerEventKind::ClassLevel(decoder.u32()?),
        TriggerEventKind::SagaChapter(_) => TriggerEventKind::SagaChapter(decoder.u32()?),
        TriggerEventKind::DungeonRoomEntered(_) => {
            TriggerEventKind::DungeonRoomEntered(crate::dungeon::DungeonRoomId(decoder.u16()?))
        }
        TriggerEventKind::PlayerAction(_) => TriggerEventKind::PlayerAction(
            crate::PlayerAction::from_tag(decoder.u8()?).ok_or(ArtifactError::InvalidReference)?,
        ),
        TriggerEventKind::ObjectAct(_) => TriggerEventKind::ObjectAct(
            crate::ObjectAct::from_tag(decoder.u8()?).ok_or(ArtifactError::InvalidReference)?,
        ),
        _ => event,
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::{AbilityTrait, ActivationCondition, ActivationConditionValue};
    use std::collections::BTreeSet;
    pub(crate) fn class_metadata_round_trips() {
        let mut prior = b"VZCARD\0\0".to_vec();
        prior.extend_from_slice(&87u16.to_le_bytes());
        assert!(matches!(
            crate::load_cardpack(&prior),
            Err(ArtifactError::UnsupportedArtifactVersion(87))
        ));
        let traits = BTreeSet::from([
            AbilityTrait::ClassLevel(2),
            AbilityTrait::ClassLevel(17),
            AbilityTrait::TriggeredAbility,
            AbilityTrait::Equip,
        ]);
        let conditions = vec![ActivationCondition {
            value: ActivationConditionValue::SourceClassLevel,
            comparison: vizier_rules::IntegerComparison::Equal,
            operand: 16,
        }];
        let mut encoder = Encoder::default();
        super::super::encode_ability_traits(&mut encoder, &traits).unwrap();
        for event in [
            TriggerEventKind::ClassLevel(2),
            TriggerEventKind::ClassLevel(17),
            TriggerEventKind::BecomesPlotted,
            TriggerEventKind::DrawCard,
            TriggerEventKind::ZoneChange,
        ] {
            encode_class_event(&mut encoder, event);
        }
        super::super::super::activation_condition::encode(&mut encoder, &conditions).unwrap();
        let bytes = encoder.finish();
        let mut decoder = Decoder::new(&bytes).unwrap();
        assert_eq!(
            super::super::decode_ability_traits(&mut decoder).unwrap(),
            traits
        );
        for event in [
            TriggerEventKind::ClassLevel(2),
            TriggerEventKind::ClassLevel(17),
            TriggerEventKind::BecomesPlotted,
            TriggerEventKind::DrawCard,
            TriggerEventKind::ZoneChange,
        ] {
            assert_eq!(decode_class_event(&mut decoder).unwrap(), event);
        }
        assert_eq!(
            super::super::super::activation_condition::decode(&mut decoder).unwrap(),
            conditions
        );
        decoder.finish().unwrap();
    }
}
