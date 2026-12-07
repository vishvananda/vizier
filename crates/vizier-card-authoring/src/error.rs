use std::fmt;
use vizier_content_magic::ArtifactError;
use vizier_content_magic_compiler::CatalogCompilationError;
use vizier_magic::CardPackError;

#[derive(Debug)]
pub enum AuthoringError {
    Limit,
    PresentationReference,
    BaseMismatch,
    ExpectedLocalIdentity,
    UnexpectedKeywordMetadata,
    Source(serde_json::Error),
    OracleGrammar(String),
    Artifact(ArtifactError),
    Compilation(CatalogCompilationError),
    Admission(CardPackError),
    Rendering(vizier_content_magic::RulesTextErrorKind),
}
impl fmt::Display for AuthoringError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "card authoring: {self:?}")
    }
}
impl std::error::Error for AuthoringError {}
