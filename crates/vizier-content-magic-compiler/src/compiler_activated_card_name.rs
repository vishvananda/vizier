use super::{AbilityAst, EffectSpec, TargetSpecPredicate, activated_effects};
use crate::{ActivationSpec, EffectRecipient, ability_spec};

pub(crate) fn compare_named_top_card(activation: ActivationSpec, missed_damage: i64) -> AbilityAst {
    activated_effects(
        activation,
        vec![ability_spec::one(TargetSpecPredicate::Player)],
        vec![EffectSpec::ScalarValueChoice(
            ability_spec::ValueChoiceSpec {
                domain: vizier_rules::ScalarChoiceKind::CardName,
                chooser: EffectRecipient::Target,
                use_value: ability_spec::ChosenValueUse::CompareTopCard { missed_damage },
                optional: false,
            },
        )],
        None,
    )
}
