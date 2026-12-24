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
            crate::decode_static_restriction(&compiled.abilities[0].program),
            Ok(StaticRestriction::PermanentTypesEnterTapped {
                permanent_types: vec![PermanentType::Artifact, PermanentType::Land],
            })
        );
    }
}
