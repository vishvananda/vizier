use super::super::evaluator::RuntimeQueries;
use super::super::query::{AbilityTargetQueries, TargetObservation};
use super::super::{MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::state::{ObjectReference, ObjectRole, ZoneKind};
use vizier_core::{ActorId, ClientCommandId, MatchId, PlayerId};

pub(crate) fn actual_casts_retain_the_caster_but_spell_copies_do_not() {
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000008502","name":"Generic Addendum Capture","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"Draw a card.\nAddendum — If you cast this spell during your main phase, you gain 4 life."}"#;
    let pack = crate::CardPack::from_json_lines(source).unwrap();
    let card = pack
        .id_for_oracle("00000000-0000-4000-8000-000000008502")
        .unwrap();
    let a = PlayerId(1);
    let b = PlayerId(2);
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId(*b"addendum-test-01"),
        [72; 32],
        pack,
        [(a, vec![card; 4]), (b, vec![card; 4])],
        1,
    )
    .unwrap();
    let hand = engine.objects_in(engine.location(ZoneKind::Hand, Some(a)))[0];
    let meta = MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: ClientCommandId(1),
        actor: ActorId(101),
        player: a,
        base_revision: engine.state.revision,
        origin: crate::CommandOrigin::Player,
    };
    assert!(matches!(
        engine.submit(meta, MagicCommand::CastSpell { object: hand }),
        MagicOutcome::Committed(_)
    ));
    let stack = *engine.stack_objects().last().unwrap();
    let ObjectRole::Spell(spell) = &engine.state.objects().get(stack).unwrap().role else {
        panic!("spell");
    };
    assert_eq!(spell.choices.main_phase_caster(), Some(a));
    let mut queries = AbilityTargetQueries {
        observation: TargetObservation::default(),
        query: engine.rules_query(),
        ability: engine.pack.catalog().abilities[0].id,
        groups: &[],
        choices: &spell.choices,
        source_controller: a,
        source: ObjectReference::Live(stack),
        variables: None,
        settled: None,
    };
    assert_eq!(queries.spell_cast_during_own_main_phase(), Some(true));
    queries.source_controller = b;
    assert_eq!(queries.spell_cast_during_own_main_phase(), Some(false));
    let copy = super::super::copy_spell_object::create(
        &engine,
        &ObjectReference::Live(stack),
        a,
        stack,
        spell.choices.clone(),
        None,
    )
    .unwrap();
    let ObjectRole::Spell(copy) = copy.role else {
        panic!("copy");
    };
    assert_eq!(copy.choices.main_phase_caster(), None);
}
