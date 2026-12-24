#[cfg(test)]
use crate::AbilityAst;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn source_keyword_choice_compiles_without_card_identity() {
        let card = crate::compiler_activated_tests::compile_activation_fixture(
            "{0}: This creature gets -1/-1 and gains your choice of banding, flying, first strike, or trample until end of turn.",
            "Creature",
        );
        let AbilityAst::ActivatedEffects {
            mode_choice: Some(choice),
            ..
        } = &card.abilities[0].ast
        else {
            panic!("activated mode choice")
        };
        assert!(choice.extension.choose_on_resolution);
        assert_eq!((choice.minimum, choice.maximum), (1, 1));
        assert_eq!(choice.modes.len(), 4);
        let ability = &card.abilities[0];
        assert!(crate::catalog_builder::display::is_node_lowered(ability));
        assert_eq!(ability.modes.len(), 4);
        for mode in &ability.modes {
            assert_eq!(mode.continuous_programs.len(), 2);
            assert_eq!(
                mode.program
                    .operations
                    .iter()
                    .filter(|op| matches!(op, vizier_rules::Operation::ConstInt { value: -1, .. }))
                    .count(),
                2
            );
        }
        assert_eq!(
            ability.keywords,
            vec![
                crate::GrantedKeyword::Banding,
                crate::GrantedKeyword::Flying,
                crate::GrantedKeyword::FirstStrike,
                crate::GrantedKeyword::Trample,
            ]
        );
    }
}
