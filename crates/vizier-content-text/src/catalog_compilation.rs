//! Whole-catalog construction, admission and recording over game-owned graphs.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    Build,
    Admission,
    Record,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error<E> {
    pub stage: Stage,
    pub error: E,
}

/// Games own graph storage, linking, validation and the resulting output shape.
/// Each stage consumes its input. Drafts and admitted values must remain private
/// to the adapter; neither construction nor admission may publish partial output.
/// Recording may attach source proofs only to the admitted graph, and must
/// refuse the whole output if any proof or coverage requirement fails.
pub trait CatalogCompiler {
    type Input;
    type Draft;
    type Admitted;
    type Output;
    type Error;

    /// # Errors
    /// Refuses source compilation, linking or graph construction failures.
    fn build(self, input: Self::Input) -> Result<Self::Draft, Self::Error>;
    /// # Errors
    /// Refuses invalid definitions, references, programs or game policy.
    fn admit(draft: Self::Draft) -> Result<Self::Admitted, Self::Error>;
    /// # Errors
    /// Refuses incomplete coverage or source proofs without publishing a result.
    fn record(admitted: Self::Admitted) -> Result<Self::Output, Self::Error>;
}

/// Complete one owned compilation. No later stage runs after a refusal, and no
/// catalog output escapes until all three stages succeed.
/// # Errors
/// Retains the refusing stage and the original game-owned error.
pub fn build_admit_and_record<C: CatalogCompiler>(
    compiler: C,
    input: C::Input,
) -> Result<C::Output, Error<C::Error>> {
    let draft = compiler.build(input).map_err(|error| Error {
        stage: Stage::Build,
        error,
    })?;
    let admitted = C::admit(draft).map_err(|error| Error {
        stage: Stage::Admission,
        error,
    })?;
    C::record(admitted).map_err(|error| Error {
        stage: Stage::Record,
        error,
    })
}
