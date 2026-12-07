//! Resolve a reminder-defined named token directly into typed authoring data.
use crate::{AbilityAst, ActivationSpec, EffectSpec, StaticPermanentSelector, TokenSpec};
type Parsed = (AbilityAst, &'static str, &'static str);

pub(crate) fn attached_grant(
    selector: StaticPermanentSelector,
    activation: ActivationSpec,
    token: TokenSpec,
) -> Parsed {
    (
        AbilityAst::StaticGrantAbility {
            condition: None,
            selector,
            granted: Box::new(crate::ability_spec::activated_effects(
                activation,
                Vec::new(),
                vec![EffectSpec::CreateToken {
                    count: crate::ResolutionNumberExpression::Constant(1),
                    token,
                }],
                None,
            )),
            granted_syntax: "activated.create_defined_token",
            granted_mechanic: "object.create_token",
            granted_ability_ordinal: 0,
        },
        "static.attached_named_token",
        "continuous.grant_ability",
    )
}
