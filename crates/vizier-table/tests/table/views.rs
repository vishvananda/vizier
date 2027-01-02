//! What a viewer is told, and what it must not learn.

use std::collections::{BTreeMap, BTreeSet};

use magic_table_proto::messages::ViewerProjectionBundle;
use magic_table_proto::{
    ActionCode, AnswerSpec, CardRef, DecisionAnswer, DecisionPrompt, DecisionPurpose,
    MoveReasonTag, ObjHandle, PhaseKind, PromptSpec, RedactedEvent, SeatId, StackItemView,
    TargetRef, ZoneKind,
};
use vizier_magic::CardPack;
use vizier_table::session::TableOptions;

use crate::support::{
    BLUE_BLACK, BURN, Deck, RED_GREEN, SACRIFICE, Table, WHITE_RED, engine, match_pack, pack,
};

const PUBLIC: TableOptions = TableOptions { public_view: true };
const ME: SeatId = SeatId(0);
const OTHER: SeatId = SeatId(1);

/// The option with one of these actions, or the last one.
fn take(prompt: &DecisionPrompt, wanted: &[ActionCode]) -> DecisionAnswer {
    let PromptSpec::SelectAction { options } = &prompt.spec else {
        panic!("not a list of options: {prompt:?}");
    };
    let option = options
        .iter()
        .find(|option| {
            option
                .semantic
                .action
                .is_some_and(|action| wanted.contains(&action))
        })
        .or_else(|| options.last())
        .expect("option");
    DecisionAnswer::Submit {
        interaction_id: prompt.interaction_id.clone(),
        payload: AnswerSpec::Choose {
            choice_id: option.choice_id.clone(),
        },
    }
}

/// Everything that the first seat and the public get to see of a game in
/// which the other seat has the deck of `seed`, takes a mulligan and then
/// only passes.
fn views_beside(seed: u64) -> Vec<(ViewerProjectionBundle, ViewerProjectionBundle, bool)> {
    let own = engine(pack(), &[WHITE_RED, RED_GREEN], 100);
    let engine = engine_with_other_library(seed);
    assert_eq!(own.match_id(), engine.match_id());
    let mut table = Table::new(engine, 100, PUBLIC);
    let mut views = Vec::new();
    let mut mulligans = 0;
    loop {
        let public = table.step.public_view.as_deref().expect("public view");
        let own = &table.step.seat_views[&ME];
        let silent = table.step.silent_seats.contains(&ME);
        views.push((own.clone(), public.clone(), silent));
        // The other seat has to discard at the end of its first turn.
        if own.observation.turn == 2 && own.observation.phase == PhaseKind::Ending {
            return views;
        }
        let prompt = table.prompt().clone();
        let (seat, mut answer) = table.ask();
        if seat == OTHER {
            let is_list = matches!(prompt.spec, PromptSpec::SelectAction { .. });
            if prompt.purpose == DecisionPurpose::MulliganKeepOrToss {
                mulligans += 1;
                let code = if mulligans == 1 {
                    ActionCode::Decline
                } else {
                    ActionCode::Accept
                };
                answer = take(&prompt, &[code]);
            } else if is_list {
                answer = take(&prompt, &[ActionCode::PassPriority, ActionCode::Decline]);
            }
        }
        assert!(table.submit(seat, &answer), "{:?}", table.rejections);
        table.observe();
    }
}

fn engine_with_other_library(seed: u64) -> vizier_magic::MagicEngine {
    crate::support::engine_with_seeds(pack(), &[WHITE_RED, RED_GREEN], 100, &[100, seed])
}

#[test]
fn the_other_hand_and_library_change_nothing_that_a_seat_sees() {
    let first = views_beside(1);
    assert!(first.len() > 20, "{} steps", first.len());
    for seed in 2..8 {
        let other = views_beside(seed);
        assert_eq!(other.len(), first.len());
        for (at, (one, two)) in first.iter().zip(&other).enumerate() {
            assert_eq!(one, two, "step {at} with library {seed}");
        }
    }
}

/// Checks each view of whole games for cards that its viewer cannot know.
#[test]
fn no_view_names_a_card_that_its_viewer_cannot_see() {
    for (decks, seed) in [([WHITE_RED, BLUE_BLACK].as_slice(), 101), (&[BURN; 4], 102)] {
        let mut table = Table::new(engine(pack(), decks, seed), seed, PUBLIC);
        while !table.step.finished {
            table.advance();
            assert!(table.step.prompts.len() <= 1);
            let seats = table.step.seat_views.values();
            for view in seats.chain(table.step.public_view.as_deref()) {
                check_view(view);
            }
        }
    }
}

fn check_view(view: &ViewerProjectionBundle) {
    let viewer = view.observation.viewer;
    assert_eq!(view.cursor.viewer, viewer);
    for player in &view.observation.players {
        assert_eq!(player.hand.is_some(), viewer == Some(player.seat));
        assert!(player.known_library.is_empty());
    }
    for event in &view.events {
        let RedactedEvent::ZoneMove {
            owner,
            from,
            to,
            from_handle,
            to_handle,
            card,
            ..
        } = event
        else {
            continue;
        };
        let sees = |zone| match zone {
            ZoneKind::Library | ZoneKind::Sideboard => false,
            ZoneKind::Hand => viewer == Some(*owner),
            ZoneKind::Battlefield
            | ZoneKind::Stack
            | ZoneKind::Graveyard
            | ZoneKind::Exile
            | ZoneKind::Command => true,
        };
        assert_eq!(from_handle.is_some(), sees(from.zone), "{event:?}");
        assert_eq!(to_handle.is_some(), sees(to.zone), "{event:?}");
        assert!(
            card.is_none() || sees(from.zone) || sees(to.zone),
            "{event:?}"
        );
    }
}

#[test]
fn every_viewer_sees_the_opening_as_pregame() {
    let mut table = Table::new(engine(pack(), &[WHITE_RED, RED_GREEN], 103), 103, PUBLIC);
    while table.prompt().purpose != DecisionPurpose::Priority {
        let seats = table.step.seat_views.values();
        for view in seats.chain(table.step.public_view.as_deref()) {
            assert_eq!(view.observation.phase, PhaseKind::Pregame);
            assert_eq!(view.observation.turn, 0);
        }
        table.advance();
    }
}

type HandCard = (ObjHandle, Option<CardRef>);

fn hand(table: &Table) -> Vec<HandCard> {
    let own = &table.step.seat_views[&ME].observation.players[0];
    let hand = own.hand.iter().flatten();
    hand.map(|card| (card.handle, card.card.clone())).collect()
}

#[test]
fn a_card_in_hand_keeps_its_handle_until_it_leaves() {
    let mut shuffles = 0;
    for seed in [104] {
        let engine = engine(pack(), &[RED_GREEN, WHITE_RED], seed);
        let mut table = Table::new(engine, seed, PUBLIC);
        while !table.step.finished {
            let before = hand(&table);
            table.advance();
            let mut left = BTreeSet::new();
            let mut came = BTreeSet::new();
            for event in &table.step.seat_views[&ME].events {
                match event {
                    RedactedEvent::ZoneMove {
                        from_handle,
                        to_handle,
                        from,
                        to,
                        ..
                    } => {
                        left.extend(from_handle.filter(|_| from.zone == ZoneKind::Hand));
                        came.extend(to_handle.filter(|_| to.zone == ZoneKind::Hand));
                    }
                    RedactedEvent::LibraryShuffled { owner } if *owner == ME => shuffles += 1,
                    _ => {}
                }
            }
            let after = hand(&table);
            for card in &before {
                assert!(after.contains(card) || left.contains(&card.0), "{card:?}");
            }
            for card in &after {
                assert!(before.contains(card) || came.contains(&card.0), "{card:?}");
            }
        }
    }
    assert!(shuffles > 0, "no shuffle in this game");
}

#[test]
fn an_attacker_is_offered_once_with_all_that_it_can_attack() {
    let decks = [RED_GREEN, WHITE_RED, BLUE_BLACK, WHITE_RED];
    let mut table = Table::new(engine(pack(), &decks, 105), 105, PUBLIC);
    let mut declarations = 0;
    while !table.step.finished && declarations < 12 {
        if let PromptSpec::DeclareAttackers { attackers, .. } = &table.prompt().spec {
            declarations += 1;
            let named: BTreeSet<_> = attackers.iter().map(|spec| spec.attacker).collect();
            assert_eq!(named.len(), attackers.len());
            let view = &table.step.seat_views[&table.prompt().controller_seat];
            let alive = view
                .observation
                .players
                .iter()
                .filter(|player| player.status == magic_table_proto::PlayerStatus::Active)
                .count();
            for spec in attackers {
                assert_eq!(spec.targets.len(), alive - 1, "{spec:?}");
            }
        }
        table.advance();
    }
    assert!(declarations > 0);
    assert_eq!(table.rejections, []);
}

/// The pack of one match has no more than its cards, and the game is the same.
#[test]
fn a_pack_of_one_match_gives_the_same_game() {
    let decks = [WHITE_RED, BLUE_BLACK];
    let play = |pack: &CardPack| {
        let mut table = Table::new(engine(pack, &decks, 106), 106, PUBLIC);
        let mut steps = vec![table.step.clone()];
        while !table.step.finished {
            table.advance();
            steps.push(table.step.clone());
        }
        steps
    };
    let small = match_pack(&decks);
    assert!(small.id_for_name("Grizzly Bears").is_none());
    let (small, whole) = (play(&small), play(pack()));
    assert_eq!(small.len(), whole.len());
    for (at, (one, two)) in small.iter().zip(&whole).enumerate() {
        assert_eq!(one, two, "step {at}");
    }
}

#[test]
fn draws_of_the_other_seat_have_no_card() {
    let mut table = Table::new(engine(pack(), &[WHITE_RED, BLUE_BLACK], 107), 107, PUBLIC);
    let mut draws = 0;
    for _ in 0..200 {
        for event in &table.step.seat_views[&ME].events {
            if let RedactedEvent::ZoneMove {
                owner,
                reason: MoveReasonTag::Draw,
                card,
                ..
            } = event
            {
                assert_eq!(card.is_some(), *owner == ME);
                draws += 1;
            }
        }
        table.advance();
    }
    assert!(draws > 4);
}

/// A spell has left the stack when its damage is told, and a creature that
/// died of it the battlefield. Both keep the handles they had there.
#[test]
fn damage_names_the_spell_and_the_creature_that_are_gone() {
    let mut table = Table::new(engine(pack(), &[BURN, RED_GREEN], 108), 108, PUBLIC);
    let (mut to_players, mut to_creatures) = (0, 0);
    while !table.step.finished {
        table.advance();
        let seats = table.step.seat_views.values();
        for view in seats.chain(table.step.public_view.as_deref()) {
            for event in &view.events {
                let RedactedEvent::DamageDealt {
                    source_handle,
                    target,
                    is_combat: false,
                    ..
                } = event
                else {
                    continue;
                };
                // The same delivery moves both of them on.
                let left = |handle: ObjHandle, place: ZoneKind| {
                    view.events.iter().any(|event| {
                        matches!(event, RedactedEvent::ZoneMove { from, from_handle, .. }
                            if *from_handle == Some(handle) && from.zone == place)
                    })
                };
                assert!(left(*source_handle, ZoneKind::Stack), "{event:?}");
                match *target {
                    TargetRef::Player { .. } => to_players += 1,
                    TargetRef::Object { handle } => {
                        to_creatures += u32::from(left(handle, ZoneKind::Battlefield));
                    }
                }
            }
        }
    }
    assert!(to_players > 0 && to_players % 3 == 0, "{to_players}");
    assert!(to_creatures > 0 && to_creatures % 3 == 0, "{to_creatures}");
}

/// A Butcher Ghoul that is sacrificed comes back with a counter.
#[test]
fn a_counter_has_the_name_that_the_rules_give_it() {
    const GHOULS: Deck = &[(28, "Swamp"), (20, "Butcher Ghoul"), (12, "Innocent Blood")];
    let mut table = Table::new(engine(pack(), &[GHOULS, GHOULS], 7), 7, PUBLIC);
    let mut viewers = BTreeSet::new();
    while viewers.len() < 3 {
        assert!(table.answers.len() < 500, "only {viewers:?} saw a counter");
        table.advance();
        let seats = table.step.seat_views.values();
        for view in seats.chain(table.step.public_view.as_deref()) {
            let view = &view.observation;
            let permanents = view.players.iter().flat_map(|player| &player.battlefield);
            for permanent in permanents.filter(|permanent| !permanent.counters.is_empty()) {
                let counters: Vec<_> = permanent.counters.iter().collect();
                assert_eq!(counters, [(&"+1/+1".to_owned(), &1)]);
                assert_eq!(permanent.derived.power, Some(2));
                viewers.insert(view.viewer);
            }
        }
    }
}

/// The death of a creature and the sacrifice of an artifact leave abilities on
/// the stack whose sources are gone.
#[test]
fn an_ability_keeps_the_handle_of_its_departed_source() {
    let engine = engine(pack(), &[BLUE_BLACK, SACRIFICE], 3);
    let mut table = Table::new(engine, 3, PUBLIC);
    let mut on_battlefield = BTreeMap::<Option<SeatId>, BTreeSet<ObjHandle>>::new();
    let mut names = BTreeSet::new();
    while !table.step.finished {
        assert!(table.answers.len() < 2_500, "the game has no end");
        let views = table.step.seat_views.values();
        for view in views.chain(table.step.public_view.as_deref()) {
            let view = &view.observation;
            let known = on_battlefield.entry(view.viewer).or_default();
            for gone in &view.lki_objects {
                let uses = |item: &StackItemView| item.source_handle == Some(gone.handle);
                assert!(view.stack.iter().any(uses), "{gone:?}");
                if gone.last_zone == ZoneKind::Battlefield {
                    assert!(known.contains(&gone.handle), "a new handle: {gone:?}");
                    let card = gone.card.as_ref().expect("its card");
                    names.insert(card.full_name.clone());
                    assert!(!gone.derived.types.is_empty());
                }
            }
            let permanents = view.players.iter().flat_map(|player| &player.battlefield);
            known.extend(permanents.map(|permanent| permanent.handle));
        }
        table.advance();
    }
    assert!(names.contains("Butcher Ghoul"), "{names:?}");
    assert!(names.contains("Nihil Spellbomb"), "{names:?}");
}

#[test]
fn a_card_has_the_oracle_id_of_its_pack() {
    let bears = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
    let deck: Deck = &[(20, "Forest"), (40, "Grizzly Bears")];
    let mut table = Table::new(engine(pack(), &[deck; 2], 109), 109, PUBLIC);
    let mut seen = 0;
    for _ in 0..20 {
        for (_, card) in hand(&table) {
            let card = card.expect("an own card");
            if card.full_name == "Grizzly Bears" {
                assert_eq!(card.oracle_id.as_deref(), Some(bears));
                seen += 1;
            }
        }
        table.advance();
    }
    assert!(seen > 0);
}
