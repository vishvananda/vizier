use super::super::{WireError, decode_object_id, encode_object_id, required};
use crate::state::{ChosenSourceFilter, SourceChoiceInstruction};
use vizier_protocol::vizier::mtg::private::v2 as private;

pub(super) fn encode(request: SourceChoiceInstruction) -> private::EvaluationSourceChoice {
    use private::evaluation_source_choice::Kind;
    private::EvaluationSourceChoice {
        kind: Some(match request {
            SourceChoiceInstruction::Prevention(filter) => Kind::Prevention(encode_filter(filter)),
            SourceChoiceInstruction::Bind(filter) => Kind::Bind(encode_filter(filter)),
            SourceChoiceInstruction::Redirection(target) => {
                Kind::Redirection(encode_object_id(target))
            }
            SourceChoiceInstruction::GainLife => Kind::GainLife(true),
            SourceChoiceInstruction::Reflection => Kind::Reflection(true),
            // The protobuf schema is outside this card grant. Its previously
            // invalid false arm is reserved for this typed request.
            SourceChoiceInstruction::HalfPrevention => Kind::GainLife(false),
            SourceChoiceInstruction::UnblockedCombat { unprevented } => {
                Kind::UnblockedCombat(unprevented)
            }
        }),
    }
}

fn encode_filter(filter: ChosenSourceFilter) -> private::EvaluationSourceFilter {
    use private::evaluation_source_filter::Kind;
    private::EvaluationSourceFilter {
        kind: Some(match filter {
            ChosenSourceFilter::Any => Kind::Any(true),
            ChosenSourceFilter::Color(mask) => Kind::Color(u32::from(mask)),
            ChosenSourceFilter::PermanentTypes(mask) => Kind::PermanentTypes(u32::from(mask)),
        }),
    }
}

fn decode_filter(filter: private::EvaluationSourceFilter) -> Result<ChosenSourceFilter, WireError> {
    use private::evaluation_source_filter::Kind;
    let mask = |mask| u8::try_from(mask).map_err(|_| super::invalid());
    Ok(match required(filter.kind, "evaluation.source_filter")? {
        Kind::Any(true) => ChosenSourceFilter::Any,
        Kind::Any(false) => return Err(super::invalid()),
        Kind::Color(colors) => ChosenSourceFilter::Color(mask(colors)?),
        Kind::PermanentTypes(types) => ChosenSourceFilter::PermanentTypes(mask(types)?),
    })
}

pub(super) fn decode(
    encoded: private::EvaluationSourceChoice,
) -> Result<SourceChoiceInstruction, WireError> {
    use private::evaluation_source_choice::Kind;
    let request = match required(encoded.kind, "evaluation.source_choice")? {
        Kind::Prevention(filter) => SourceChoiceInstruction::Prevention(decode_filter(filter)?),
        Kind::Bind(filter) => SourceChoiceInstruction::Bind(decode_filter(filter)?),
        Kind::Redirection(target) => {
            SourceChoiceInstruction::Redirection(decode_object_id(target)?)
        }
        Kind::GainLife(true) => SourceChoiceInstruction::GainLife,
        Kind::Reflection(true) => SourceChoiceInstruction::Reflection,
        Kind::GainLife(false) => SourceChoiceInstruction::HalfPrevention,
        Kind::Reflection(false) => return Err(super::invalid()),
        Kind::UnblockedCombat(unprevented) => {
            SourceChoiceInstruction::UnblockedCombat { unprevented }
        }
    };
    if request.is_valid() {
        Ok(request)
    } else {
        Err(super::invalid())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use private::evaluation_source_choice::Kind;

    #[test]
    fn source_choice_codec_checks_each_typed_request() {
        for request in [
            SourceChoiceInstruction::Prevention(ChosenSourceFilter::Any),
            SourceChoiceInstruction::Prevention(ChosenSourceFilter::Color(8)),
            SourceChoiceInstruction::Prevention(ChosenSourceFilter::Color(3)),
            SourceChoiceInstruction::Prevention(ChosenSourceFilter::PermanentTypes(3)),
            SourceChoiceInstruction::Redirection(vizier_core::ObjectId::from_parts(7, 2)),
            SourceChoiceInstruction::GainLife,
            SourceChoiceInstruction::Reflection,
            SourceChoiceInstruction::HalfPrevention,
            SourceChoiceInstruction::UnblockedCombat { unprevented: 2 },
            SourceChoiceInstruction::Bind(ChosenSourceFilter::Any),
            SourceChoiceInstruction::Bind(ChosenSourceFilter::Color(5)),
            // The chosen color of a permanent that has none.
            SourceChoiceInstruction::Bind(ChosenSourceFilter::Color(0)),
        ] {
            assert_eq!(decode(encode(request)).unwrap(), request);
        }
        for request in [
            SourceChoiceInstruction::Prevention(ChosenSourceFilter::Color(0)),
            SourceChoiceInstruction::Prevention(ChosenSourceFilter::Color(32)),
            SourceChoiceInstruction::Prevention(ChosenSourceFilter::PermanentTypes(0)),
            SourceChoiceInstruction::UnblockedCombat { unprevented: -1 },
            SourceChoiceInstruction::Bind(ChosenSourceFilter::Color(32)),
        ] {
            assert!(decode(encode(request)).is_err());
        }
        for kind in [
            None,
            Some(Kind::Reflection(false)),
            Some(Kind::Prevention(private::EvaluationSourceFilter {
                kind: None,
            })),
        ] {
            assert!(decode(private::EvaluationSourceChoice { kind }).is_err());
        }
    }
}
