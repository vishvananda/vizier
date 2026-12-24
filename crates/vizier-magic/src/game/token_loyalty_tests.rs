//! A planeswalker token enters with the starting loyalty that its definition
//! states, and a copy of it takes the same value (rules 306.5b and 707.2).

use vizier_content_magic::NumberExpr;
use vizier_core::{ActorId, ClientCommandId, MatchId, PlayerId};

use super::test_support::{engine_with_cardpack_and_opening, object_in, oracle_fixture_artifact};
use crate::CardPack;
use crate::state::{
    GameInt, LOYALTY_COUNTER, MagicEventKind, ObjectReference, RuleTag, RulesSource, ZoneKind,
};

const ORACLE: &str = "00000000-0000-4000-8000-000000070156";
const EMPOWER: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000070156","name":"Jace Probe","layout":"normal","mana_cost":"{U}","type_line":"Sorcery","oracle_text":"Empower Jace 2.","keywords":["Empower Jace"],"colors":["U"]}"#;

/// The pack of the probe, with a Jace definition that states a loyalty. The
/// value goes through the artifact and its admission.
fn pack_with_loyalty(value: i64) -> CardPack {
    let bytes = oracle_fixture_artifact(EMPOWER);
    let mut loaded = vizier_content_magic::load_cardpack(&bytes).expect("artifact");
    loaded.catalog.tokens[0].loyalty = Some(NumberExpr::Constant(value));
    loaded.manifest.catalog_hash = loaded.catalog.canonical_hash();
    let bytes = vizier_content_magic::encode_cardpack(&loaded).expect("artifact with loyalty");
    CardPack::from_artifact(&bytes).expect("admitted planeswalker token")
}

#[test]
fn a_planeswalker_token_and_its_copy_enter_with_the_stated_loyalty() {
    let player = PlayerId(1);
    let mut engine = engine_with_cardpack_and_opening(
        MatchId([156; 16]),
        pack_with_loyalty(3),
        &[ORACLE],
        &[ORACLE],
        1,
    );
    let source = ObjectReference::Live(object_in(&engine, Some(player), ZoneKind::Hand, ORACLE));
    let definition = engine.pack.catalog().tokens[0].id;
    let events =
        super::token_creation::plan(&engine, &source, player, definition, 1).expect("token");
    let [MagicEventKind::ObjectCreated { object, .. }] = events.as_slice() else {
        panic!("one token");
    };
    assert_eq!(
        object.counters.get(&LOYALTY_COUNTER),
        Some(&GameInt::new(3))
    );
    let token = object.id;
    let meta = crate::MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: ClientCommandId(1),
        actor: ActorId(1),
        player,
        base_revision: engine.state.revision,
        origin: crate::CommandOrigin::System,
    };
    assert!(matches!(
        engine.commit(meta, RulesSource::Rule(RuleTag(999)), events),
        crate::MagicOutcome::Committed(_)
    ));
    let copies =
        super::token_creation::plan_copy_after(&engine, &source, player, definition, token, &[])
            .expect("copy");
    let [MagicEventKind::ObjectCreated { object, .. }] = copies.as_slice() else {
        panic!("one copy");
    };
    assert_eq!(
        object.counters.get(&LOYALTY_COUNTER),
        Some(&GameInt::new(3))
    );
}
