use vizier_rules::{Capability, Program, VerificationReport};

use crate::{AbilityAst, AbilityLink, AbilitySpec, CompiledMode};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompiledAbility {
    /// Creator source-face location for diagnostics, not the definition owner.
    pub face_index: u32,
    pub ordinal: u32,
    /// Whether this definition is part of its owner's intrinsic copiable values.
    ///
    /// Granted-only definitions remain in the catalog so continuous effects can
    /// add them to another object's current characteristics.
    pub intrinsic: bool,
    pub class_level: Option<u32>,
    pub solved: bool,
    pub level_range: Option<(u32, Option<u32>)>,
    pub source: String,
    /// Cold parser-package provenance, alongside the returned leaf IDs below.
    /// Structured and generated abilities need not have a direct recognition.
    /// This does not participate in runtime content or retained evidence hashes.
    pub syntax_origin: Option<vizier_content_text::syntax::SyntaxIdentity>,
    /// Independent source clauses carried by this verified spell.
    pub context_syntax: Vec<crate::AbilityContextSyntax>,
    pub syntax_form: String,
    pub mechanic_id: String,
    /// Semantic relationship to another definition emitted from the same owner.
    pub link: Option<AbilityLink>,
    pub ast: AbilityAst,
    pub spec: AbilitySpec,
    pub program: Program,
    /// Optional source-relative condition evaluated when a trigger would be
    /// created and again when it resolves.
    pub condition_program: Option<Program>,
    /// Effects committed before a resolution payment is offered.
    pub payment_preparation_program: Option<Program>,
    /// Effects committed when payment does not select the primary program.
    pub payment_alternate_program: Option<Program>,
    /// Continuous contributions created by this ability's resolution program.
    pub continuous_programs: Vec<Program>,
    pub verification: VerificationReport,
    pub modes: Vec<CompiledMode>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StructuredAbility {
    pub face_index: u32,
    pub ordinal: u32,
    pub ast: AbilityAst,
}

impl CompiledAbility {
    pub(super) fn uses_native_mechanic(&self) -> bool {
        std::iter::once(&self.program)
            .chain(self.condition_program.iter())
            .chain(self.payment_preparation_program.iter())
            .chain(self.payment_alternate_program.iter())
            .chain(self.continuous_programs.iter())
            .any(|program| {
                program
                    .required_capabilities
                    .iter()
                    .any(|capability| matches!(capability, Capability::NativeMechanic(_)))
            })
    }
}
