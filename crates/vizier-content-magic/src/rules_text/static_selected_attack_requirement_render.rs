use crate::{
    DefinitionCatalog, RulesTextToken, StaticControllerScope, StaticObjectRelation,
    StaticOperation, StaticSelectorDefinition,
};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    selector: &StaticSelectorDefinition,
    operations: &[StaticOperation],
) -> Option<Vec<RulesTextToken>> {
    if !super::exact_creature_selector(
        catalog,
        selector,
        StaticControllerScope::Any,
        StaticObjectRelation::Any,
    ) || operations != [StaticOperation::AttacksAttachedControllerEachCombatIfAble]
    {
        return None;
    }
    Some(vec![RulesTextToken::Text(
        "All creatures attack enchanted creature's controller each combat if able.".to_owned(),
    )])
}
