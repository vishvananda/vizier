//! Instructions that make or return something in an uncommon way. The near
//! misses must still refuse.
use crate::gather::Gather as _;
use oracle_ir_grammar::model::{ir, mtg_types::CardType};
use vizier_content_magic::{StaticOperation, decode_static_operation};
use vizier_rules::{ActionKind, Operation};

use crate::oracle_node::CompilePath;
use crate::oracle_node::context::Lowering;
use crate::oracle_node::frame;
use crate::oracle_node::tests::audit;

pub(super) fn refusals(type_line: &str, text: &str) -> Vec<String> {
    audit(type_line, text)
        .iter()
        .flat_map(|row| row.refusals.iter().map(|refusal| format!("{refusal:?}")))
        .gather()
}

pub(super) fn compiled(type_line: &str, text: &str) -> crate::CompiledCard {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let ruleset = crate::default_ruleset().unwrap();
    let creature = type_line.contains("Creature");
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000c301",
        "name": "Copies Probe",
        "layout": "normal",
        "mana_cost": if type_line == "Land" { "" } else { "{1}" },
        "type_line": type_line,
        "oracle_text": text,
        "power": creature.then_some("1"),
        "toughness": creature.then_some("1"),
        "loyalty": type_line.contains("Planeswalker").then_some("3"),
        "keywords": [],
    }))
    .unwrap();
    let (path, card) = compiler.compile_with_path(&source, &ruleset);
    assert_eq!(path, CompilePath::Node, "{text}");
    let card = card.unwrap();
    // An emblem template is a linked definition of the card that makes it.
    let linked_cards = crate::link_catalog_dependencies(vec![card.clone()], &ruleset).unwrap();
    let linked = crate::ruleset_for_cards(&ruleset, &linked_cards).unwrap();
    let catalog = crate::build_catalog(linked_cards, &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    card
}

#[test]
fn any_amount_of_life_is_paid_as_the_permanent_enters() {
    let card = compiled(
        "Creature",
        "As this creature enters, pay any amount of life.",
    );
    assert_eq!(
        decode_static_operation(&card.abilities[0].program),
        Ok(StaticOperation::EntersPayLifeAndStore {
            slot: 0,
            maximum: None
        })
    );
    // Energy is not life, and a discard is a different settlement.
    for text in [
        "As this creature enters, you may pay any amount of {E}.",
        "As this creature enters, discard your hand.",
    ] {
        assert!(!refusals("Creature", text).is_empty(), "{text}");
    }
}

#[test]
fn an_emblem_is_one_step_among_the_others() {
    let card = compiled(
        "Planeswalker",
        "+1: Draw a card. You get an emblem with \"You have no maximum hand size.\"\n\
         \u{2212}2: You get an emblem with \"Lands you control have indestructible.\" Draw a card.",
    );
    assert_eq!(card.emblems.len(), 2);
    // One ability links one template.
    let twice = "+1: You get an emblem with \"Lands you control have indestructible.\" Draw a card. You get an emblem with \"Lands you control have indestructible.\" Draw a card.";
    let second = refusals("Planeswalker", twice);
    assert!(
        second
            .iter()
            .any(|refusal| refusal.contains("second emblem template")),
        "{second:?}"
    );
    // The reader of rules about players takes them from the command zone.
    compiled(
        "Planeswalker",
        "+1: Draw a card. You get an emblem with \"Players can't gain life.\"",
    );
    // No collector reads this rule from the command zone.
    let unread = "+1: Draw a card. You get an emblem with \"Creatures can't block.\"";
    assert!(!refusals("Planeswalker", unread).is_empty(), "{unread}");
}

fn runs(card: &crate::CompiledCard, action: ActionKind) -> bool {
    card.abilities.iter().any(|ability| {
        vizier_content_magic::any_operation(&ability.program.operations, &|operation| {
            matches!(operation, Operation::ApplyAction { kind, .. } if *kind == action)
        })
    })
}

#[test]
fn a_set_is_exiled_and_returned_by_one_procedure() {
    for text in [
        "When this enchantment enters, exile all artifacts your opponents control until this enchantment leaves the battlefield.",
        "When this enchantment enters, exile each nonland permanent with mana value 2 or less until this enchantment leaves the battlefield.",
    ] {
        let card = compiled("Enchantment", text);
        assert!(runs(&card, ActionKind::ManageLinkedExileSet), "{text}");
    }
    // Cards of a graveyard go back there, and an opponent's crown ends the
    // exile of a set as well.
    for text in [
        "When this enchantment enters, exile all creature cards from your graveyard until this enchantment leaves the battlefield.",
        "When this enchantment enters, exile all creatures your opponents control until an opponent becomes the monarch.",
    ] {
        let card = compiled("Enchantment", text);
        assert!(
            runs(&card, ActionKind::ManageLinkedExileSet)
                || runs(&card, ActionKind::ManageMonarchExile),
            "{text}"
        );
    }
    // A library has no return, and no other end of the duration is read.
    let text = "When this enchantment enters, exile the top card of each library until this enchantment leaves the battlefield.";
    assert!(!refusals("Enchantment", text).is_empty(), "{text}");
    assert!(exile_until_crown("OpponentsOf"));
    assert!(!exile_until_crown("One"));
}

/// Whether "When this enters, exile all creatures until [players] becomes the
/// monarch" lowers. The grammar prints the text only for an opponent.
fn exile_until_crown(players: &str) -> bool {
    let ability: ir::Ability = serde_json::from_value(serde_json::json!({
        "kind":"Triggered","args":{
            "announcement":{"targets":[],"modes":null},
            "event":{"ZoneChange":{"from":null,"to":"Battlefield",
                "objects":{"kind":"SameObject","args":{"kind":"Source"}}}},
            "intervening_if":null,
            "limits":{"per_turn":null,"total":null},
            "body":{"instructions":[
                {"kind":"Effect","args":{"result":0,"operation":{"kind":"Move","args":{
                    "objects":{"kind":"Zone","args":{"scope":{"Shared":"Battlefield"},
                        "kind":"Permanent","filter":{"kind":"CardType","args":"Creature"}}},
                    "destination":{"Exile":{"visibility":"FaceUp",
                        "arrival":{"counters":[],"states":[]}}},
                    "qualifiers":[]}}}},
                {"kind":"Effect","args":{"result":4_294_967_295_u32,"operation":{"kind":"ReturnAfter",
                    "args":{
                        "objects":{"kind":"Transition","args":{"result":0,"phase":"After"}},
                        "duration":{"UntilEvent":{"Player":{"event":"BecomesMonarch","objects":null,
                            "players":{"kind":players,"args":{"kind":"AbilityController"}}}}}}}}}
            ]}
        }
    }))
    .unwrap();
    frame::lower_ability(&mut Lowering::default(), &ability).is_ok()
}

#[test]
fn a_copy_of_a_card_is_made_by_the_offer_that_casts_it() {
    let text = "When this creature enters, exile target instant or sorcery card from your graveyard and copy it. You may cast the copy without paying its mana cost.";
    let card = compiled("Creature — Spirit", text);
    assert!(runs(&card, ActionKind::OfferPlays));
    // "If you do" reads whether the copy was cast.
    let card = compiled(
        "Creature — Warlock",
        "Whenever you commit a crime, exile up to one target black card from your graveyard and copy it. You may cast the copy. If you do, you lose 2 life.",
    );
    assert!(runs(&card, ActionKind::OfferPlays));
}

#[test]
fn combat_phases_are_added_after_the_current_phase() {
    let card = compiled(
        "Sorcery",
        "After this main phase, there are two additional combat phases.",
    );
    assert!(runs(&card, ActionKind::AddTurnPhases));
    // The engine adds no step.
    assert!(
        !refusals(
            "Creature — Ogre",
            "Whenever this creature deals combat damage to a player, you get that many additional upkeep steps after this phase.",
        )
        .is_empty()
    );
}

/// Rule 205.1a: "it loses all other card types" sets the card types of a
/// copy. Oracle Grammar reads no card that enters as a copy with this
/// sentence, so the exception goes to its owner.
#[test]
fn a_copy_takes_exactly_the_card_types_of_its_exception() {
    let exceptions = [ir::CopyException::SetCardTypes(vec![CardType::Artifact])];
    let definition = crate::oracle_node::tokens::copy::exception_definition(
        &mut Lowering::default(),
        "Operation",
        &exceptions[0],
        &exceptions,
    )
    .unwrap();
    assert_eq!(definition.permanent_types, [crate::PermanentType::Artifact]);
    assert_eq!(
        definition.copy_changes,
        [vizier_content_magic::token_copy_program::CopyChange::SetCardTypes]
    );
    // One exception states the card types of the copy.
    let twice = [
        ir::CopyException::SetCardTypes(vec![CardType::Artifact]),
        ir::CopyException::AddCardTypes(vec![CardType::Creature]),
    ];
    assert!(
        crate::oracle_node::tokens::copy::exception_definition(
            &mut Lowering::default(),
            "Operation",
            &twice[0],
            &twice,
        )
        .is_err()
    );
}

#[test]
fn an_optional_copy_and_its_optional_cast_are_one_offer() {
    let card = compiled(
        "Artifact",
        "When this artifact enters, you may exile an instant card with mana value 2 or less from your hand.\n{2}, {T}: You may copy the exiled card. If you do, you may cast the copy without paying its mana cost.",
    );
    assert!(runs(&card, ActionKind::OfferPlays));
}

#[test]
fn a_player_manifests_from_their_own_library_alone() {
    let card = compiled(
        "Instant",
        "Exile target creature. Its controller manifests the top card of their library.",
    );
    assert!(runs(&card, ActionKind::ManifestCards));
    assert!(
        !refusals(
            "Creature",
            "Whenever this creature deals combat damage to a player, cloak the top card of that player's library.",
        )
        .is_empty()
    );
}

#[test]
fn craft_takes_a_land_type_as_its_material() {
    let card = compiled("Artifact", "Craft with Island {3}{U}");
    assert!(
        card.abilities
            .iter()
            .any(|ability| { !ability.spec.additional_costs.is_empty() })
    );
}

#[test]
fn a_card_chosen_from_a_hand_is_exiled_until_the_source_leaves() {
    let card = compiled(
        "Creature",
        "When this creature enters, target opponent reveals their hand. You choose a nonland card from it. Exile that card until this creature leaves the battlefield.",
    );
    assert!(runs(&card, ActionKind::ManageLinkedExileSet));
    assert!(!runs(&card, ActionKind::ManageMonarchExile));
}

#[test]
fn an_opponent_becoming_the_monarch_ends_a_temporary_exile() {
    let card = compiled(
        "Creature",
        "When this creature enters, exile target creature an opponent controls until an opponent becomes the monarch.",
    );
    assert!(runs(&card, ActionKind::ManageMonarchExile));
    assert!(!runs(&card, ActionKind::ManageLinkedExile));
}
