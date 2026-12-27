use vizier_rules::{Capability, Program, VerificationReport};

use crate::{AbilityAst, AbilityLink, AbilitySpec, CompiledMode};

#[expect(
    clippy::struct_excessive_bools,
    reason = "Copiable status, solved state, optional resolution and Rampage are independent rules facts"
)]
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
    /// "X can't be 0".
    pub x_not_zero: bool,
    /// What the objects of the activation cost must be together.
    pub chosen_cost_objects: Option<crate::CostObjectRelation>,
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
    /// The activated ability's own change to its generic mana cost, with
    /// the program that counts it.
    pub activation_cost_adjustment: Option<vizier_content_magic::ActivationCostAdjustment<Program>>,
    /// Narrows an activated mana ability's choice to the colors of the
    /// permanents that the predicate accepts.
    pub activation_mana_colors_among: Option<crate::TargetSpecPredicate>,
    /// The count program of a static ability's counted change of power and
    /// toughness.
    pub static_value: Option<vizier_content_magic::StaticContributionValue<Program>>,
    /// Effects committed before a resolution payment is offered.
    pub payment_preparation_program: Option<Program>,
    /// Effects committed when payment does not select the primary program.
    pub payment_alternate_program: Option<Program>,
    /// The program that runs in place of the event that the ability's rule
    /// replaces (rule 614.1a).
    pub event_body: Option<Program>,
    /// Continuous contributions created by this ability's resolution program.
    pub continuous_programs: Vec<Program>,
    pub verification: VerificationReport,
    pub modes: Vec<CompiledMode>,
    /// The attributed Oracle source text of an ability that node lowering
    /// emitted. The catalog builder resolves it to the definition's display
    /// template. The evidence hash excludes it.
    pub display: Option<SourceDisplay>,
    /// The token definitions a program binds, in the order of its definition parameters.
    pub tokens: Vec<crate::TokenSpec>,
    /// The keywords a program grants, which the catalog registers.
    pub keywords: Vec<crate::GrantedKeyword>,
    /// Explicit event captures supplied by the node producer. None retains
    /// the legacy inference until that producer is migrated; Some, including
    /// an empty list, is authoritative and preserves parameter order.
    pub trigger_captures: Option<Vec<crate::TriggerCapture>>,
    /// The subtype operand of an entry count before registry linking.
    pub(crate) entry_subtype: Option<String>,
    /// A casting payment whose mana operand needs a catalog-local cost ID.
    pub(crate) payment_capture: Option<crate::compiler::keyword_procedures::PaymentCapture>,
    /// The controller may decline this trigger's resolution effect.
    pub trigger_optional: bool,
    /// The ability resolves also when all its targets are illegal.
    pub resolves_with_illegal_targets: bool,
    /// The node program takes its target parameter from the source's attachment.
    pub uses_attached_object: bool,
    /// Bound directly by a node whose program takes a resolution number.
    pub resolution_number_choice: Option<Box<crate::ResolutionNumberChoiceDefinition>>,
    /// Node-lowered subgame suspension and result selection.
    pub resolution_subgame: Option<crate::ResolutionSubgameDefinition>,
    /// A node producer's authoritative affected set for one static contribution.
    pub static_selector: Option<crate::StaticPermanentSelector>,
    /// A source-relative condition on the node's static contribution.
    pub static_condition: Option<crate::EffectCondition>,
    /// This trigger is the rules-defined Rampage ability, not just a similar pump.
    pub rampage: bool,
    /// A printed definition required by the resolution program.
    pub named_conjure: Vec<String>,
}

/// One ability's Oracle source text, as Oracle Grammar attributes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceDisplay {
    pub tokens: Vec<SourceToken>,
}

/// A display token before catalog registries exist.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SourceToken {
    /// A token that names no registry entry.
    Fixed(vizier_content_magic::RulesTextToken),
    /// The card's own name, or the part of it before its comma.
    SelfName { short: bool },
    /// A subtype word, which names a subtype registry entry.
    Subtype {
        name: String,
        form: vizier_content_magic::DisplayWordForm,
        article: bool,
        text: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StructuredAbility {
    pub face_index: u32,
    pub ordinal: u32,
    pub ast: AbilityAst,
}

impl CompiledAbility {
    /// The read-only programs of the computed bounds of its targets.
    pub(crate) fn target_bound_programs(&self) -> impl Iterator<Item = &Program> {
        self.spec
            .targets
            .iter()
            .chain(self.modes.iter().flat_map(|mode| &mode.targets))
            .flat_map(|target| target.predicate.read_programs())
    }

    pub(super) fn uses_native_mechanic(&self) -> bool {
        std::iter::once(&self.program)
            .chain(self.condition_program.iter())
            .chain(
                self.activation_cost_adjustment
                    .iter()
                    .map(|adjustment| &adjustment.program),
            )
            .chain(self.static_value.iter().map(|value| &value.program))
            .chain(self.target_bound_programs())
            .chain(self.payment_preparation_program.iter())
            .chain(self.payment_alternate_program.iter())
            .chain(self.event_body.iter())
            .chain(self.continuous_programs.iter())
            .any(|program| {
                program
                    .required_capabilities
                    .iter()
                    .any(|capability| matches!(capability, Capability::NativeMechanic(_)))
            })
    }
}
