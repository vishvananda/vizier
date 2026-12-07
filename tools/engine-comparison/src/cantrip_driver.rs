use crate::scenario::Scenario;
use cantrip_engine::{Answer, Game, PlayerId};
use cantrip_script::GameScript;

pub type Command = (u32, PlayerId, Answer);
pub struct Transcript {
    pub initial: Game,
    pub commands: Vec<Command>,
    pub final_game: Game,
}

pub fn prepare(scenario: &Scenario) -> Transcript {
    let text = scenario.cantrip_script();
    let script = GameScript::parse(&text, &scenario.name).unwrap();
    let result = cantrip_script::run(&script).unwrap_or_else(|e| panic!("{e}"));
    let game = result.game;
    assert!(game.state.is_over());
    assert_eq!(
        game.state.outcome,
        cantrip_engine::Outcome::Won(PlayerId(0))
    );
    let mut commands: Vec<_> = game
        .tree
        .path(game.at)
        .into_iter()
        .filter_map(|node| game.tree.answer(node).cloned())
        .collect();
    // Request IDs intentionally never rewind. Deal afresh so a typed transcript
    // retains the original request IDs, rather than resetting that engine invariant.
    let mut initial =
        cantrip_engine::deal(&[scenario.deck(0), scenario.deck(1)], 1, false, None).unwrap();
    // Vizier's fixture starts at the first main phase. Execute Cantrip's
    // opening upkeep/draw prefix outside measurement to align that boundary.
    let mut prefix = 0;
    while initial.state.turn.step() != cantrip_engine::Step::PrecombatMain {
        let command = &commands[prefix];
        assert!(matches!(command.2, Answer::Pass));
        submit(&mut initial, command);
        prefix += 1;
    }
    commands.drain(..prefix);
    Transcript {
        initial,
        commands,
        final_game: game,
    }
}

pub fn submit(game: &mut Game, command: &Command) {
    game.answer(command.0, command.1, command.2.clone())
        .unwrap();
}
