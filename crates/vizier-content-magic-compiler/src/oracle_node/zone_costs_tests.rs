use crate::oracle_node::{NodeAbility, tests::audit};
use crate::{
    AbilityZone, AdditionalCostExtension as Extension, AdditionalCostSpec as Cost, NumberExpr,
    PermanentType, RegionCardType, TargetSpecPredicate,
};

fn activation_costs(type_line: &str, text: &str) -> Vec<Cost> {
    let rows = audit(type_line, text);
    let Some(NodeAbility::Activated(ability)) = &rows[0].lowered else {
        panic!("{text}: {:?}", rows[0].refusals)
    };
    ability.activation.additional_costs.clone()
}

fn refused(type_line: &str, text: &str) {
    let rows = audit(type_line, text);
    assert!(rows[0].lowered.is_none(), "{text}");
    assert!(!rows[0].refusals.is_empty(), "{text}");
}

fn graveyard(count: u16, card_types: Vec<RegionCardType>, exclude_source: bool) -> Cost {
    Cost::Extension(Extension::ExileCardsFromYourGraveyard {
        count,
        card_types,
        exclude_source,
    })
}

#[test]
fn counted_graveyard_exile_keeps_count_type_and_other() {
    let creature = RegionCardType::Permanent(PermanentType::Creature);
    for (text, expected) in [
        (
            "Exile three cards from your graveyard: You gain 1 life.",
            graveyard(3, Vec::new(), false),
        ),
        (
            "Exile two creature cards from your graveyard: You gain 1 life.",
            graveyard(2, vec![creature], false),
        ),
        (
            "Exile two other creature cards from your graveyard: You gain 1 life.",
            graveyard(2, vec![creature], true),
        ),
        (
            "Exile another creature card from your graveyard: You gain 1 life.",
            graveyard(1, vec![creature], true),
        ),
    ] {
        assert_eq!(
            activation_costs("Creature — Zombie", text),
            [expected],
            "{text}"
        );
    }
}

#[test]
fn one_subtype_card_uses_the_zone_card_predicate() {
    assert_eq!(
        activation_costs(
            "Creature — Elf",
            "{T}, Exile an Elf card from your graveyard: You gain 1 life."
        ),
        [Cost::Exile(TargetSpecPredicate::ZoneCards {
            zone: AbilityZone::Graveyard,
            card_types: Vec::new(),
            required_supertypes: Vec::new(),
            required_subtypes: vec!["Elf".into()],
        })]
    );
}

#[test]
fn inexact_graveyard_and_library_costs_are_refused() {
    for text in [
        "{X}, {T}, Exile an artifact card with mana value X from your graveyard: You gain 1 life.",
        "Exile two Elf cards from your graveyard: You gain 1 life.",
        "{B}{G}, Exile a Fungus card from a graveyard: You gain 1 life.",
        "{X}, Mill X cards: You gain 1 life.",
    ] {
        refused("Creature — Zombie", text);
    }
}

/// The order of the library fixes the cards, so the payer chooses nothing.
#[test]
fn a_cost_exiles_a_stated_number_of_top_cards() {
    assert_eq!(
        activation_costs(
            "Creature \u{2014} Zombie",
            "Exile the top two cards of your library: You gain 1 life.",
        ),
        [Cost::Extension(Extension::MoveLibraryTop {
            count: 2,
            destination: vizier_content_magic::LibraryTopDestination::Exile,
        })]
    );
}

#[test]
fn graveyard_cards_and_the_exiled_source_share_one_cost() {
    let costs = activation_costs(
        "Creature — Zombie",
        "{T}, Exile two cards from your graveyard and this creature: You gain 1 life.",
    );
    assert_eq!(costs.len(), 1, "{costs:?}");
}

#[test]
fn return_costs_keep_pool_count_and_source() {
    for (text, count) in [
        (
            "Return a land you control to its owner's hand: You gain 1 life.",
            1,
        ),
        (
            "Return two lands you control to their owner's hand: You gain 1 life.",
            2,
        ),
    ] {
        assert_eq!(
            activation_costs("Creature — Moonfolk", text),
            [Cost::Extension(Extension::ReturnPermanentsToHand {
                predicate: TargetSpecPredicate::PermanentTypes(vec![PermanentType::Land]),
                count: NumberExpr::Constant(count),
            })],
            "{text}"
        );
    }
    let source = activation_costs(
        "Creature — Spirit",
        "Return this creature to its owner's hand: You gain 1 life.",
    );
    assert!(matches!(
        source.as_slice(),
        [cost] if super::cost::returns_source(cost)
    ));
    for text in [
        "Return a tapped creature you control to its owner's hand: You gain 1 life.",
        "Return a Forest you control to its owner's hand: You gain 1 life.",
    ] {
        let costs = activation_costs("Creature — Elf", text);
        assert!(
            matches!(
                costs.as_slice(),
                [Cost::Extension(Extension::ReturnPermanentsToHand { .. })]
            ),
            "{text}: {costs:?}"
        );
        assert!(!super::cost::returns_source(&costs[0]), "{text}");
    }
}

#[test]
fn inexact_return_costs_are_refused() {
    for text in [
        "Return a creature to its owner's hand: You gain 1 life.",
        "Return X lands to their owner's hand: You gain 1 life.",
    ] {
        refused("Creature — Spirit", text);
    }
}

/// The payer announces how many lands the cost returns (rule 107.3a).
#[test]
fn a_return_cost_takes_an_announced_number_of_lands() {
    assert_eq!(
        activation_costs(
            "Creature — Spirit",
            "Return X lands you control to their owner's hand: You gain 1 life.",
        ),
        [Cost::Extension(Extension::Counted {
            each: Box::new(Cost::Extension(Extension::ReturnPermanentsToHand {
                predicate: TargetSpecPredicate::PermanentTypes(vec![PermanentType::Land]),
                count: NumberExpr::Constant(1),
            })),
            amount: vizier_content_magic::CostAmount::ChosenX,
            reduces: 0,
        })]
    );
}

#[test]
fn the_returned_source_and_a_sacrifice_share_one_payment() {
    let costs = activation_costs(
        "Enchantment",
        "Sacrifice a creature, Return this enchantment to its owner's hand: You gain 1 life.",
    );
    assert_eq!(costs.len(), 2, "{costs:?}");
}

#[test]
fn several_discards_are_one_chosen_card_each() {
    let discard = Cost::Extension(Extension::DiscardChosenCard);
    assert_eq!(
        activation_costs("Enchantment", "Discard two cards: You gain 1 life."),
        [discard.clone(), discard.clone()]
    );
    assert_eq!(
        activation_costs("Enchantment", "Discard three cards: You gain 1 life."),
        [discard.clone(), discard.clone(), discard]
    );
    // At random is its own exact cost: the game picks the cards (701.9b).
    assert_eq!(
        activation_costs(
            "Enchantment",
            "Discard two cards at random: You gain 1 life."
        ),
        [Cost::Extension(Extension::DiscardRandomCards(2))]
    );
    // The payer announces X (rule 107.3a). A mana X beside it would have a
    // second bound.
    assert_eq!(
        activation_costs("Enchantment", "Discard X cards: You gain 1 life."),
        [Cost::Extension(Extension::DiscardXCards(None))]
    );
    // All X of one cost are one number (rule 107.3i).
    let rows = audit("Enchantment", "{X}, Discard X cards: You gain 1 life.");
    let Some(NodeAbility::Activated(ability)) = &rows[0].lowered else {
        panic!("{:?}", rows[0].refusals)
    };
    assert_eq!(
        ability
            .activation
            .mana_cost
            .as_ref()
            .map(|mana| mana.symbols.as_slice()),
        Some(&[crate::ManaSymbol::Variable][..])
    );
    assert_eq!(
        ability.activation.additional_costs,
        [Cost::Extension(Extension::DiscardXCards(None))]
    );
    // The engine counts the X of a discard only when it is the one other
    // part, and X cards at random are not a choice of the payer.
    for text in [
        "{X}, Discard X cards, Sacrifice a creature: You gain 1 life.",
        "{X}, Discard X cards at random: You gain 1 life.",
    ] {
        refused("Enchantment", text);
    }
}

#[test]
fn new_cost_shapes_build_and_validate_a_catalog() {
    for (number, text) in [
        "Exile two creature cards from your graveyard: You gain 1 life.",
        "Exile an Elf card from your graveyard: You gain 1 life.",
        "Return a tapped creature you control to its owner's hand: You gain 1 life.",
        "Return this creature to its owner's hand: You gain 1 life.",
        "Discard two cards: You gain 1 life.",
        "As an additional cost to cast this spell, exile two creature cards from your graveyard.",
    ]
    .into_iter()
    .enumerate()
    {
        let source = serde_json::from_value(serde_json::json!({
            "oracle_id": format!("00000000-0000-4000-8000-00000000e9{number:02}"),
            "name": "Zone Cost Probe", "layout": "normal", "mana_cost": "{1}",
            "type_line": "Creature — Elf", "power": "1", "toughness": "1", "oracle_text": text
        }))
        .unwrap();
        let rules = crate::default_ruleset().unwrap();
        let (path, result) = crate::OracleGrammarCompiler::shared()
            .unwrap()
            .compile_with_path(&source, &rules);
        assert_eq!(
            path,
            crate::oracle_node::CompilePath::Node,
            "{text}: {result:?}"
        );
        let compiled = result.unwrap();
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&compiled)).unwrap();
        let catalog = crate::build_catalog(vec![compiled], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}
