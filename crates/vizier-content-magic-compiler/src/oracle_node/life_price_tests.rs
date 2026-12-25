//! A permitted or offered spell that the player pays for with life equal to
//! its mana value (rules 118.9 and 119.4).

use vizier_rules::{OfferTerms, PlayTerms};

#[test]
fn a_price_in_life_is_a_term_of_a_grant_and_of_an_offer() {
    let rules = crate::default_ruleset().unwrap();
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    for (type_line, text) in [
        (
            "Creature — Rat Ninja",
            "Whenever this creature deals combat damage to a player, exile the top card of each player's library. Until end of turn, you may play one of those cards. If you cast a spell this way, pay life equal to its mana value rather than paying its mana cost.",
        ),
        (
            "Legendary Artifact Creature — Necron",
            "Lord of the Pyrrhian Legions — Whenever this creature attacks, you may cast an artifact spell from your hand or graveyard by paying life equal to its mana value rather than paying its mana cost.",
        ),
    ] {
        let input = super::tests::probe_source(type_line, text);
        let (_, card) = grammar.compile_with_path(&input, &rules);
        card.unwrap_or_else(|error| panic!("{text}: {error:?}"));
    }
}

#[test]
fn every_code_of_the_terms_of_a_price_in_life_reads_back() {
    let life = PlayTerms {
        life: true,
        ..PlayTerms::NORMAL
    };
    assert_eq!(PlayTerms::from_code(life.code()), Some(life));
    let offer = OfferTerms {
        terms: life,
        ..OfferTerms::default()
    };
    assert_eq!(OfferTerms::from_code(offer.code()), Some(offer));
}
