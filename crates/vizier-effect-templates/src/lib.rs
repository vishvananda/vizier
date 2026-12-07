//! Ability-builder templates measured against the pinned card compilers.
//!
//! A cold consumer of the public compile entry points, like `vizier-card-authoring`.
//! It edits no recognizer, registry, runtime or artifact format: templates live in
//! `content/effect-templates`, and exports are build outputs for the editor. A game
//! supplies its compiler through `measure::Compiler`; the `magic` feature provides
//! Magic's.
pub mod document;
pub mod measure;
#[cfg(feature = "magic")]
pub mod mtg;

use document::{Document, DocumentError};

/// Why a template document could not be exported.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExportError {
    /// The text is not a template document.
    Parse(String),
    /// The document is for another game than the exporter's.
    Game { found: String, expected: String },
    /// The document parsed but fails validation.
    Invalid(DocumentError),
    /// The game's compiler or its pinned card pack could not be loaded.
    Compiler(String),
}
impl std::fmt::Display for ExportError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Parse(reason) => write!(f, "template document: {reason}"),
            Self::Game { found, expected } => {
                write!(f, "template document is for {found}, not {expected}")
            }
            Self::Invalid(error) => write!(f, "invalid template document: {error}"),
            Self::Compiler(reason) => write!(f, "compiler: {reason}"),
        }
    }
}
impl std::error::Error for ExportError {}

/// Parses a template document and validates it for `game`.
/// # Errors
/// Returns unparsable, foreign and invalid documents.
pub fn parse(text: &str, game: &str) -> Result<Document, ExportError> {
    let document: Document =
        serde_json::from_str(text).map_err(|error| ExportError::Parse(error.to_string()))?;
    if document.game != game {
        return Err(ExportError::Game {
            found: document.game,
            expected: game.to_owned(),
        });
    }
    document.validate().map_err(ExportError::Invalid)?;
    Ok(document)
}

/// Measures a validated document with the game's compiler.
#[must_use]
pub fn export_with(mut document: Document, compiler: &mut impl measure::Compiler) -> Document {
    document.measured = Some(measure::measure(&document, compiler));
    document
}

/// Validates a Magic template document and measures it with Magic's compiler.
/// # Errors
/// Returns invalid or foreign documents and compiler construction failures.
#[cfg(feature = "magic")]
pub fn export(text: &str) -> Result<Document, ExportError> {
    let document = parse(text, "mtg")?;
    Ok(export_with(document, &mut mtg::MtgCompiler::new()?))
}

#[cfg(test)]
mod tests;
