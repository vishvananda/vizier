//! Offers to cast or play cards while an ability resolves (rules 118.9 and
//! 608.2g).

use crate::gather::Gather as _;
use vizier_content_magic::RegionCardType;
use vizier_rules::{ActionKind, EntryTerm, GrantMana, OfferTerms, Operation, PlayTerms, Register};

use super::CompilePath;

/// The greatest mana value that an offer accepts.
#[derive(Debug, PartialEq, Eq)]
enum Bound {
    Unlimited,
    Printed(i64),
    Computed,
}

/// What one offer of a card's programs states.
#[derive(Debug, PartialEq, Eq)]
struct Offer {
    terms: OfferTerms,
    plays: i64,
    card_types: i64,
    maximum: Bound,
}

const FREE: OfferTerms = OfferTerms {
    one_per_owner: false,
    mandatory: false,
    parts: vizier_rules::OfferedParts::NONE,
    copies: 0,
    lands: false,
    terms: PlayTerms {
        free: true,
        life: false,
        mana: GrantMana::Normal,
        graveyard: vizier_rules::SpellGraveyard::Unchanged,
        entry: EntryTerm::None,
    },
};

fn offers(type_line: &str, text: &str) -> Vec<Offer> {
    offers_for(type_line, "{1}", text)
}

fn offers_for(type_line: &str, mana_cost: &str, text: &str) -> Vec<Offer> {
    let rules = crate::default_ruleset().unwrap();
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let mut input = super::tests::probe_source(type_line, text);
    input.mana_cost = Some(mana_cost.to_owned());
    let (path, card) = grammar.compile_with_path(&input, &rules);
    let card = card.unwrap_or_else(|error| panic!("{text}: {error:?}"));
    assert_eq!(path, CompilePath::Node, "{text}");
    card.abilities
        .iter()
        .flat_map(|ability| {
            let mut found = Vec::new();
            collect(
                &ability.program.operations,
                &ability.program.operations,
                &mut found,
            );
            found
        })
        .gather()
}

/// The offers of a block and of the blocks of its branches.
fn collect(root: &[Operation], block: &[Operation], found: &mut Vec<Offer>) {
    for operation in block {
        if let Operation::If {
            then_operations,
            else_operations,
            ..
        } = operation
        {
            collect(root, then_operations, found);
            collect(root, else_operations, found);
        }
        let Operation::ApplyAction {
            kind: ActionKind::OfferPlays,
            inputs,
            ..
        } = operation
        else {
            continue;
        };
        let value = |index: usize| constant(root, inputs[index]);
        found.push(Offer {
            terms: OfferTerms::from_code(value(2).expect("terms are a constant"))
                .expect("known terms"),
            plays: value(3).expect("plays are a constant"),
            card_types: value(4).expect("card types are a constant"),
            maximum: match inputs.get(5) {
                Some(bound) => constant(root, *bound).map_or(Bound::Computed, Bound::Printed),
                None => Bound::Unlimited,
            },
        });
    }
}

fn constant(operations: &[Operation], register: Register) -> Option<i64> {
    operations.iter().find_map(|operation| {
        let Operation::ConstInt { out, value } = operation else {
            return vizier_rules::register_flow::blocks(operation)
                .into_iter()
                .find_map(|block| constant(block, register));
        };
        (*out == register).then_some(*value)
    })
}

fn refused(text: &str) {
    let rules = crate::default_ruleset().unwrap();
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let input = super::tests::probe_source("Sorcery", text);
    let (_, card) = grammar.compile_with_path(&input, &rules);
    assert!(card.is_err(), "{text}");
}

fn one(terms: OfferTerms, card_types: i64, maximum: Bound) -> Offer {
    Offer {
        terms,
        plays: 1,
        card_types,
        maximum,
    }
}

#[test]
fn an_inspected_hand_offers_one_optional_free_spell() {
    for text in [
        "Whenever this creature deals combat damage to a player, look at that player's hand. You may cast a spell from among those cards without paying its mana cost.",
        "Whenever this creature deals combat damage to a player, you may look at that player's hand. If you do, you may cast a spell from among those cards without paying its mana cost.",
    ] {
        assert_eq!(
            offers("Creature — Horror", text),
            [one(FREE, 0, Bound::Unlimited)]
        );
    }
}

#[test]
fn a_cast_from_hand_carries_the_condition_on_the_spell() {
    let either =
        i64::from(RegionCardType::Instant.runtime_bit() | RegionCardType::Sorcery.runtime_bit());
    for (type_line, text, expected) in [
        (
            "Creature — Angel",
            "Whenever this creature deals combat damage to a player, you may cast a spell from your hand without paying its mana cost.",
            one(FREE, 0, Bound::Unlimited),
        ),
        (
            "Creature — Wizard",
            "{2}{U}, {T}: You may cast an instant or sorcery spell from your hand without paying its mana cost.",
            one(FREE, either, Bound::Unlimited),
        ),
        (
            "Sorcery",
            "You may cast a spell with mana value 3 or less from your hand without paying its mana cost.",
            one(FREE, 0, Bound::Printed(3)),
        ),
        (
            "Creature — Wizard",
            "Whenever this creature attacks, you may cast a spell with mana value X or less from your hand without paying its mana cost, where X is the number of attacking creatures.",
            one(FREE, 0, Bound::Computed),
        ),
    ] {
        assert_eq!(offers(type_line, text), [expected], "{text}");
    }
}

#[test]
fn each_part_of_an_offer_is_read_by_itself() {
    assert_eq!(
        offers(
            "Creature — Construct",
            "When this creature enters, you may cast target instant card from your graveyard without paying its mana cost. If that spell would be put into your graveyard, exile it instead.",
        ),
        [one(
            OfferTerms {
                copies: 0,
                terms: PlayTerms {
                    graveyard: vizier_rules::SpellGraveyard::Exile,
                    ..FREE.terms
                },
                ..FREE
            },
            0,
            Bound::Unlimited
        )]
    );
    assert_eq!(
        offers(
            "Sorcery",
            "You may cast up to two spells from your hand without paying their mana costs.",
        ),
        [Offer {
            plays: 2,
            ..one(FREE, 0, Bound::Unlimited)
        }]
    );
}

#[test]
fn a_cast_that_the_offer_cannot_state_is_refused() {
    for text in [
        // The action has no operand for these conditions.
        "You may cast a spell with mana value 3 or greater from your hand without paying its mana cost.",
        // Several players cannot share one offer.
        "Each player may cast a spell from their hand without paying its mana cost.",
    ] {
        refused(text);
    }
}

#[test]
fn a_cast_without_a_may_cannot_be_declined() {
    let mandatory = OfferTerms {
        mandatory: true,
        ..FREE
    };
    assert_eq!(
        offers(
            "Enchantment",
            "At the beginning of each player's upkeep, that player reveals a card at random from their hand. If it's a land card, the player puts it onto the battlefield. Otherwise, the player casts it without paying its mana cost if able.",
        ),
        [one(mandatory, 0, Bound::Unlimited)]
    );
    assert_eq!(
        offers(
            "Sorcery",
            "Exile target instant or sorcery card from your graveyard and target instant or sorcery card from an opponent's graveyard. Copy those cards. Cast the copies if able without paying their mana costs. Exile Node Probe.",
        )[0]
        .terms,
        OfferTerms {
            copies: 1,
            ..mandatory
        }
    );
    // The owner can decline the cast that a "may" holds.
    assert_eq!(
        offers(
            "Instant",
            "The owner of target nonenchantment permanent shuffles it into their library, then exiles the top card of their library. If it's a land card, they put it onto the battlefield. Otherwise, they may cast it without paying its mana cost.",
        ),
        [one(FREE, 0, Bound::Unlimited)]
    );
}

#[test]
fn linked_offer_keeps_normal_cost_face_test_and_stack_destination() {
    let mut terms = OfferTerms::default();
    terms.terms.graveyard = vizier_rules::SpellGraveyard::OwnersLibraryBottom;
    let either =
        i64::from(RegionCardType::Instant.runtime_bit() | RegionCardType::Sorcery.runtime_bit());
    assert_eq!(
        offers(
            "Creature — Wizard",
            "Whenever this creature attacks, you may cast an instant or sorcery spell from among cards exiled with it. If that spell would be put into a graveyard, put it on the bottom of its owner's library instead.",
        ),
        [one(terms, either, Bound::Unlimited)]
    );
}

#[test]
fn a_name_in_cast_history_constrains_only_the_offered_spell() {
    let face = vizier_rules::OfferFace {
        name_cast_this_turn: true,
        ..Default::default()
    };
    assert_eq!(vizier_rules::OfferFace::from_code(face.code()), Some(face));
    assert_eq!(vizier_rules::OfferFace::from_code(1 << 30), None);
    assert_eq!(
        offers(
            "Artifact",
            "{1}, {T}: You may cast a spell from your hand without paying its mana cost if it has the same name as a spell that was cast this turn.",
        ),
        [one(FREE, i64::from(face.code()), Bound::Unlimited)]
    );
}

#[test]
fn owner_and_face_of_an_exiled_card_select_it_before_the_offer() {
    let found = offers(
        "Sorcery",
        "You may cast up to three spells from among face-up cards your opponents own from exile \
         without paying their mana costs.",
    );
    let expected = Offer {
        plays: 3,
        ..one(FREE, 0, Bound::Unlimited)
    };
    assert_eq!(found, [expected]);
    // A counter on the card is a fact of the card too, but its color is not.
    refused(
        "You may cast up to three spells from among face-down cards your opponents own from exile without paying their mana costs.",
    );
}

#[test]
fn a_shared_card_type_passes_the_other_object_to_the_offer() {
    let text = "Counter target spell. You may cast a spell that shares a card type with it from your hand without paying its mana cost.";
    // The bound and the subtype stay open; the object follows them.
    assert_eq!(
        offers("Instant", text),
        [one(FREE, 0, Bound::Printed(i64::from(u32::MAX)))]
    );
    // The offer reads card types of another object, no other shared value.
    for quality in ["a color", "a creature type", "a name"] {
        refused(&text.replace("a card type", quality));
    }
}

/// The next instruction names the cards of the controller's own mill, so the
/// mill reports them. The grammar reads no near miss of these words.
#[test]
fn a_milled_spell_of_the_controllers_own_mill_is_offered() {
    let either =
        i64::from(RegionCardType::Instant.runtime_bit() | RegionCardType::Sorcery.runtime_bit());
    assert_eq!(
        offers_for(
            "Sorcery",
            "{X}{U}{R}",
            "Mill X cards. You may cast an instant or sorcery spell with mana value X or less from among them without paying its mana cost."
        ),
        [one(FREE, either, Bound::Computed)]
    );
}
