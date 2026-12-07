use crate::{AbilityAst, EffectSpec, PermanentType, StaticRuleEffect};

pub(crate) fn typed(
    permanent_types: Vec<PermanentType>,
    opponents_only: bool,
) -> Option<(AbilityAst, &'static str, &'static str)> {
    if permanent_types.len() < if opponents_only { 1 } else { 2 } {
        return None;
    }
    let (rule, syntax, mechanic) = if opponents_only {
        (
            StaticRuleEffect::OpponentsPermanentTypesEnterTapped { permanent_types },
            "static.opponents_permanent_types_enter_tapped",
            "replacement.opponents_permanent_types_enter_tapped",
        )
    } else {
        (
            StaticRuleEffect::PermanentTypesEnterTapped { permanent_types },
            "static.permanent_types_enter_tapped",
            "replacement.permanent_types_enter_tapped",
        )
    };
    Some((
        crate::ability_spec::static_effect_ast(EffectSpec::StaticEffectDiscardMayTopdeck(rule)),
        syntax,
        mechanic,
    ))
}

#[cfg(test)]
pub(super) mod tests {
    use crate::{PermanentType, StaticRestriction};

    pub(in crate::compiler_static_replacement) fn assert_root_maze_lowers_to_global_typed_entry_restriction()
     {
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000292","name":"Generic Maze","layout":"normal","mana_cost":"{G}","type_line":"Enchantment","oracle_text":"Artifacts and lands enter tapped."}"#;
        let compiled =
            crate::compile_oracle_fixture(source, &crate::default_ruleset().expect("ruleset"))
                .expect("global entry rule");
        assert_eq!(
            compiled.abilities[0].mechanic_id,
            "replacement.permanent_types_enter_tapped"
        );
        assert_eq!(
            crate::decode_static_restriction(&compiled.abilities[0].program),
            Ok(StaticRestriction::PermanentTypesEnterTapped {
                permanent_types: vec![PermanentType::Artifact, PermanentType::Land],
            })
        );
    }
}
