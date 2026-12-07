//! Ordered ability compilation with a single verified-record boundary.
/// The stage that refused an authored ability. The original game error is kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompilationStage {
    Lowering,
    Verification,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompilationError<E> {
    pub stage: CompilationStage,
    pub error: E,
}
/// Game policy for the common normalize, lower, verify and record procedure.
/// Preparation and lowering must not publish abilities or successful coverage.
/// Only `record` may publish the verified result. Game-specific companion
/// abilities must independently pass their own verification before recording.
pub trait AbilityCompiler {
    type Input;
    type Prepared;
    type Lowered;
    type Verified;
    type Output;
    type Error;

    fn prepare(&self, input: Self::Input) -> Self::Prepared;
    /// # Errors
    /// Returns the game's lowering error without publishing partial output.
    fn lower(&self, prepared: &Self::Prepared) -> Result<Self::Lowered, Self::Error>;
    /// # Errors
    /// Refuses invalid programs or declaration metadata before recording.
    fn verify(
        &self,
        prepared: Self::Prepared,
        lowered: Self::Lowered,
    ) -> Result<Self::Verified, Self::Error>;
    fn record(&mut self, verified: Self::Verified) -> Self::Output;
}
/// Compile one authored ability. Neither failure path can call `record`.
/// # Errors
/// Retains both the refusing stage and the original game-owned error.
pub fn lower_and_record<C: AbilityCompiler>(
    compiler: &mut C,
    input: C::Input,
) -> Result<C::Output, CompilationError<C::Error>> {
    let prepared = compiler.prepare(input);
    let lowered = compiler
        .lower(&prepared)
        .map_err(|error| CompilationError {
            stage: CompilationStage::Lowering,
            error,
        })?;
    let verified = compiler
        .verify(prepared, lowered)
        .map_err(|error| CompilationError {
            stage: CompilationStage::Verification,
            error,
        })?;
    Ok(compiler.record(verified))
}

/// Retain the accepting syntax registration through the verified-record boundary.
/// A failed compilation produces no registered output and cannot record coverage.
/// # Errors
/// Preserves the lowering or verification failure and its stage.
pub fn lower_registered_and_record<C: AbilityCompiler>(
    compiler: &mut C,
    input: crate::syntax::Registered<C::Input>,
) -> Result<crate::syntax::Registered<C::Output>, CompilationError<C::Error>> {
    input.try_map(|input| lower_and_record(compiler, input))
}
