use crate::{DefinitionCatalog, StaticObjectRelation, StaticOperation, StaticSelectorDefinition};

use super::super::fragments::TokenBuilder;
use super::super::static_render::static_subject;
use super::super::token::RulesTextToken;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FealtyRule {
    MonarchControl,
    AttackAwayFromAuraController,
}

fn fealty_rule(
    selector: &StaticSelectorDefinition,
    operations: &[StaticOperation],
) -> Option<FealtyRule> {
    if selector.object_relation != StaticObjectRelation::AttachedToSource {
        return None;
    }
    match operations {
        [StaticOperation::SetControllerToMonarch] => Some(FealtyRule::MonarchControl),
        [
            StaticOperation::AttacksEachCombatIfAble,
            StaticOperation::CantAttackSourceController,
        ] => Some(FealtyRule::AttackAwayFromAuraController),
        _ => None,
    }
}

pub(super) fn render(
    catalog: &DefinitionCatalog,
    selector: &StaticSelectorDefinition,
    operations: &[StaticOperation],
) -> Option<Vec<RulesTextToken>> {
    let (prefix, suffix) = match fealty_rule(selector, operations)? {
        FealtyRule::MonarchControl => ("The monarch controls ", "."),
        FealtyRule::AttackAwayFromAuraController => {
            ("", " attacks each combat if able and can't attack you.")
        }
    };
    let mut output = TokenBuilder::default();
    output.text(prefix);
    output.extend(
        static_subject(catalog, Some(selector), prefix.is_empty())
            .ok()?
            .0,
    );
    output.text(suffix);
    Some(output.finish())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    fn attached_selector() -> StaticSelectorDefinition {
        StaticSelectorDefinition {
            permanent_types: vec![],
            type_match: crate::StaticTypeMatch::Any,
            excluded_permanent_types: vec![],
            subtypes: vec![],
            supertype: None,
            color: None,
            color_negated: false,
            controller: crate::StaticControllerScope::Any,
            tapped: None,
            source_tapped: None,
            object_filter: None,
            attacking: false,
            blocking: false,
            object_relation: StaticObjectRelation::AttachedToSource,
            predicate: None,
        }
    }

    pub(crate) fn recognizes_fealty_rules_only_for_the_attached_object() {
        let selector = attached_selector();
        assert_eq!(
            fealty_rule(&selector, &[StaticOperation::SetControllerToMonarch]),
            Some(FealtyRule::MonarchControl)
        );
        assert_eq!(
            fealty_rule(
                &selector,
                &[
                    StaticOperation::AttacksEachCombatIfAble,
                    StaticOperation::CantAttackSourceController,
                ]
            ),
            Some(FealtyRule::AttackAwayFromAuraController)
        );
        let mut source_selector = selector;
        source_selector.object_relation = StaticObjectRelation::Source;
        assert_eq!(
            fealty_rule(&source_selector, &[StaticOperation::SetControllerToMonarch]),
            None
        );
    }
}
