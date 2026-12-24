use super::*;
use crate::game::test_support::{FOREST, engine_with_decks, move_batch_to_zone, move_to_zone};
use crate::game::{MagicCommandMeta, MagicOutcome};
use crate::state::{DamageState, PermanentState, RuleTag, exile_record};
use vizier_core::CheckedI64;
use vizier_core::{ActorId, ClientCommandId, MatchId, PlayerId};

fn commit(engine: &mut crate::game::MagicEngine, command: u64, mutation: MagicEventKind) {
    let outcome = engine.commit(
        MagicCommandMeta {
            match_id: engine.match_id(),
            command_id: ClientCommandId(command),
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

/// A read yields the cards of one record, whatever else is in exile, and the
/// entry of a card ends as that card leaves exile (rules 400.7 and 607.2a).
#[test]
fn a_record_names_its_cards_among_a_thousand_others() {
    let deck = [FOREST; 510];
    let mut engine = engine_with_decks(MatchId(*b"exile-record0001"), &deck, &deck);
    let library = |engine: &crate::game::MagicEngine, player| {
        engine
            .objects_in(engine.location(ZoneKind::Library, Some(PlayerId(player))))
            .to_vec()
    };
    let holder = library(&engine, 1)[0];
    let timestamp = engine.state.next_timestamp;
    move_to_zone(
        &mut engine,
        holder,
        ZoneKind::Battlefield,
        None,
        ObjectRole::Permanent(PermanentState {
            base_controller: PlayerId(1),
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
    let holder = engine.objects_in(engine.location(ZoneKind::Battlefield, None))[0];
    for (command, player) in [(2, 1), (3, 2)] {
        let cards = library(&engine, player);
        move_batch_to_zone(
            &mut engine,
            &cards,
            ZoneKind::Exile,
            None,
            ObjectRole::ZoneCard,
            command,
        );
    }
    let exiled = engine
        .objects_in(engine.location(ZoneKind::Exile, None))
        .to_vec();
    assert!(exiled.len() > 1_000);
    let linked = [exiled[3], exiled[900]];
    let record = entries(&engine.state, holder, &linked).expect("record entries");
    commit(&mut engine, 4, record);

    let source = ObjectReference::Live(holder);
    let mut expected = linked.to_vec();
    expected.sort_unstable();
    assert_eq!(exile_record::cards(&engine.state, &source), expected);

    move_to_zone(
        &mut engine,
        linked[0],
        ZoneKind::Graveyard,
        Some(PlayerId(1)),
        ObjectRole::ZoneCard,
        5,
    );
    assert_eq!(exile_record::cards(&engine.state, &source), vec![linked[1]]);
    let host = engine.state.objects().get(holder).expect("holder");
    assert_eq!(
        host.designations
            .iter()
            .filter(|entry| entry.kind == exile_record::EXILED_WITH_DESIGNATION)
            .count(),
        1
    );
}
