//! Shared setup for the legend-rule checkpoint, replay and version tests.
//!
//! The fixture pack holds the published Legends identities and Clone. Test
//! mana costs are empty so the scenarios spend their commands on rule 704.5j
//! rather than on lands.

use vizier_core::{ActorId, ClientCommandId, MatchId, ObjectId, PlayerId};

use crate::state::ZoneKind;
use crate::{
    CardPack, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome,
    PendingObjectChoiceDecision,
};

pub(crate) const BARKTOOTH: &str = "4a221518-c850-4e8a-a697-765c0a0e76e7";
pub(crate) const KASIMIR: &str = "64b1a2a2-d3ff-41c6-8d92-987ef29bb776";
pub(crate) const CLONE: &str = "42226b87-0746-4ebf-9fd0-108d508462af";

const CARDS: &str = concat!(
    r#"{"oracle_id":"4a221518-c850-4e8a-a697-765c0a0e76e7","name":"Barktooth Warbeard","layout":"normal","mana_cost":"{0}","type_line":"Legendary Creature — Human Warrior","oracle_text":"","power":"6","toughness":"5"}"#,
    "\n",
    r#"{"oracle_id":"64b1a2a2-d3ff-41c6-8d92-987ef29bb776","name":"Kasimir the Lone Wolf","layout":"normal","mana_cost":"{0}","type_line":"Legendary Creature — Human Warrior","oracle_text":"","power":"5","toughness":"3"}"#,
    "\n",
    r#"{"oracle_id":"42226b87-0746-4ebf-9fd0-108d508462af","name":"Clone","layout":"normal","mana_cost":"{0}","type_line":"Creature — Shapeshifter","oracle_text":"You may have this creature enter as a copy of any creature on the battlefield.","power":"0","toughness":"0"}"#,
);

pub(crate) fn fixture_pack() -> CardPack {
    CardPack::from_json_lines(CARDS).expect("legend rule pack")
}

/// A two-player game whose decks are bottom-to-top; every card starts in hand.
pub(crate) fn engine(first: &[&str], second: &[&str], seed: u8) -> MagicEngine {
    let pack = fixture_pack();
    let deck = |oracles: &[&str]| {
        oracles
            .iter()
            .map(|oracle| pack.id_for_oracle(oracle).expect("card definition"))
            .collect::<Vec<_>>()
    };
    let hand = first.len().max(second.len());
    MagicEngine::new_with_opening_hands(
        MatchId(*b"legend-wire-0001"),
        [seed; 32],
        pack.clone(),
        [(PlayerId(1), deck(first)), (PlayerId(2), deck(second))],
        hand,
    )
    .expect("engine")
}

pub(crate) fn meta(engine: &MagicEngine, player: PlayerId, command: u64) -> MagicCommandMeta {
    MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: ClientCommandId(command),
        actor: ActorId(100 + u64::from(player.0)),
        player,
        base_revision: engine.state().revision(),
        origin: crate::CommandOrigin::Player,
    }
}

/// Builds the meta that answers the live decision under its opening command.
pub(crate) fn decision_meta(engine: &MagicEngine, player: PlayerId) -> MagicCommandMeta {
    let command_id = engine
        .pending_command_id()
        .expect("a suspended command owns the pending decision");
    MagicCommandMeta {
        match_id: engine.match_id(),
        command_id,
        actor: ActorId(100 + u64::from(player.0)),
        player,
        base_revision: engine.state().revision(),
        origin: crate::CommandOrigin::Player,
    }
}

pub(crate) fn commit(
    engine: &mut MagicEngine,
    player: PlayerId,
    command: &mut u64,
    action: MagicCommand,
) {
    let debug = format!("{action:?}");
    let outcome = engine.submit(meta(engine, player, *command), action);
    assert!(
        matches!(outcome, MagicOutcome::Committed(_)),
        "command {command} {debug}: {outcome:?}"
    );
    *command += 1;
}

pub(crate) fn objects_in(
    engine: &MagicEngine,
    pack: &CardPack,
    zone: ZoneKind,
    oracle: &str,
) -> Vec<ObjectId> {
    let definition = pack.id_for_oracle(oracle).expect("definition");
    engine
        .state()
        .objects()
        .iter()
        .filter_map(|(id, value)| {
            let object_definition = value
                .representation
                .card_like()
                .and_then(crate::state::CardLikeRepresentation::card_definition)?;
            let region = engine
                .state()
                .root_instance()
                .regions
                .get(value.location.region)?;
            (object_definition == definition && region.kind == zone).then_some(id)
        })
        .collect()
}

fn hand_object(engine: &MagicEngine, pack: &CardPack, player: PlayerId, oracle: &str) -> ObjectId {
    let definition = pack.id_for_oracle(oracle).expect("definition");
    engine
        .state()
        .objects()
        .iter()
        .find_map(|(id, value)| {
            let object_definition = value
                .representation
                .card_like()
                .and_then(crate::state::CardLikeRepresentation::card_definition)?;
            let region = engine
                .state()
                .root_instance()
                .regions
                .get(value.location.region)?;
            (object_definition == definition
                && region.kind == ZoneKind::Hand
                && region.scope == crate::state::RegionScope::Player(player))
            .then_some(id)
        })
        .expect("card in hand")
}

/// Casts one free permanent spell and lets it resolve.
pub(crate) fn resolve(
    engine: &mut MagicEngine,
    pack: &CardPack,
    player: PlayerId,
    command: &mut u64,
    oracle: &str,
) -> MagicOutcome {
    let object = hand_object(engine, pack, player, oracle);
    commit(engine, player, command, MagicCommand::CastSpell { object });
    let other = PlayerId(3 - player.0);
    commit(engine, player, command, MagicCommand::PassPriority);
    let outcome = engine.submit(meta(engine, other, *command), MagicCommand::PassPriority);
    *command += 1;
    outcome
}

/// A scenario paused on a live legend-rule survivor choice.
pub(crate) struct LegendScenario {
    pub engine: MagicEngine,
    pub pack: CardPack,
    pub pending: PendingObjectChoiceDecision,
    pub next_command: u64,
}

/// Plays two identical legendary permanents and stops on the pending choice.
pub(crate) fn duplicate_legend_choice(seed: u8) -> LegendScenario {
    let pack = fixture_pack();
    let mut engine = engine(
        &[BARKTOOTH, BARKTOOTH, KASIMIR, CLONE],
        &[CLONE, CLONE, CLONE, CLONE],
        seed,
    );
    let mut command = 1;
    resolve(&mut engine, &pack, PlayerId(1), &mut command, BARKTOOTH);
    let outcome = resolve(&mut engine, &pack, PlayerId(1), &mut command, BARKTOOTH);
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    let pending = engine
        .pending_object_choice_decision()
        .expect("legend-rule survivor choice");
    LegendScenario {
        engine,
        pack,
        pending,
        next_command: command,
    }
}

/// Copies Kasimir with Clone and stops on the pending legend-rule choice.
pub(crate) fn copy_legend_choice(seed: u8) -> LegendScenario {
    let pack = fixture_pack();
    let mut engine = engine(
        &[KASIMIR, CLONE, BARKTOOTH, BARKTOOTH],
        &[CLONE, CLONE, CLONE, CLONE],
        seed,
    );
    let mut command = 1;
    resolve(&mut engine, &pack, PlayerId(1), &mut command, KASIMIR);
    let kasimir = objects_in(&engine, &pack, ZoneKind::Battlefield, KASIMIR)[0];
    let outcome = resolve(&mut engine, &pack, PlayerId(1), &mut command, CLONE);
    let MagicOutcome::SuspendedObjectChoice(copy) = outcome else {
        panic!("Clone copy choice: {outcome:?}")
    };
    let answer = copy.choose(kasimir).expect("copy candidate");
    let outcome = engine.submit(decision_meta(&engine, PlayerId(1)), answer);
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    let pending = engine
        .pending_object_choice_decision()
        .expect("legend-rule survivor choice after the copy enters");
    LegendScenario {
        engine,
        pack,
        pending,
        next_command: command,
    }
}
