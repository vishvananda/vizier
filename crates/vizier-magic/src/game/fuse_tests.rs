use super::test_support::{Driver, object_in};
use super::{MagicCommand, MagicEngine, MagicOutcome};
use crate::state::{ModeId, ZoneKind};
use crate::{CardPack, PuzzleCard, PuzzleSetup};
use vizier_core::{MatchId, PlayerId};

const ID: &str = "00000000-0000-4000-8000-00000000f102";
const SOURCE: &str = r#"{"oracle_id":"00000000-0000-4000-8000-00000000f102","name":"Generic Start // Generic Finish","layout":"split","card_faces":[{"name":"Generic Start","mana_cost":"{0}","type_line":"Instant","oracle_text":"You gain 1 life.\nFuse"},{"name":"Generic Finish","mana_cost":"{0}","type_line":"Instant","oracle_text":"You gain 3 life.\nFuse"}]}"#;

fn fixture(zone: ZoneKind) -> MagicEngine {
    let pack = CardPack::from_json_lines(SOURCE).unwrap();
    let setup = PuzzleSetup {
        life: [20, 20],
        cards: vec![PuzzleCard {
            definition: pack.id_for_oracle(ID).unwrap(),
            owner: PlayerId(1),
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        }],
    };
    MagicEngine::new_puzzle(MatchId([102; 16]), [102; 32], pack, &setup).unwrap()
}

pub(crate) fn halves_and_fused_spell_preserve_checkpoint_and_replay() {
    for (selection, gain) in [(1, 1), (2, 3), (3, 4)] {
        let mut engine = fixture(ZoneKind::Hand);
        let initial = engine.state.clone();
        let object = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, ID);
        let mut driver = Driver::new();
        let outcome = driver.submit(
            &mut engine,
            PlayerId(1),
            MagicCommand::CastSpell { object },
            String::new(),
        );
        let MagicOutcome::SuspendedModes(pending) = outcome else {
            panic!("{outcome:?}")
        };
        assert_eq!(pending.modes, vec![ModeId(1), ModeId(2), ModeId(3)]);
        driver.checkpoint(&engine);
        driver.commit(
            &mut engine,
            PlayerId(1),
            MagicCommand::ChooseModes {
                decision_id: pending.id,
                decision_revision: pending.expected_revision,
                modes: vec![ModeId(selection)],
            },
        );
        driver.checkpoint(&engine);
        driver.resolve(&mut engine);
        assert_eq!(engine.player(PlayerId(1)).unwrap().life.get(), 20 + gain);
        assert!(engine.stack_objects().is_empty());
        driver.checkpoint(&engine);
        assert_eq!(
            MagicEngine::production_replay(initial, engine.batches()).unwrap(),
            engine.state
        );
    }
}

pub(crate) fn fuse_choice_and_selected_continuation_are_hand_only() {
    for zone in [ZoneKind::Hand, ZoneKind::Library, ZoneKind::Graveyard] {
        let mut engine = fixture(zone);
        let object = object_in(&engine, Some(PlayerId(1)), zone, ID);
        assert_eq!(
            engine
                .split_cast_modes(object, PlayerId(1))
                .contains(&ModeId(3)),
            zone == ZoneKind::Hand
        );
        let definition = engine.card_definition(object).unwrap();
        let mut cursor = super::in_flight::InFlightAction::for_payment_cast(
            &engine.state,
            super::MagicCommandMeta {
                match_id: engine.match_id(),
                command_id: vizier_core::ClientCommandId(1),
                actor: vizier_core::ActorId(1),
                player: PlayerId(1),
                base_revision: engine.state.revision,
                origin: super::CommandOrigin::Player,
            },
            object,
            crate::state::StackChoices::default(),
        )
        .unwrap();
        cursor.cast_face = engine.pack.fused_face(definition);
        cursor.cast_choices.modes = vec![ModeId(1), ModeId(2)];
        cursor.refresh_hash();
        engine.in_flight = Some(cursor);
        assert_eq!(
            super::fuse::selected_allowed(&engine, object, PlayerId(1)),
            zone == ZoneKind::Hand
        );
    }
}
