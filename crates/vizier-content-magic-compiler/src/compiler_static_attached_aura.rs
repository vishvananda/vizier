use crate::{AbilityAst, StaticPermanentSelector};

pub(crate) fn attached_flying_only_blocker(
    selector: StaticPermanentSelector,
) -> (AbilityAst, &'static str, &'static str) {
    let (granted, granted_syntax, granted_mechanic) =
        crate::compiler_static_flying_only::block_only_flying();
    grant_attached_ability(
        selector,
        granted,
        granted_syntax,
        granted_mechanic,
        "static.attached_flying_only_blocker",
    )
}

pub(crate) fn attached_ward(
    selector: StaticPermanentSelector,
    granted: (AbilityAst, &'static str, &'static str),
) -> (AbilityAst, &'static str, &'static str) {
    grant_attached_ability(
        selector,
        granted.0,
        granted.1,
        granted.2,
        "static.attached_ward",
    )
}

fn grant_attached_ability(
    selector: StaticPermanentSelector,
    granted: AbilityAst,
    granted_syntax: &'static str,
    granted_mechanic: &'static str,
    syntax: &'static str,
) -> (AbilityAst, &'static str, &'static str) {
    (
        AbilityAst::StaticGrantAbility {
            condition: None,
            selector,
            granted: Box::new(granted),
            granted_syntax,
            granted_mechanic,
            granted_ability_ordinal: 0,
        },
        syntax,
        "continuous.grant_ability",
    )
}
