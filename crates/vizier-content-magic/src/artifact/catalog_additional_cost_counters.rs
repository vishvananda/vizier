use crate::CounterKind;
use crate::artifact::codec::Encoder;
use crate::model::TargetPredicate;

use super::ArtifactError;

pub(super) fn encode_remove_counters(
    encoder: &mut Encoder,
    predicate: &TargetPredicate,
    counter: CounterKind,
    minimum: u16,
) -> Result<(), ArtifactError> {
    encoder.u8(35);
    super::values::encode_target_predicate(encoder, predicate)?;
    encoder.u8(super::counter_kind_tag(counter));
    encoder.u16(minimum);
    Ok(())
}
