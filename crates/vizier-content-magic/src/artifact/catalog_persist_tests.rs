//! Persist's new condition must preserve the base's gift condition encoding.
use super::{Decoder, Encoder, values};
use crate::{CounterKind, TriggerConditionDefinition, TriggerDefinition};

pub(super) fn assert_persist_and_gift_conditions_round_trip(base: &TriggerDefinition) {
    let conditions = [
        TriggerConditionDefinition::SourceGiftPromised,
        TriggerConditionDefinition::SourceWasBargained,
        TriggerConditionDefinition::SourceHasNoCounter {
            counter: CounterKind::MinusOneMinusOne,
        },
        TriggerConditionDefinition::SourceHasNoCounter {
            counter: CounterKind::Charge,
        },
    ];
    let mut encodings = Vec::new();
    for condition in conditions {
        let mut trigger = base.clone();
        trigger.intervening_condition = Some(condition);
        let mut encoder = Encoder::default();
        values::encode_trigger(&mut encoder, &trigger).unwrap();
        let bytes = encoder.finish();
        assert!(!encodings.contains(&bytes));
        let mut decoder = Decoder::new(&bytes).unwrap();
        assert_eq!(values::decode_trigger(&mut decoder, true).unwrap(), trigger);
        decoder.finish().unwrap();
        encodings.push(bytes);
    }
}
