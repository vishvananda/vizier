//! A permission for the cards of an exile record (rules 607.2a and 601.3).
//! The record holders are found once for each state, so a read of every
//! exiled card stays linear in the cards.
use super::*;
use crate::game::exile_record::entries;
use crate::game::test_support::{engine_with_card_source_and_opening, move_batch_to_zone};
use crate::game::{MagicCommandMeta, MagicOutcome};
use crate::state::{
    DamageState, MagicEventKind, PermanentState, RuleTag, RulesSource, StackChoices,
};
use vizier_core::{ActorId, CheckedI64, ClientCommandId, MatchId, ObjectId, PlayerId};

const KEEPER: &str = "00000000-0000-4000-8000-00000000d301";
const BEAST: &str = "00000000-0000-4000-8000-00000000d302";
const CARDS: &str = r#"{"oracle_id":"00000000-0000-4000-8000-00000000d301","name":"Generic Keeper","layout":"normal","mana_cost":"{2}","type_line":"Creature — Human","oracle_text":"{T}: Exile the top card of your library.\nYou may cast spells from among cards exiled with this creature.","keywords":[],"power":"1","toughness":"1"}
{"oracle_id":"00000000-0000-4000-8000-00000000d302","name":"Generic Beast","layout":"normal","mana_cost":"{G}","type_line":"Creature — Beast","oracle_text":"","keywords":[],"power":"1","toughness":"1"}"#;

/// The characteristic lookups of one permission read for each of `count`
/// cards on the record of one permanent.
fn read_lookups(count: usize) -> usize {
    let mut deck = vec![BEAST; count];
    deck.push(KEEPER);
    let mut engine = engine_with_card_source_and_opening(
        MatchId(*b"record-scale-001"),
        CARDS,
        &deck,
        &[BEAST; 8],
        0,
    );
    let player = PlayerId(1);
    let library = engine.location(ZoneKind::Library, Some(player));
    let has_ability = |card: &ObjectId| {
        engine
            .current_characteristics_shared(*card)
            .is_ok_and(|current| !current.abilities.is_empty())
    };
    let (keeper, beasts): (Vec<ObjectId>, Vec<ObjectId>) = engine
        .objects_in(library)
        .to_vec()
        .into_iter()
        .partition(has_ability);
    assert_eq!((keeper.len(), beasts.len()), (1, count));
    let timestamp = engine.state.next_timestamp;
    move_batch_to_zone(
        &mut engine,
        &keeper,
        ZoneKind::Battlefield,
        None,
        ObjectRole::Permanent(PermanentState {
            base_controller: player,
            controlled_since: timestamp,
            tapped: false,
            tap_state_epoch: timestamp,
            phased_out: false,
            damage: DamageState {
                marked: CheckedI64::ZERO,
                deathtouch_sources: Vec::new(),
                last_marked_at: None,
            },
            battlefield_timestamp: timestamp,
            last_declared_attacker_turn: None,
        }),
        1,
    );
    move_batch_to_zone(
        &mut engine,
        &beasts,
        ZoneKind::Exile,
        None,
        ObjectRole::ZoneCard,
        2,
    );
    let holder = engine.objects_in(engine.location(ZoneKind::Battlefield, None))[0];
    let exiled = engine
        .objects_in(engine.location(ZoneKind::Exile, None))
        .to_vec();
    let record = entries(&engine.state, holder, &exiled).expect("record entries");
    commit(&mut engine, record);

    crate::state::profile::begin_transition_counts();
    for card in &exiled {
        let face = announced_face(&engine, *card, false).expect("face");
        let grants = cast_grants(&engine, player, *card, face, &StackChoices::default());
        assert!(grants.unlimited);
    }
    crate::state::profile::finish_transition_counts().memo_lookup_calls
}

fn commit(engine: &mut MagicEngine, mutation: MagicEventKind) {
    let outcome = engine.commit(
        MagicCommandMeta {
            match_id: engine.match_id(),
            command_id: ClientCommandId(3),
            actor: ActorId(1),
            player: PlayerId(1),
            base_revision: engine.state.revision,
            origin: crate::CommandOrigin::System,
        },
        RulesSource::Rule(RuleTag(999)),
        vec![mutation],
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
}

#[test]
fn a_thousand_recorded_cards_keep_the_permission_reads_linear() {
    let small = read_lookups(100);
    let large = read_lookups(1_000);
    // Ten times the cards. Quadratic work would be a hundred times.
    assert!(large <= 25 * small.max(1), "{small} -> {large}");
}
