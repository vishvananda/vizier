//! Canonical unsigned threshold operands for tagged additional costs.
use crate::artifact::codec::Encoder;
pub(super) fn encode(encoder: &mut Encoder, cost: &super::AdditionalCostDefinition, amount: u16) {
    let tag = if matches!(cost, super::AdditionalCostDefinition::CollectEvidence(_)) {
        39
    } else {
        33
    };
    encoder.u8(tag);
    encoder.u16(amount);
}
