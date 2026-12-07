//! Chosen tribal bonuses reuse the static selector and ordinary locked-recipient effects.
use crate::ability_spec::{ChosenValueUse, ValueChoiceSpec};
use crate::{
    AbilityAst, AbilitySpec, EffectDuration, EffectRecipient, EffectSpec, StaticControllerScope,
    StaticObjectRelation, StaticPermanentEffect,
};
use vizier_rules::{Program, ScalarChoiceKind};

fn choice() -> ValueChoiceSpec {
    ValueChoiceSpec {
        domain: ScalarChoiceKind::CreatureType,
        chooser: EffectRecipient::AbilityController,
        use_value: ChosenValueUse::Record {
            recipient: EffectRecipient::Source,
        },
        optional: false,
    }
}

pub(crate) fn temporary_pump(
    power: i64,
    toughness: i64,
    keyword: Option<crate::GrantedKeyword>,
) -> (AbilityAst, &'static str, &'static str) {
    let mut selector = crate::compiler_static_power_toughness::creature_selector(None);
    selector.controller = StaticControllerScope::SourceController;
    selector.object_relation = StaticObjectRelation::ChosenCreatureType;
    let mut effects = vec![StaticPermanentEffect::ModifyPowerToughness { power, toughness }];
    if let Some(keyword) = keyword {
        effects.push(StaticPermanentEffect::GrantKeyword(keyword));
    }
    (
        crate::ability_spec::spell_effects(
            Vec::new(),
            vec![
                EffectSpec::ScalarValueChoice(choice()),
                EffectSpec::StaticSelectedPermanentEffects { selector, effects },
            ],
            Some(EffectDuration::UntilEndOfTurn),
        ),
        "spell.chosen_type_power_toughness",
        "continuous.chosen_type_power_toughness_until_end_of_turn",
    )
}

fn values(spec: &AbilitySpec) -> Option<(i64, i64, Option<crate::GrantedKeyword>)> {
    let [
        EffectSpec::ScalarValueChoice(selected),
        EffectSpec::StaticSelectedPermanentEffects { selector, effects },
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    let mut expected = crate::compiler_static_power_toughness::creature_selector(None);
    expected.controller = StaticControllerScope::SourceController;
    expected.object_relation = StaticObjectRelation::ChosenCreatureType;
    (*selected == choice()
        && *selector == expected
        && spec.kind == crate::AbilityKind::Spell
        && spec.targets.is_empty()
        && spec.duration == Some(EffectDuration::UntilEndOfTurn))
    .then_some(())?;
    match effects.as_slice() {
        [StaticPermanentEffect::ModifyPowerToughness { power, toughness }] => {
            Some((*power, *toughness, None))
        }
        [
            StaticPermanentEffect::ModifyPowerToughness { power, toughness },
            StaticPermanentEffect::GrantKeyword(keyword),
        ] => Some((*power, *toughness, Some(*keyword))),
        _ => None,
    }
}

pub(super) fn contributions(spec: &AbilitySpec) -> Option<Vec<Program>> {
    let (_, _, keyword) = values(spec)?;
    let mut programs =
        vec![crate::compiler_continuous_effect::captured_power_toughness_contribution()];
    if keyword.is_some() {
        programs.push(crate::compiler_continuous_effect::captured_keyword_contribution_at(3));
    }
    Some(programs)
}

pub(super) fn lower(spec: &AbilitySpec) -> Option<Program> {
    let (power, toughness, keyword) = values(spec)?;
    Some(vizier_content_magic::chosen_type_pump_program(
        power, toughness, keyword,
    ))
}

#[cfg(test)]
#[path = "compiler_chosen_type_pump_tests.rs"]
pub(crate) mod tests;
