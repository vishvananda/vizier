use super::*;
use crate::game::query::CORE_SPELL_PROGRAM;
use crate::state::{ObjectReference, ObjectRole};
use vizier_core::{MatchId, PlayerId};

#[test]
fn yielded_triggers_retain_the_selected_resolution_program() {
    let pack = crate::CardPack::from_json_lines(include_str!(
        "../../../../fixtures/cards/vertical-slice.jsonl"
    ))
    .expect("pack");
    let card = pack.id_for_name("Soul Warden").expect("card");
    let mut ability = pack
        .zone_change_trigger_definitions(card)
        .next()
        .expect("trigger")
        .clone();
    assert_ne!(ability.programs.resolution, Some(CORE_SPELL_PROGRAM));
    ability.programs.resolution = Some(CORE_SPELL_PROGRAM);
    let engine = MagicEngine::new(
        MatchId([44; 16]),
        [4; 32],
        pack.clone(),
        [(PlayerId(1), vec![card]), (PlayerId(2), vec![card])],
    )
    .expect("engine");
    let source = engine.state.objects().iter().next().expect("source").0;
    let observed = triggers::ObservedTrigger {
        address: engine.state.active_flow_address(),
        ability,
        source: ObjectReference::Live(source),
        controller: PlayerId(1),
        caused_by: engine.state.next_event,
        captured: Vec::new(),
    };
    let saved = boundary_observed_trigger(observed.clone());
    assert_eq!(saved.program, CORE_SPELL_PROGRAM);
    assert_eq!(saved.address, observed.address);
    let restored = restore_observed_triggers(&pack, vec![saved]).expect("restore");
    assert_eq!(restored[0].ability, observed.ability);
    assert_eq!(restored[0].address, observed.address);
    let mutations = triggers::enqueue_triggers(&engine.state, restored).expect("enqueue");
    assert!(mutations.iter().any(|event| matches!(event,
        MagicEventKind::PendingTriggersChanged { after, .. }
            if after.front().is_some_and(|trigger| matches!(trigger.origin, crate::state::PendingTriggerOrigin::Card { program: CORE_SPELL_PROGRAM, .. }))
    )));
    let MagicEventKind::PendingTriggersChanged { after, .. } = &mutations[0] else {
        panic!("queue");
    };
    let id = engine.state.objects().next_ids(1).expect("id")[0];
    let object = triggers::trigger_object(&engine.state, engine.rules_query(), id, &after[0]);
    assert!(
        matches!(&object.role, ObjectRole::StackAbility(ability) if ability.program == CORE_SPELL_PROGRAM)
    );
}
