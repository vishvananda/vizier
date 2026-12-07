//! Cold source recognition for card or face data that need not emit an ability.
use vizier_content_text::syntax::Registered;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FrameSyntaxSubject {
    Keyword(String),
    /// Printing-wide metadata; parameterized behavior lives in a bound ability.
    KeywordMetadata(String),
    CastingRestriction(crate::CardCastingRestriction),
    DeckRestriction(crate::CardDeckRestriction),
    BestowCost,
    BuybackCost,
    KickerCost,
    FlashbackCost,
    HarmonizeCost,
    DisturbCost,
    ConvertedCastCost,
    SneakCost,
    Gift,
    SpliceCost(usize),
    EscapeCost,
    EvokeCost,
    MadnessCost,
    MiracleCost,
    FreerunningCost,
    ProwlCost,
    SpectacleCost,
    Mayhem,
    SuspendCost,
    MutateCost,
    MutateGraveyardPermission,
    GraveyardDiscardPermission,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FrameSource {
    pub face_index: usize,
    pub clause_index: usize,
    /// Offset in the reminder-stripped, joined clause input used by diagnostics.
    pub source_start: usize,
    pub clause: String,
    pub subject: FrameSyntaxSubject,
}

/// Recognition returned with successful source compilation. Complete catalog
/// admission and retained coverage evidence are separate boundaries.
pub type FrameSyntax = Registered<FrameSource>;

#[cfg(feature = "oracle-grammar")]
pub(super) fn bind_deck_restriction(
    restriction: crate::CardDeckRestriction,
    name: &str,
    clause: &str,
    position: (usize, usize, usize),
) -> Option<FrameSyntax> {
    use crate::CardDeckRestriction::{CanBeCommander, RequiresAnte, UnlimitedCopies};
    use vizier_content_text::syntax::Recognized;

    let registry = match restriction {
        CanBeCommander if crate::compiler_commander::matches_source(name, clause) => {
            crate::compiler_commander::registry()
        }
        UnlimitedCopies if crate::compiler_deck_copies::matches_source(name, clause) => {
            crate::compiler_deck_copies::registry()
        }
        RequiresAnte if crate::compiler_ante::matches_deck_restriction_source(name, clause) => {
            crate::compiler_ante::registered_deck_restriction_registry()
        }
        CanBeCommander | RequiresAnte | UnlimitedCopies => return None,
    };
    let [form] = registry.forms() else {
        return None;
    };
    Some(locate(
        Recognized {
            form,
            value: FrameSyntaxSubject::DeckRestriction(restriction),
        }
        .into_registered(),
        clause,
        position,
    ))
}

pub(crate) fn locate(
    parsed: Registered<FrameSyntaxSubject>,
    clause: &str,
    (face_index, clause_index, source_start): (usize, usize, usize),
) -> FrameSyntax {
    parsed.map(|subject| FrameSource {
        face_index,
        clause_index,
        source_start,
        clause: clause.to_owned(),
        subject,
    })
}

/// Retain the actual accepting registration for each flag in a clause.
pub(super) fn keyword_flags(
    parsed: Registered<Vec<String>>,
    clause: &str,
    position: (usize, usize, usize),
) -> Vec<FrameSyntax> {
    parsed
        .into_items()
        .map(|keyword| locate(keyword.map(FrameSyntaxSubject::Keyword), clause, position))
        .collect()
}
