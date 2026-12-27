//! Static permissions to play cards from a zone (rules 116.2a, 305.1 and
//! 601.3).

use crate::gather::Gather as _;
use vizier_content_magic::decode_static_play_permissions;
use vizier_rules::{
    EntryTerm, PlayActions, PlayFrequency, PlayPermission, PlayPermissionCards, PlayTerms,
    PlayWindow, PlayZone,
};

use super::CompilePath;

fn card(type_line: &str, text: &str) -> (CompilePath, Result<crate::CompiledCard, String>) {
    let rules = crate::default_ruleset().unwrap();
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let input = super::tests::probe_source(type_line, text);
    let (path, card) = grammar.compile_with_path(&input, &rules);
    (path, card.map_err(|error| format!("{error:?}")))
}

/// Every permission of the card, with the subtype words its predicate reads.
fn permissions(card: &crate::CompiledCard) -> Vec<(PlayPermission, bool, Vec<String>)> {
    card.abilities
        .iter()
        .filter_map(|ability| decode_static_play_permissions(&ability.program))
        .flatten()
        .map(|row| {
            (
                row.permission,
                row.predicate.is_some(),
                row.words.iter().map(str::to_owned).collect(),
            )
        })
        .gather()
}

const fn graveyard(actions: PlayActions) -> PlayPermission {
    PlayPermission {
        zone: PlayZone::Graveyard,
        cards: PlayPermissionCards::ZoneCards,
        actions,
        frequency: PlayFrequency::Unlimited,
        window: PlayWindow::AnyTurn,
        terms: PlayTerms::NORMAL,
    }
}

const fn once(zone: PlayZone, window: PlayWindow) -> PlayPermission {
    PlayPermission {
        zone,
        cards: PlayPermissionCards::ZoneCards,
        actions: PlayActions::Spells,
        frequency: PlayFrequency::OnceEachTurn,
        window,
        terms: PlayTerms::NORMAL,
    }
}

const fn own(zone: PlayZone) -> PlayPermission {
    PlayPermission {
        zone,
        cards: PlayPermissionCards::OwnCard,
        actions: PlayActions::Spells,
        frequency: PlayFrequency::Unlimited,
        window: PlayWindow::AnyTurn,
        terms: PlayTerms::NORMAL,
    }
}

type Row = (PlayPermission, bool, &'static [&'static str]);

#[test]
fn zone_permissions_lower_to_typed_operands() {
    let cases: [(&str, &str, &[Row]); 10] = [
        (
            "Creature — Spirit",
            "You may cast this card from your graveyard.",
            &[(own(PlayZone::Graveyard), false, &[])],
        ),
        (
            "Creature — Spirit",
            "You may cast this card from exile.",
            &[(own(PlayZone::Exile), false, &[])],
        ),
        (
            "Enchantment",
            "You may play Forests from your graveyard.",
            &[(graveyard(PlayActions::Lands), true, &["Forest"])],
        ),
        (
            "Enchantment",
            "You may play Desert lands from your graveyard.",
            &[(graveyard(PlayActions::Lands), true, &["Desert"])],
        ),
        (
            "Enchantment",
            "You may play lands and cast Insect spells from your graveyard.",
            &[
                (graveyard(PlayActions::Lands), true, &[]),
                (graveyard(PlayActions::Spells), true, &["Insect"]),
            ],
        ),
        (
            "Enchantment",
            "Once during each of your turns, you may cast a Zombie creature spell from your graveyard.",
            &[(
                once(PlayZone::Graveyard, PlayWindow::OwnTurn),
                true,
                &["Zombie"],
            )],
        ),
        (
            "Enchantment",
            "Once during each of your turns, you may cast an Aura or Equipment spell from your graveyard.",
            &[(
                once(PlayZone::Graveyard, PlayWindow::OwnTurn),
                true,
                &["Aura", "Equipment"],
            )],
        ),
        (
            "Enchantment",
            "Once during each of your turns, you may cast a creature spell from your graveyard.",
            &[(once(PlayZone::Graveyard, PlayWindow::OwnTurn), true, &[])],
        ),
        (
            "Enchantment",
            "Once each turn, you may cast an instant or sorcery spell from the top of your library.",
            &[(once(PlayZone::LibraryTop, PlayWindow::AnyTurn), true, &[])],
        ),
        (
            "Enchantment",
            "Once each turn, you may cast a creature spell with power 2 or less from the top of your library.",
            &[(once(PlayZone::LibraryTop, PlayWindow::AnyTurn), true, &[])],
        ),
    ];
    for (type_line, text, expected) in cases {
        let (path, result) = card(type_line, text);
        assert_eq!(path, CompilePath::Node, "{text}: {result:?}");
        let compiled = result.unwrap();
        let expected = expected
            .iter()
            .map(|(permission, filtered, words)| {
                (
                    *permission,
                    *filtered,
                    words
                        .iter()
                        .map(|word| (*word).to_owned())
                        .collect::<Vec<String>>(),
                )
            })
            .collect::<Vec<_>>();
        assert_eq!(permissions(&compiled), expected, "{text}");
        // The program survives the catalog checks and the artifact codec.
        let rules = crate::default_ruleset().unwrap();
        let bytes = crate::artifact::encode_structured_fixture_artifact(vec![compiled], &rules)
            .unwrap_or_else(|error| panic!("{text}: {error:?}"));
        let pack = crate::load_cardpack(&bytes).unwrap_or_else(|error| panic!("{text}: {error:?}"));
        let rendered = crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
            .render_card(pack.catalog.cards[0].id);
        assert_eq!(rendered.plain_text(&pack.catalog).expect("text"), text);
    }
}

#[test]
fn the_entry_counter_of_a_permitted_spell_is_a_term() {
    let text = "Once during each of your turns, you may cast an artifact creature spell from your graveyard. If you cast a spell this way, that artifact creature enters with a finality counter on it. (If a creature with a finality counter on it would die, exile it instead.)";
    let (_, result) = card("Artifact Creature \u{2014} Borg", text);
    let compiled = result.unwrap_or_else(|error| panic!("{text}: {error}"));
    let mut expected = once(PlayZone::Graveyard, PlayWindow::OwnTurn);
    expected.terms.entry = EntryTerm::Finality;
    assert_eq!(permissions(&compiled), [(expected, true, Vec::new())]);
}

#[test]
fn a_guarded_permission_keeps_its_condition() {
    let text = "During your turn, you may play cards from your graveyard.";
    let (path, result) = card("Creature — Spirit", text);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let compiled = result.unwrap();
    assert_eq!(
        permissions(&compiled),
        vec![(
            graveyard(PlayActions::LandsAndSpells),
            false,
            Vec::<String>::new()
        )]
    );
}

/// Rule 607.2a: the cards of the source's exile record, whoever owns them.
#[test]
fn a_permission_for_recorded_cards_names_the_record() {
    let text = "You may cast spells from among cards exiled with this enchantment.";
    let (path, result) = card("Enchantment", text);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let expected = PlayPermission {
        cards: PlayPermissionCards::ExiledWith(vizier_rules::RecordOwner::Any),
        actions: PlayActions::Spells,
        ..own(PlayZone::Exile)
    };
    assert_eq!(
        permissions(&result.unwrap()),
        [(expected, false, Vec::<String>::new())]
    );
    // A card that the replacement of this object exiles is exiled with it.
    let text = "If a card would be put into an opponent's graveyard from anywhere, exile it instead.\nYou may cast spells from among cards exiled with this enchantment.";
    let (path, result) = card("Enchantment", text);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let compiled = result.unwrap();
    assert_eq!(compiled.abilities.len(), 2);
    assert_eq!(
        permissions(&compiled),
        [(expected, false, Vec::<String>::new())]
    );
}

/// Rule 118.9: the permission states the mana that its cast pays instead.
#[test]
fn a_permission_states_the_mana_that_replaces_the_mana_cost() {
    let text = "You may cast this card from your graveyard by paying {W} rather than paying its \
                mana cost.";
    let compiled = card("Enchantment", text).1.unwrap();
    assert_eq!(
        permissions(&compiled),
        [(own(PlayZone::Graveyard), false, Vec::new())]
    );
    assert!(
        compiled.abilities[0]
            .program
            .operations
            .iter()
            .any(|operation| matches!(
                operation,
                vizier_rules::Operation::EmitRestriction {
                    kind: vizier_rules::RestrictionKind::SpellCostOffer,
                    ..
                }
            ))
    );
}

#[test]
fn other_terms_of_a_permission_are_refused() {
    for text in [
        // A second use limit would have to count the land play.
        "Once during each of your turns, you may play a land from your graveyard.",
        "You may cast creature spells from your graveyard by paying 1 life in addition to paying their other costs.",
        "You may cast spells that have a cycling ability from your graveyard.",
        "During each of your turns, you may play a land and cast a permanent spell of each permanent type from your graveyard.",
        "You may play lands and cast spells from your opponents' graveyards.",
    ] {
        let (path, result) = card("Enchantment", text);
        assert!(result.is_err(), "{text}: {path:?}");
    }
}
