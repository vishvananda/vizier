use super::{EngineFault, query::RulesQuery};
use crate::state::{
    MagicEventKind, RENOWNED_DESIGNATION, RuleTag, RulesSource, TargetRef, ZoneKind,
};
fn plan(
    query: RulesQuery<'_>,
    target: &TargetRef,
    amount: i64,
    mutations: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    super::counter_designation::plan(
        query,
        target,
        amount,
        (
            RENOWNED_DESIGNATION,
            RuleTag(702_112),
            crate::state::TypedValue::Bool(true),
        ),
        mutations,
    )
}
use crate::game::command::BoundaryPlan;
use crate::{CardPack, MagicCommandMeta, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup};
use vizier_core::{ActorId, ClientCommandId, MatchId, PlayerId};

fn engine(counters: u32) -> MagicEngine {
    let pack = CardPack::from_json_lines(r#"{"oracle_id":"00000000-0000-4000-8000-000000000150","name":"Generic Renown Subject","layout":"normal","mana_cost":"{0}","type_line":"Creature","power":"2","toughness":"3","oracle_text":"Renown 3","keywords":["Renown"]}"#).unwrap();
    let definition = pack.id_for_name("Generic Renown Subject").unwrap();
    MagicEngine::new_puzzle(
        MatchId([15; 16]),
        [15; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards: vec![PuzzleCard {
                definition,
                owner: PlayerId(1),
                zone: ZoneKind::Battlefield,
                tapped: false,
                plus_one_counters: counters,
                attached_to: None,
            }],
        },
    )
    .unwrap()
}

fn subject(engine: &MagicEngine) -> vizier_core::ObjectId {
    engine.objects_in(engine.location(ZoneKind::Battlefield, None))[0]
}

fn stage(engine: &mut MagicEngine, changes: Vec<MagicEventKind>) {
    stage_plan(
        engine,
        BoundaryPlan {
            before: changes,
            ..BoundaryPlan::default()
        },
    );
}

fn stage_plan(engine: &mut MagicEngine, plan: BoundaryPlan) {
    let meta = MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: ClientCommandId(engine.state.revision.0 + 1),
        actor: ActorId(101),
        player: PlayerId(1),
        base_revision: engine.state.revision,
        origin: crate::CommandOrigin::Player,
    };
    assert!(matches!(
        engine.commit_plan(meta, RulesSource::Rule(RuleTag(702_112)), plan),
        MagicOutcome::Committed(_)
    ));
}

fn apply(engine: &mut MagicEngine, amount: i64) {
    let mut changes = Vec::new();
    plan(
        (&*engine).into(),
        &TargetRef::Object(subject(engine)),
        amount,
        &mut changes,
    )
    .unwrap();
    stage(engine, changes);
}

fn counters_do_not_define_renown_and_removing_them_does_not_reset_it() {
    let mut engine = engine(2);
    let object = subject(&engine);
    apply(&mut engine, 3);
    assert_eq!(
        engine.state.objects().get(object).unwrap().counters[&super::PLUS_ONE_PLUS_ONE_COUNTER]
            .get(),
        5
    );
    assert!(
        engine
            .state
            .objects()
            .get(object)
            .unwrap()
            .designations
            .iter()
            .any(|d| d.kind == RENOWNED_DESIGNATION)
    );
    let mut changes = Vec::new();
    super::source_counter::change_target(
        &engine,
        &TargetRef::Object(object),
        vizier_content_magic::CounterKind::PlusOnePlusOne.runtime_tag(),
        -5,
        &mut changes,
    )
    .unwrap();
    stage(&mut engine, changes);
    let mut changes = Vec::new();
    plan(
        (&engine).into(),
        &TargetRef::Object(object),
        4,
        &mut changes,
    )
    .unwrap();
    assert!(
        changes.is_empty(),
        "no counters or designation change on an already renowned object"
    );
}

fn zero_is_renown_and_staged_repetitions_are_noops() {
    let engine = engine(0);
    let object = subject(&engine);
    let mut changes = Vec::new();
    plan(
        (&engine).into(),
        &TargetRef::Object(object),
        0,
        &mut changes,
    )
    .unwrap();
    assert_eq!(changes.len(), 1, "zero still creates a designation");
    plan(
        (&engine).into(),
        &TargetRef::Object(object),
        3,
        &mut changes,
    )
    .unwrap();
    assert_eq!(changes.len(), 1, "later action sees the staged designation");
    assert!(
        matches!(&changes[0], MagicEventKind::ObjectDesignationsChanged {after, ..} if after.iter().any(|d| d.kind == RENOWNED_DESIGNATION))
    );
}

fn departed_objects_and_nonpermanents_are_not_made_renowned() {
    let mut engine = engine(0);
    let object = subject(&engine);
    let request = super::zone_move::plan(
        &engine,
        &TargetRef::Object(object),
        engine.location(ZoneKind::Hand, Some(PlayerId(1))),
        PlayerId(1),
    )
    .unwrap()
    .unwrap();
    let meta = MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: ClientCommandId(1),
        actor: ActorId(101),
        player: PlayerId(1),
        base_revision: engine.state.revision,
        origin: crate::CommandOrigin::Player,
    };
    assert!(matches!(
        engine.commit_plan(
            meta,
            RulesSource::Rule(RuleTag(702_112)),
            BoundaryPlan {
                zone_change_batches: vec![vec![request]],
                ..BoundaryPlan::default()
            }
        ),
        MagicOutcome::Committed(_)
    ));
    let mut changes = Vec::new();
    plan(
        (&engine).into(),
        &TargetRef::Object(object),
        3,
        &mut changes,
    )
    .unwrap();
    assert!(changes.is_empty());
    let hand = engine.objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))[0];
    plan((&engine).into(), &TargetRef::Object(hand), 3, &mut changes).unwrap();
    assert!(changes.is_empty());
}

fn phasing_preserves_renown_and_zone_changes_reset_it() {
    let mut engine = engine(0);
    let object = subject(&engine);
    apply(&mut engine, 3);
    let changes = super::phasing::phase_out_mutations(&engine, &[object]).unwrap();
    stage(&mut engine, changes);
    let mut changes = Vec::new();
    plan(
        (&engine).into(),
        &TargetRef::Object(object),
        4,
        &mut changes,
    )
    .unwrap();
    assert!(changes.is_empty(), "phased-out source is unavailable");
    let changes = super::phasing::phase_in_mutations(&engine.state, object, false).unwrap();
    stage(&mut engine, changes);
    let mut changes = Vec::new();
    plan(
        (&engine).into(),
        &TargetRef::Object(object),
        4,
        &mut changes,
    )
    .unwrap();
    assert!(
        changes.is_empty(),
        "phasing preserves the renowned incarnation"
    );
    let request = super::zone_move::plan(
        &engine,
        &TargetRef::Object(object),
        engine.location(ZoneKind::Hand, Some(PlayerId(1))),
        PlayerId(1),
    )
    .unwrap()
    .unwrap();
    stage_plan(
        &mut engine,
        BoundaryPlan {
            zone_change_batches: vec![vec![request]],
            ..BoundaryPlan::default()
        },
    );
    let hand = engine.objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))[0];
    assert!(
        !engine
            .state
            .objects()
            .get(hand)
            .unwrap()
            .designations
            .iter()
            .any(|d| d.kind == RENOWNED_DESIGNATION)
    );
    let request = super::zone_move::plan(
        &engine,
        &TargetRef::Object(hand),
        engine.location(ZoneKind::Battlefield, None),
        PlayerId(1),
    )
    .unwrap()
    .unwrap();
    stage_plan(
        &mut engine,
        BoundaryPlan {
            zone_change_batches: vec![vec![request]],
            ..BoundaryPlan::default()
        },
    );
    let returned = subject(&engine);
    assert_ne!(returned, object);
    apply(&mut engine, 4);
    assert_eq!(
        engine.state.objects().get(returned).unwrap().counters[&super::PLUS_ONE_PLUS_ONE_COUNTER]
            .get(),
        4
    );
}

pub(in crate::game) fn incarnation_status_survives_counter_removal_and_phasing_but_not_zone_changes()
 {
    counters_do_not_define_renown_and_removing_them_does_not_reset_it();
    zero_is_renown_and_staged_repetitions_are_noops();
    departed_objects_and_nonpermanents_are_not_made_renowned();
    phasing_preserves_renown_and_zone_changes_reset_it();
}

pub(in crate::game) fn only_positive_player_combat_damage_observes_renown_and_intervening_if_rechecks()
 {
    use crate::state::{
        DamageEvent, DamageRecipient, DamageSourceAssignment, ObjectReference, TypedValue,
    };
    use vizier_core::CheckedI64;
    let mut engine = engine(0);
    let source = subject(&engine);
    let reference = ObjectReference::Live(source);
    let mut observed = Vec::new();
    for (combat, player_recipient, amount, expected) in [
        (false, true, 1, 0),
        (true, false, 1, 0),
        (true, true, 0, 0),
        (true, true, 1, 1),
    ] {
        let recipient = if player_recipient {
            DamageRecipient::Player {
                game: engine.state.active_game_id(),
                player: PlayerId(2),
                amount: CheckedI64::new(amount),
            }
        } else {
            DamageRecipient::Object {
                object: source,
                amount: CheckedI64::new(amount),
            }
        };
        let damage = DamageEvent {
            results: Vec::new(),
            assignments: vec![DamageSourceAssignment {
                source: reference.clone(),
                combat,
                deathtouch: false,
                infect: None,
                recipients: vec![recipient],
                exceptions: crate::state::DamageExceptions::default(),
            }],
            prevention: Vec::new(),
        };
        observed.clear();
        super::damage_triggers::collect(
            engine.rules_query(),
            &damage,
            &std::collections::BTreeMap::default(),
            engine.state.next_event,
            &mut observed,
        )
        .unwrap();
        assert_eq!(observed.len(), expected);
    }
    let observed = &observed[0];
    assert_eq!(observed.captured, [TypedValue::Player(PlayerId(2))]);
    assert!(
        super::trigger_condition::boundary_holds(
            engine.rules_query(),
            &reference,
            observed.controller,
            &observed.ability
        )
        .unwrap()
    );
    let ability = observed.ability.clone();
    apply(&mut engine, 3);
    assert!(
        !super::trigger_condition::boundary_holds(
            engine.rules_query(),
            &reference,
            PlayerId(1),
            &ability
        )
        .unwrap()
    );
    // Removing the counters cannot make the intervening if true again.
    let mut changes = Vec::new();
    super::source_counter::change_target(
        &engine,
        &TargetRef::Object(source),
        vizier_content_magic::CounterKind::PlusOnePlusOne.runtime_tag(),
        -3,
        &mut changes,
    )
    .unwrap();
    stage(&mut engine, changes);
    assert!(
        !super::trigger_condition::boundary_holds(
            engine.rules_query(),
            &reference,
            PlayerId(1),
            &ability
        )
        .unwrap()
    );
}

#[test]
fn concurrent_renown_instances_keep_separate_incarnations() {
    let pack = engine(0).card_pack().clone();
    let definition = pack.id_for_name("Generic Renown Subject").unwrap();
    let mut engine = MagicEngine::new_puzzle(
        MatchId([16; 16]),
        [16; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards: [PlayerId(1), PlayerId(2)]
                .into_iter()
                .map(|owner| PuzzleCard {
                    definition,
                    owner,
                    zone: ZoneKind::Battlefield,
                    tapped: false,
                    plus_one_counters: 0,
                    attached_to: None,
                })
                .collect(),
        },
    )
    .unwrap();
    let objects = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .to_vec();
    let mut changes = Vec::new();
    for (object, amount) in objects.iter().zip([1, 3]) {
        plan(
            (&engine).into(),
            &TargetRef::Object(*object),
            amount,
            &mut changes,
        )
        .unwrap();
    }
    stage(&mut engine, changes);
    for (object, amount) in objects.iter().zip([1, 3]) {
        let permanent = engine.state.objects().get(*object).unwrap();
        assert_eq!(
            permanent.counters[&super::PLUS_ONE_PLUS_ONE_COUNTER].get(),
            amount
        );
        assert_eq!(
            permanent
                .designations
                .iter()
                .filter(|d| d.kind == RENOWNED_DESIGNATION)
                .count(),
            1
        );
    }
    let mut changes = Vec::new();
    for object in objects {
        plan(
            (&engine).into(),
            &TargetRef::Object(object),
            5,
            &mut changes,
        )
        .unwrap();
    }
    assert!(changes.is_empty());
}
