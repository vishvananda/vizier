use super::{
    ActivationTiming, ArtifactError, Decoder, Encoder, TriggerStep, decode_trigger_step, unknown,
};

pub(super) fn encode(encoder: &mut Encoder, value: ActivationTiming) {
    encoder.u8(value.tag());
    if let ActivationTiming::Step {
        step,
        on_activators_turn,
    } = value
        && step != TriggerStep::Upkeep
    {
        encoder.u8(step.tag());
        encoder.bool(on_activators_turn);
    }
}

pub(super) fn decode(decoder: &mut Decoder<'_>) -> Result<ActivationTiming, ArtifactError> {
    Ok(match decoder.u8()? {
        1 => ActivationTiming::Any,
        2 => ActivationTiming::during_step(TriggerStep::Upkeep, true),
        7 => ActivationTiming::during_step(TriggerStep::Upkeep, false),
        3 => ActivationTiming::ControllerTurn,
        4 => ActivationTiming::OpponentTurnBeforeAttackers,
        5 => ActivationTiming::Combat,
        6 => ActivationTiming::Sorcery,
        8 => ActivationTiming::ContinuouslyControlledSinceTurnStart,
        10 => ActivationTiming::BeforeAttackers,
        11 => ActivationTiming::ActivatorTurnBeforeAttackers,
        12 => ActivationTiming::Instant,
        9 => {
            let step = decode_trigger_step(decoder.u8()?)?;
            let on_activators_turn = decoder.bool()?;
            if step == TriggerStep::Upkeep {
                return Err(ArtifactError::InvalidReference);
            }
            ActivationTiming::during_step(step, on_activators_turn)
        }
        value => return Err(unknown("activation timing", value)),
    })
}
