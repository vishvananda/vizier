#[allow(
    clippy::wildcard_imports,
    reason = "this private implementation shard shares its parent module's imports"
)]
use super::*;

/// A scalar decision whose result is consumed by the subsequent program.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValueChoiceSpec {
    pub domain: vizier_rules::ScalarChoiceKind,
    pub chooser: EffectRecipient,
    pub use_value: ChosenValueUse,
    pub optional: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CounterCountSource {
    Source,
    Opponents,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CostModificationSubject {
    Spell,
    ActivatedAbility,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DamageReplacementOutcome {
    RedirectTo(EffectPlayer),
    RedirectToSource,
    RedirectToOpponentChosenTarget,
    ReflectToSourceController,
    /// Redirect to the recipient selected by the ability target specification.
    RedirectToTarget,
}
