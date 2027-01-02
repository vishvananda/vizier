use magic_table_proto::DeckCardEntry;

use super::*;
use crate::heuristic::HeuristicBot;

fn burn(pack: &CardPack) -> DeckSpec {
    let entry = |name: &str, count| {
        let id = pack.id_for_name(name).expect("card");
        DeckCardEntry {
            card: crate::cards::card_ref(pack, id),
            count,
        }
    };
    DeckSpec {
        main: vec![entry("Mountain", 24), entry("Lightning Bolt", 36)],
        ..DeckSpec::default()
    }
}

#[test]
fn a_long_game_keeps_a_short_journal() {
    let pack = CardPack::supported_playtest().expect("playtest pack");
    let deck = burn(&pack);
    let host = VizierTableHost::with_pack(pack);
    let engine = host.deal(5, &[deck.clone(), deck], 20).expect("engine");
    let session = TableSession::new("game", &engine, TableOptions::default()).expect("session");
    let mut game = Game { engine, session };
    let mut bots = [HeuristicBot::new(1), HeuristicBot::new(2)];
    let mut reply = game.observe();
    for _ in 0..1_000 {
        let HostToRunnerMessage::StepResult {
            prompts,
            seat_views,
            finished,
            ..
        } = &reply
        else {
            panic!("{reply:?}");
        };
        if *finished {
            break;
        }
        let prompt = &prompts[0];
        let seat = prompt.controller_seat;
        let view = &seat_views[&seat];
        let bot = &mut bots[usize::from(seat.0)];
        let answer = bot.choose(seat, Some(&view.observation), &view.events, prompt);
        reply = game.answer(seat, &answer);
        assert!(game.engine.batches().len() < 2 * KEPT_BATCHES);
    }
    assert!(game.session.finished());
    let all = game.engine.state().revision.0;
    assert!(all > 2 * KEPT_BATCHES as u64, "only {all} revisions");
}
