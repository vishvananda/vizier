use crate::{
    AbilityDefId, CardNameId, ColorSet, CostExprId, ManaColor, TokenDefId, TokenDefinition,
    TypeLine,
};

use super::super::fragments::TokenBuilder;
use super::super::token::{RulesTextToken, TermCase};
use super::append_token_characteristics;

pub(crate) fn assert_multicolor_token_oracle_conjunctions() {
    let mut colors = ColorSet::default();
    colors.insert(ManaColor::Red);
    colors.insert(ManaColor::Green);
    assert_eq!(
        render_colors(colors),
        vec![
            RulesTextToken::Color(ManaColor::Red, TermCase::Lowercase),
            RulesTextToken::Text(" and ".to_owned()),
            RulesTextToken::Color(ManaColor::Green, TermCase::Lowercase),
            RulesTextToken::Text(" ".to_owned()),
        ]
    );

    let mut colors = ColorSet::default();
    colors.insert(ManaColor::White);
    colors.insert(ManaColor::Blue);
    colors.insert(ManaColor::Black);
    assert_eq!(
        render_colors(colors),
        vec![
            RulesTextToken::Color(ManaColor::White, TermCase::Lowercase),
            RulesTextToken::Text(", ".to_owned()),
            RulesTextToken::Color(ManaColor::Blue, TermCase::Lowercase),
            RulesTextToken::Text(", and ".to_owned()),
            RulesTextToken::Color(ManaColor::Black, TermCase::Lowercase),
            RulesTextToken::Text(" ".to_owned()),
        ]
    );
}

fn render_colors(colors: ColorSet) -> Vec<RulesTextToken> {
    let token = TokenDefinition {
        transform_into: None,
        id: TokenDefId::from_index(0),
        name: CardNameId::from_index(0),
        mana_cost: CostExprId::from_index(0),
        colors,
        printed_colors: Vec::new(),
        type_line: TypeLine {
            supertypes: crate::TypeList::default(),
            card_types: crate::TypeList::default(),
            subtypes: crate::TypeList::default(),
        },
        power: None,
        toughness: None,
        loyalty: None,
        abilities: Vec::<AbilityDefId>::new(),
        keywords: Vec::new(),
        abilities_as_sentence: false,
        self_reference_is_creature: false,
        copy_changes: Vec::new(),
    };
    let mut output = TokenBuilder::default();
    append_token_characteristics(&mut output, &token);
    output.finish()
}
