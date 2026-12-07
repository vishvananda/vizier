use super::{MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::state::{EffectKind, ZoneKind};
use vizier_core::{ActorId, ClientCommandId, MatchId, PlayerId};

const SOURCE: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000007288","name":"Generic Rebound-Only Sorcery","layout":"normal","mana_cost":"{0}","type_line":"Sorcery","oracle_text":"Rebound","keywords":["Rebound"]}"#;

fn meta(engine: &MagicEngine, player: PlayerId, command: u64) -> MagicCommandMeta {
    MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: ClientCommandId(command),
        actor: ActorId(100 + u64::from(player.0)),
        player,
        base_revision: engine.state.revision,
        origin: crate::CommandOrigin::Player,
    }
}

pub(super) fn rebound_only_spell_resolves_without_a_spell_program() {
    let pack = crate::CardPack::from_json_lines(SOURCE).expect("card pack");
    let card = pack
        .id_for_oracle("00000000-0000-4000-8000-000000007288")
        .expect("rebound-only sorcery");
    let a = PlayerId(1);
    let b = PlayerId(2);
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId(*b"empty-spell-0001"),
        [88; 32],
        pack,
        [(a, vec![card; 4]), (b, vec![card; 4])],
        1,
    )
    .expect("engine");
    let source = engine.objects_in(engine.location(ZoneKind::Hand, Some(a)))[0];

    let cast = engine.submit(
        meta(&engine, a, 1),
        MagicCommand::CastSpell { object: source },
    );
    assert!(matches!(cast, MagicOutcome::Committed(_)), "{cast:?}");
    for (player, command) in [(a, 2), (b, 3)] {
        let outcome = engine.submit(meta(&engine, player, command), MagicCommand::PassPriority);
        assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    }

    let exile = engine.objects_in(engine.location(ZoneKind::Exile, None));
    assert_eq!(exile.len(), 1);
    assert_eq!(
        engine
            .state
            .effects()
            .iter()
            .filter(|(_, effect)| matches!(effect.kind, EffectKind::DelayedTrigger(_)))
            .count(),
        1
    );
}
