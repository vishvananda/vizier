//! Exclusive object and retained-ability namespaces for one public resolver.
use super::{WireError, WireErrorKind, Wired, decode_reference, encode_reference, ids, nonzero};
use vizier_magic::{SemanticAbilityHandle, SemanticResolvingReference};
use vizier_protocol::vizier::mtg::v2 as mtg;

pub(super) fn encode_object(
    value: Option<&SemanticResolvingReference>,
) -> Wired<Option<mtg::ObjectReference>> {
    match value {
        Some(SemanticResolvingReference::Object(object)) => {
            Ok(Some(encode_reference(&ids::reference(object)?)))
        }
        Some(SemanticResolvingReference::Ability(_)) | None => Ok(None),
    }
}

pub(super) fn encode_ability(value: Option<&SemanticResolvingReference>) -> Wired<Option<u64>> {
    match value {
        Some(SemanticResolvingReference::Object(_)) | None => Ok(None),
        Some(SemanticResolvingReference::Ability(handle)) => {
            Ok(Some(nonzero(handle.0, "graph.resolving_ability")?))
        }
    }
}

pub(super) fn decode(
    object: Option<mtg::ObjectReference>,
    ability: Option<u64>,
) -> Wired<Option<SemanticResolvingReference>> {
    Ok(match (object, ability) {
        (None, None) => None,
        (Some(object), None) => Some(SemanticResolvingReference::Object(ids::semantic_reference(
            &decode_reference(object)?,
        )?)),
        (None, Some(handle)) => Some(SemanticResolvingReference::Ability(SemanticAbilityHandle(
            nonzero(handle, "graph.resolving_ability")?,
        ))),
        (Some(_), Some(_)) => {
            return Err(WireError::new(
                WireErrorKind::InvalidDomain,
                "graph.resolving",
            ));
        }
    })
}
