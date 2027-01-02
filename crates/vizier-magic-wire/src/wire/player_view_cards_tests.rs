//! A client can decode its view from only the cards that the view names.
use std::collections::BTreeSet;

use super::*;
use crate::wire::recipient_test_games::{decklists, game, step};
use vizier_content_magic::CardDefId;
use vizier_content_magic::content_parts::{RowOwners, row_owners, supported_playtest_pack};
use vizier_protocol::view_cards;

fn cut(whole: &CardPack, cards: &BTreeSet<CardDefId>) -> CardPack {
    let oracles: Vec<&str> = cards
        .iter()
        .map(|&card| whole.get(card).expect("card").oracle_id.as_str())
        .collect();
    CardPack::load(&supported_playtest_pack(), Some(&oracles)).expect("cut pack")
}

/// The cards of a view, with the cards of its faces and abilities.
fn named(whole: &CardPack, owners: &RowOwners, bytes: &[u8]) -> BTreeSet<CardDefId> {
    let found = view_cards(bytes).expect("encoded view");
    let owned = |rows: &[Option<CardDefId>], ids: &BTreeSet<u32>| -> Vec<CardDefId> {
        ids.iter()
            .filter_map(|&id| *rows.get(id as usize)?)
            .collect()
    };
    found
        .cards
        .iter()
        .map(|&id| CardDefId::from_index(id))
        .filter(|&card| whole.get(card).is_some())
        .chain(owned(&owners.faces, &found.faces))
        .chain(owned(&owners.abilities, &found.abilities))
        .collect()
}

#[test]
fn a_view_decodes_from_only_the_cards_that_it_names() {
    let release = crate::wire::recipient_test_games::pack();
    let declared: BTreeSet<CardDefId> = decklists(&release).into_values().flatten().collect();
    let host = cut(&release, &declared);
    let owners = row_owners(host.catalog()).expect("owners");
    let mut engine = game(&host, 1);
    let mut state = 7920;
    let mut loaded = [BTreeSet::new(), BTreeSet::new()];
    let mut packs = [None, None];
    let mut missing = 0;
    for index in 0..160_u64 {
        if engine.project(PlayerId(1)).terminal.is_some() {
            break;
        }
        for (seat, player) in [PlayerId(1), PlayerId(2)].into_iter().enumerate() {
            let Ok(view) = try_view_for(&engine, player) else {
                continue;
            };
            let bytes = encode_player_view(&view).expect("encode");
            let named = named(&host, &owners, &bytes);
            missing += usize::from(named != declared);
            if !named.is_subset(&loaded[seat]) {
                loaded[seat].extend(&named);
                packs[seat] = Some(cut(&release, &loaded[seat]));
            }
            let pack = packs[seat].as_ref().expect("loaded cards");
            assert_eq!(
                decode_player_view(&bytes, pack).expect("decode"),
                view,
                "step {index} of {player:?} with {loaded:?}"
            );
        }
        if !step(&mut engine, &mut state, 1_000 + index) {
            break;
        }
    }
    assert!(missing > 100, "the views must hide cards of the match");
}
