use super::{
    ArtifactError, Decoder, Encoder, TargetGroupDefinition, decode_target_predicate,
    encode_target_predicate, unknown,
};

pub(crate) fn encode_target(
    encoder: &mut Encoder,
    target: &TargetGroupDefinition,
) -> Result<(), ArtifactError> {
    encoder.reserve(0)?;
    encoder.u16(target.minimum);
    if let Some(counter) = target.maximum_source_counter {
        encoder.u16(u16::MAX);
        encoder.u8(counter.tag());
    }
    encoder.u16(target.maximum);
    encode_target_predicate(encoder, &target.predicate)?;
    encoder.bool(target.distinct);
    encoder.u8(match target.chooser {
        crate::TargetChooser::AbilityController => 1,
        crate::TargetChooser::AbilityControllerForEachOpponent => 3,
        crate::TargetChooser::AbilityControllerForEachPlayer => 4,
        crate::TargetChooser::OpponentChosenByAbilityController => 2,
        crate::TargetChooser::EventPlayer => 5,
        crate::TargetChooser::EventObjectController => 6,
        crate::TargetChooser::DefendingPlayer => 7,
        crate::TargetChooser::Random => 8,
        crate::TargetChooser::ControllerOfFirstTarget => 9,
    });
    Ok(())
}

pub(crate) fn decode_target(
    decoder: &mut Decoder<'_>,
) -> Result<TargetGroupDefinition, ArtifactError> {
    let minimum = decoder.u16()?;
    let encoded_maximum = decoder.u16()?;
    let (maximum_source_counter, maximum) = if encoded_maximum == u16::MAX {
        let tag = decoder.u8()?;
        let counter = crate::CounterKind::from_runtime_tag(i64::from(tag))
            .ok_or_else(|| unknown("target_maximum_counter", tag))?;
        (Some(counter), decoder.u16()?)
    } else {
        (None, encoded_maximum)
    };
    Ok(TargetGroupDefinition {
        maximum_source_counter,
        minimum,
        maximum,
        predicate: decode_target_predicate(decoder)?,
        distinct: decoder.bool()?,
        chooser: match decoder.u8()? {
            1 => crate::TargetChooser::AbilityController,
            2 => crate::TargetChooser::OpponentChosenByAbilityController,
            3 => crate::TargetChooser::AbilityControllerForEachOpponent,
            4 => crate::TargetChooser::AbilityControllerForEachPlayer,
            5 => crate::TargetChooser::EventPlayer,
            6 => crate::TargetChooser::EventObjectController,
            7 => crate::TargetChooser::DefendingPlayer,
            8 => crate::TargetChooser::Random,
            9 => crate::TargetChooser::ControllerOfFirstTarget,
            tag => return Err(unknown("target_chooser", tag)),
        },
    })
}
