//! Magic construction and queries over the shared locked-cost record.
use super::RuleTag;
use super::{CostComponentKind, CostStage, LockedCost, ManaRequirement};

const TAP_SYMBOL_COST_RULE: RuleTag = RuleTag(1_075);
const UNTAP_SYMBOL_COST_RULE: RuleTag = RuleTag(1_076);
const SACRIFICE_COST_RULE: RuleTag = RuleTag(70_117);
const EXILE_SOURCE_COST_RULE: RuleTag = RuleTag(118_002);
const DISCARD_SOURCE_COST_RULE: RuleTag = RuleTag(702_029);
const REMOVE_SOURCE_COUNTER_COST_RULE: RuleTag = RuleTag(122_003);

/// Magic-specific constructors and interpretation of non-resource components.
/// Import this trait when constructing or querying a Magic `LockedCost`.
pub trait MagicCost: Sized {
    /// Count additional object-cost groups, excluding source disposition.
    #[must_use]
    fn additional_object_cost_group_count(
        &self,
        source_disposition: vizier_content_magic::ActivationSourceDisposition,
    ) -> Option<usize>;
    /// Whether exactly one chosen-object additional cost was recorded.
    #[must_use]
    fn has_single_additional_object_cost(&self) -> bool;
    /// Whether activation includes discarding its own source.
    #[must_use]
    fn discards_source(&self) -> bool;
    /// Construct final mana components in requirement order.
    ///
    /// # Panics
    /// Panics if a component identity cannot be represented.
    #[must_use]
    fn mana(requirements: Vec<ManaRequirement>) -> Self;
    /// Construct mana and additional object-cost groups for a spell.
    ///
    /// # Panics
    /// Panics if a component identity cannot be represented.
    #[must_use]
    fn spell(requirements: Vec<ManaRequirement>, creature_sacrifices: usize) -> Self;
    /// Append the declared additional object-cost groups in order.
    ///
    /// # Panics
    /// Panics if the next component identity cannot be represented.
    fn add_object_costs(&mut self, count: usize);
    /// Construct an ability's mana, source costs and additional object costs.
    ///
    /// # Panics
    /// Panics if a component identity cannot be represented.
    #[must_use]
    fn activation(
        requirements: Vec<ManaRequirement>,
        activation: &vizier_content_magic::ActivationDefinition,
        removes_source_counter: bool,
        additional_permanent_sacrifices: usize,
    ) -> Self;
}

impl MagicCost for LockedCost {
    /// Number of additional cost groups recorded by the production cost owner.
    /// Source disposition is separate and does not contribute an Additional stage.
    fn additional_object_cost_group_count(
        &self,
        source_disposition: vizier_content_magic::ActivationSourceDisposition,
    ) -> Option<usize> {
        let count = self
            .calculation_order
            .iter()
            .filter(|stage| **stage == CostStage::Additional)
            .count();
        let components = self
            .components
            .iter()
            .filter(|component| component.kind == CostComponentKind::NonMana(SACRIFICE_COST_RULE))
            .count();
        let source_sacrifice = usize::from(
            source_disposition == vizier_content_magic::ActivationSourceDisposition::Sacrifice,
        );
        (count > 0 && components.checked_sub(source_sacrifice) == Some(count)).then_some(count)
    }

    /// A single chosen-object additional cost was included by the production
    /// cost owner. Its pinned ability still determines sacrifice versus discard.
    fn has_single_additional_object_cost(&self) -> bool {
        self.calculation_order
            .iter()
            .filter(|stage| **stage == CostStage::Additional)
            .count()
            == 1
            && self
                .components
                .iter()
                .any(|component| component.kind == CostComponentKind::NonMana(SACRIFICE_COST_RULE))
    }

    /// The production non-mana component for discarding this activation's source.
    fn discards_source(&self) -> bool {
        self.components
            .iter()
            .any(|component| component.kind == CostComponentKind::NonMana(DISCARD_SOURCE_COST_RULE))
    }

    /// Constructs a locked cost containing only final mana components.
    ///
    /// # Panics
    ///
    /// Panics only if a single cost contains more than `u32::MAX` components.
    fn mana(requirements: Vec<ManaRequirement>) -> Self {
        Self::from_kinds(requirements.into_iter().map(CostComponentKind::Mana))
            .expect("bounded mana cost")
    }

    /// Constructs a spell cost with mana and creature-sacrifice components.
    ///
    /// # Panics
    ///
    /// Panics only if a single cost contains more than `u32::MAX` components.
    fn spell(requirements: Vec<ManaRequirement>, creature_sacrifices: usize) -> Self {
        let mut cost = Self::mana(requirements);
        cost.add_object_costs(creature_sacrifices);
        cost
    }

    fn add_object_costs(&mut self, count: usize) {
        for _ in 0..count {
            self.push_component(
                CostComponentKind::NonMana(SACRIFICE_COST_RULE),
                None,
                Some(CostStage::Additional),
            )
            .expect("bounded additional cost");
        }
    }

    /// Constructs a locked activated-ability cost from mana and optional
    /// tap-symbol, source-disposition, and source-counter components.
    ///
    /// # Panics
    ///
    /// Panics only if a single cost contains more than `u32::MAX` components.
    fn activation(
        requirements: Vec<ManaRequirement>,
        activation: &vizier_content_magic::ActivationDefinition,
        removes_source_counter: bool,
        additional_permanent_sacrifices: usize,
    ) -> Self {
        let mut cost = Self::mana(requirements);
        let tap_symbol = if activation.untaps_source {
            Some(UNTAP_SYMBOL_COST_RULE)
        } else {
            activation.taps_source.then_some(TAP_SYMBOL_COST_RULE)
        };
        if let Some(symbol) = tap_symbol {
            cost.push_component(CostComponentKind::NonMana(symbol), None, None)
                .expect("bounded activation cost");
        }
        let disposition_rule = match activation.source_disposition {
            vizier_content_magic::ActivationSourceDisposition::None => None,
            vizier_content_magic::ActivationSourceDisposition::Sacrifice => {
                Some(SACRIFICE_COST_RULE)
            }
            vizier_content_magic::ActivationSourceDisposition::Exile => {
                Some(EXILE_SOURCE_COST_RULE)
            }
            vizier_content_magic::ActivationSourceDisposition::Discard
            | vizier_content_magic::ActivationSourceDisposition::Cycle => {
                Some(DISCARD_SOURCE_COST_RULE)
            }
        };
        if let Some(rule) = disposition_rule {
            cost.push_component(CostComponentKind::NonMana(rule), None, None)
                .expect("bounded activation cost");
        }
        if removes_source_counter {
            cost.push_component(
                CostComponentKind::NonMana(REMOVE_SOURCE_COUNTER_COST_RULE),
                None,
                None,
            )
            .expect("bounded activation cost");
        }
        cost.add_object_costs(additional_permanent_sacrifices);
        cost
    }
}
