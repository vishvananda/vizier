//! Modal authoring and ordered lowering shared by the game compilers.
use vizier_rules::VerificationReport;

/// One-based mode identity, its own target declarations, and its own program.
/// Runtime admission must verify the program and report against the linked
/// ruleset; the public lowering record is not itself a trust boundary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompiledMode<T, P> {
    /// Continuous contributions belonging only to this branch.
    pub continuous_programs: Vec<P>,
    pub ordinal: u32,
    pub targets: Vec<T>,
    pub program: P,
    pub verification: VerificationReport,
}

/// Mode-local authoring leaves. A game can keep selectors and duration in the
/// effect operand by using `()` for the corresponding independent declaration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModeSpec<T, E, D> {
    pub targets: T,
    pub effects: E,
    pub duration: D,
}

/// Printed selection bounds and ordered alternatives, with game-owned modifiers.
/// Construction does not establish supported bounds or executable branches.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModeChoiceSpec<M, X> {
    pub allow_repetition: bool,
    pub minimum: u16,
    pub maximum: u16,
    pub modes: Vec<M>,
    pub extension: X,
}
impl<M, X> ModeChoiceSpec<M, X> {
    #[must_use]
    pub const fn choose_one(modes: Vec<M>, extension: X) -> Self {
        Self {
            allow_repetition: false,
            minimum: 1,
            maximum: 1,
            modes,
            extension,
        }
    }
}

/// A game-lowered mode before the shared procedure assigns its ordinal.
/// The verification report is a claim; catalog admission still checks it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoweredMode<T, P> {
    pub targets: Vec<T>,
    pub program: P,
    pub verification: VerificationReport,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModeLoweringError<E> {
    ModeCount,
    Body(E),
}

/// Lower branches in printed order, stopping at the first error. Successful
/// output has consecutive one-based ordinals. No partial vector is returned.
/// Game adapters retain selection bounds, per-mode scope and program admission.
/// # Errors
/// Refuses an unrepresentable mode count before lowering, or returns the first
/// branch error without visiting later alternatives.
pub fn lower_modes<M, T, P, E>(
    modes: &[M],
    mut lower: impl FnMut(&M) -> Result<LoweredMode<T, P>, E>,
) -> Result<Vec<CompiledMode<T, P>>, ModeLoweringError<E>> {
    let count = u32::try_from(modes.len()).map_err(|_| ModeLoweringError::ModeCount)?;
    modes
        .iter()
        .zip(1..=count)
        .map(|(mode, ordinal)| {
            let body = lower(mode).map_err(ModeLoweringError::Body)?;
            Ok(CompiledMode {
                continuous_programs: Vec::new(),
                ordinal,
                targets: body.targets,
                program: body.program,
                verification: body.verification,
            })
        })
        .collect()
}
