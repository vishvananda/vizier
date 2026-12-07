//! Bind recognized definitions to a completed, game-owned catalog.
use crate::syntax::{Registered, SyntaxIdentity};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyntaxBinding<S, D> {
    pub subject: S,
    pub definition: D,
    pub syntax: SyntaxIdentity,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BindingError<S> {
    Missing(S),
    Mismatch(S),
}
/// Resolve every source subject and compare its expected typed definition with
/// the admitted definition. Input order is preserved; any refusal discards the
/// complete result. Games own subject lookup and definition projection. This
/// procedure does not perform catalog admission or certify fixture execution.
/// # Errors
/// Refuses missing subjects and definitions that differ from compiled source.
pub fn bind_registered<S, D: PartialEq>(
    sources: impl IntoIterator<Item = Registered<(S, D)>>,
    mut resolve: impl FnMut(&S) -> Option<D>,
) -> Result<Vec<SyntaxBinding<S, D>>, BindingError<S>> {
    bind_definitions(
        sources.into_iter().map(|source| {
            let syntax = source.identity();
            let (subject, definition) = source.into_value();
            SyntaxBinding {
                subject,
                definition,
                syntax,
            }
        }),
        |subject, _| resolve(subject),
    )
}
/// Bind definitions whose accepting identity was retained separately by an
/// existing compiler. This creates no new parser provenance. The resolver can
/// use the expected definition's typed references to select catalog dependencies;
/// it must return values read from the admitted graph, not the expectation.
/// # Errors
/// Refuses missing subjects/dependencies or any changed typed definition.
pub fn bind_definitions<S, D: PartialEq>(
    sources: impl IntoIterator<Item = SyntaxBinding<S, D>>,
    mut resolve: impl FnMut(&S, &D) -> Option<D>,
) -> Result<Vec<SyntaxBinding<S, D>>, BindingError<S>> {
    sources
        .into_iter()
        .map(|source| {
            let Some(definition) = resolve(&source.subject, &source.definition) else {
                return Err(BindingError::Missing(source.subject));
            };
            if definition != source.definition {
                return Err(BindingError::Mismatch(source.subject));
            }
            Ok(SyntaxBinding {
                definition,
                ..source
            })
        })
        .collect()
}
