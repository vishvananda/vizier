use crate::EffectDuration;

/// Selection and optional choice around a sequence of captured-rule applications.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CapturedRuleProcedure {
    pub selection: CapturedRuleSelection,
    pub rules: Vec<(vizier_rules::CapturedRuleKind, EffectDuration)>,
    pub optional: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CapturedRuleSelection {
    Target,
    LegalTargetGroup { maximum: u16 },
    CreaturesNotControlled,
}
