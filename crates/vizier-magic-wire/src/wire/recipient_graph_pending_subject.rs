#![forbid(clippy::wildcard_enum_match_arm)]
//! Shared wire tag for recipient-bound pending cast and payment subjects.

use vizier_content_magic::FaceDefId;
use vizier_magic::{AnalysisHandle, SemanticPendingSubject};

use super::{WireError, WireErrorKind, Wired, nonzero};

pub(super) fn encode_pending_subject(subject: SemanticPendingSubject) -> (u64, u32, Option<u32>) {
    let (handle, kind, ordinal) = match subject {
        SemanticPendingSubject::SpecialAction(effect) => return (effect.0, 7, None),
        SemanticPendingSubject::TurnBoundary => return (0, 10, None),
        SemanticPendingSubject::CombatDeclaration => return (0, 8, None),
        SemanticPendingSubject::RetainedResolutionAbility(handle) => return (handle.0, 9, None),
        SemanticPendingSubject::Cast(handle) => (handle, 1, None),
        SemanticPendingSubject::CastBack(handle) => (handle, 5, None),
        SemanticPendingSubject::CastFace { source, .. } => (source, 6, None),
        SemanticPendingSubject::ResolutionSpell(handle) => (handle, 2, None),
        SemanticPendingSubject::ReturnEntry(handle) => (handle, 11, None),
        SemanticPendingSubject::ResolutionAbility(handle) => (handle, 3, None),
        SemanticPendingSubject::ActivatedAbility {
            source,
            ability_ordinal,
        } => (source, 4, Some(ability_ordinal)),
    };
    (handle.0, kind, ordinal)
}

pub(super) fn semantic_pending_subject(
    handle: u64,
    kind: u32,
    ordinal: Option<u32>,
    path: &'static str,
) -> Wired<SemanticPendingSubject> {
    if (kind, ordinal, handle) == (10, None, 0) {
        return Ok(SemanticPendingSubject::TurnBoundary);
    }
    let handle = AnalysisHandle(nonzero(handle, path)?);
    match (kind, ordinal) {
        (7, None) => Ok(SemanticPendingSubject::SpecialAction(
            vizier_magic::SemanticEffectHandle(handle.0),
        )),
        (1, None) => Ok(SemanticPendingSubject::Cast(handle)),
        (2, None) => Ok(SemanticPendingSubject::ResolutionSpell(handle)),
        (11, None) => Ok(SemanticPendingSubject::ReturnEntry(handle)),
        (3, None) => Ok(SemanticPendingSubject::ResolutionAbility(handle)),
        (9, None) => Ok(SemanticPendingSubject::RetainedResolutionAbility(
            vizier_magic::SemanticAbilityHandle(handle.0),
        )),
        (4, Some(ability_ordinal)) => Ok(SemanticPendingSubject::ActivatedAbility {
            source: handle,
            ability_ordinal,
        }),
        _ => Err(WireError::new(WireErrorKind::InvalidDomain, path)),
    }
}

pub(super) fn encode_cast_face(subject: SemanticPendingSubject) -> Option<u32> {
    match subject {
        SemanticPendingSubject::CastFace { face, .. } => Some(face.index()),
        SemanticPendingSubject::Cast(_)
        | SemanticPendingSubject::CastBack(_)
        | SemanticPendingSubject::ResolutionSpell(_)
        | SemanticPendingSubject::ReturnEntry(_)
        | SemanticPendingSubject::ResolutionAbility(_)
        | SemanticPendingSubject::RetainedResolutionAbility(_)
        | SemanticPendingSubject::SpecialAction(_)
        | SemanticPendingSubject::ActivatedAbility { .. }
        | SemanticPendingSubject::TurnBoundary
        | SemanticPendingSubject::CombatDeclaration => None,
    }
}

pub(super) fn semantic_cast_subject(
    handle: u64,
    kind: u32,
    ordinal: Option<u32>,
    face: Option<u32>,
    path: &'static str,
) -> Wired<SemanticPendingSubject> {
    match (kind, ordinal, face) {
        (5, None, None) => Ok(SemanticPendingSubject::CastBack(AnalysisHandle(nonzero(
            handle, path,
        )?))),
        (6, None, Some(face)) => Ok(SemanticPendingSubject::CastFace {
            source: AnalysisHandle(nonzero(handle, path)?),
            face: FaceDefId::from_index(face),
        }),
        (_, _, None) => semantic_pending_subject(handle, kind, ordinal, path),
        _ => Err(WireError::new(WireErrorKind::InvalidDomain, path)),
    }
}
