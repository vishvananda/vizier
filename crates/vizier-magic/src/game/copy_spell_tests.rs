use super::*;
use crate::state::{CardSubstrate, CastMethod, ObjectReference, Representation, VirtualObjectKind};
use vizier_content_magic::{ReminderPolicy, RulesTextRenderer};

const FORK: &str = "50c53ae0-51ba-4046-ac74-87c65e688032";
const BOLT: &str = "4457ed35-7c10-48c8-9776-456485fdf070";
const COPY_SPELL_CARDS: &str = concat!(
    r#"{"oracle_id":"50c53ae0-51ba-4046-ac74-87c65e688032","name":"Fork","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"Copy target instant or sorcery spell, except that the copy is red. You may choose new targets for the copy."}"#,
    "\n",
    r#"{"oracle_id":"4457ed35-7c10-48c8-9776-456485fdf070","name":"Lightning Bolt","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"Lightning Bolt deals 3 damage to any target."}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000041","name":"Temporal Step","layout":"normal","mana_cost":"{0}","type_line":"Sorcery","oracle_text":"Take an extra turn after this one."}"#,
);

fn engine() -> MagicEngine {
    let pack = CardPack::from_json_lines(COPY_SPELL_CARDS).expect("spell-copy card pack");
    let fork = pack.id_for_oracle(FORK).expect("Fork");
    let bolt = pack.id_for_oracle(BOLT).expect("Lightning Bolt");
    MagicEngine::new_with_opening_hands(
        MatchId(*b"copy-spell-test!"),
        [23; 32],
        pack,
        [
            (PlayerId(1), vec![fork, bolt]),
            (PlayerId(2), vec![bolt, bolt]),
        ],
        2,
    )
    .expect("engine")
}

fn suspend_fork(
    engine: &mut MagicEngine,
    command: &mut u64,
) -> (ObjectId, super::super::PendingTargetDecision) {
    let bolt = object_in(engine, Some(PlayerId(1)), ZoneKind::Hand, BOLT);
    cast_target(
        engine,
        PlayerId(1),
        command,
        bolt,
        Target::Player(PlayerId(2)),
    );
    let original = *engine.stack_objects().last().expect("Bolt on stack");
    let fork = object_in(engine, Some(PlayerId(1)), ZoneKind::Hand, FORK);
    assert!(
        engine
            .legal_target_groups(fork)
            .first()
            .is_some_and(|group| group.legal_targets.contains(&Target::Object(original))),
        "Fork target groups: {:?}",
        engine.legal_target_groups(fork)
    );
    cast_target(engine, PlayerId(1), command, fork, Target::Object(original));
    pass(engine, PlayerId(1), command);
    let outcome = engine.submit(
        meta(engine, PlayerId(2), *command),
        MagicCommand::PassPriority,
    );
    let MagicOutcome::Suspended(decision) = outcome else {
        panic!("target replacement decision: {outcome:?}");
    };
    (original, decision)
}

#[test]
fn fork_creates_a_red_spell_copy_with_replaced_targets() {
    crate::game::replicate::energy::tests::energy_elections_are_atomic_bounded_and_checkpointed();
    crate::game::addendum::tests::actual_casts_retain_the_caster_but_spell_copies_do_not();
    crate::game::conspire_grant::tests::identical_grant_sources_pay_and_trigger_independently();
    crate::game::conspire::tests::one_payment_per_instance_is_atomic_and_copies_are_not_cast();
    crate::game::casualty::tests::sacrifice_is_atomic_and_copy_is_not_cast();
    crate::game::casualty::tests::threshold_filters_current_power_and_controller();
    crate::game::replicate::squad_bounds::overflowing_exile_totals_cannot_be_quoted_as_free_costs();
    crate::game::storm::tests::permanent_spell_copies_resolve_without_retriggering_storm();
    crate::game::storm::tests::count_is_captured_for_both_players_and_copies_are_not_cast();
    crate::game::replicate::tests::paid_count_survives_checkpoint_and_copies_are_not_cast();
    crate::game::replicate::tests::repeated_alternatives_refuse_work_bound_before_allocation();
    crate::game::storm::tests::copies_retarget_independently_after_original_is_countered();
    crate::game::storm::tests::zero_prior_casts_and_multiple_storm_instances();
    let mut engine = engine();
    let initial = engine.state.clone();
    let mut command = 1;
    let (original, decision) = suspend_fork(&mut engine, &mut command);

    assert_eq!(decision.player, PlayerId(1));
    assert_eq!(decision.groups.len(), 1);
    assert_eq!(
        (decision.groups[0].minimum, decision.groups[0].maximum),
        (1, 1)
    );
    assert!(engine.project(PlayerId(1)).decision.is_some());
    assert!(engine.project(PlayerId(2)).decision.is_none());
    committed(
        &engine.submit(
            meta(&engine, PlayerId(1), command),
            decision
                .choose_single(Target::Player(PlayerId(1)))
                .expect("replacement target"),
        ),
    );
    command += 1;

    object_in(&engine, Some(PlayerId(1)), ZoneKind::Graveyard, FORK);
    let stack = engine.stack_objects();
    assert_eq!(stack.len(), 2);
    assert_eq!(stack[0], original);
    let copy = stack[1];
    let object = engine.state.objects().get(copy).expect("spell copy");
    let Representation::CardLike(card_like) = &object.representation else {
        panic!("copy is card-like");
    };
    assert!(matches!(
        card_like.substrate,
        CardSubstrate::Virtual {
            owner: PlayerId(1),
            kind: VirtualObjectKind::SpellCopy,
            ..
        }
    ));
    assert_eq!(
        card_like.copy.as_ref().expect("copy snapshot").copied_from,
        ObjectReference::Live(original)
    );
    let ObjectRole::Spell(spell) = &object.role else {
        panic!("copy is a spell");
    };
    assert_eq!(spell.cast_via, CastMethod::Copy);
    assert_eq!(
        spell.choices.targets().collect::<Vec<_>>(),
        [&crate::state::TargetRef::Player(PlayerId(1))]
    );
    assert_eq!(
        engine
            .current_characteristics(copy)
            .expect("copy characteristics")
            .colors
            .bits(),
        vizier_content_magic::ManaColor::Red.runtime_bit()
    );
    let mut projection = ViewerProjection::new(PlayerId(1), 18);
    let view = engine.project_with(&mut projection);
    let handle = projection.handle(copy);
    let recipes = crate::game::player_view::text::recipes(&engine, &projection, &view).unwrap();
    let recipe = &recipes[&handle];
    assert!(!recipe.abilities.is_empty());
    assert!(
        recipe
            .abilities
            .iter()
            .all(|item| { item.provenance == crate::VisibleRulesTextProvenance::Copied })
    );
    let renderer = RulesTextRenderer::new(engine.card_pack().catalog(), ReminderPolicy::None);
    let rendered_text = renderer.render_current(
        recipe.effective_name,
        &recipe
            .abilities
            .iter()
            .map(|item| item.ability)
            .collect::<Vec<_>>(),
        &recipe
            .keywords
            .iter()
            .map(|item| item.keyword)
            .collect::<Vec<_>>(),
        &recipe.substitutions,
    );
    assert!(rendered_text.is_complete());
    let recipe_text = rendered_text
        .blocks
        .iter()
        .flat_map(|block| &block.tokens)
        .map(|token| token.plain_text(engine.card_pack().catalog()).unwrap())
        .collect::<String>();
    let projected_text = view
        .stack
        .iter()
        .find(|object| object.handle == handle)
        .unwrap()
        .rules_text
        .iter()
        .flat_map(|block| &block.tokens)
        .map(|token| token.text.as_str())
        .collect::<String>();
    assert_eq!(recipe_text, projected_text);

    pass(&mut engine, PlayerId(1), &mut command);
    pass(&mut engine, PlayerId(2), &mut command);
    assert_eq!(engine.player(PlayerId(1)).expect("player").life.get(), 17);
    assert!(engine.state.objects().get(copy).is_none());
    assert_eq!(engine.stack_objects(), [original]);

    pass(&mut engine, PlayerId(1), &mut command);
    pass(&mut engine, PlayerId(2), &mut command);
    assert_eq!(engine.player(PlayerId(2)).expect("player").life.get(), 17);
    assert!(engine.stack_objects().is_empty());
    assert_eq!(
        MagicEngine::production_replay(initial, engine.batches()).expect("replay"),
        engine.state
    );
}

#[test]
fn declining_target_replacement_keeps_the_copied_targets() {
    let mut engine = engine();
    let initial = engine.state.clone();
    let mut command = 1;
    let (_, decision) = suspend_fork(&mut engine, &mut command);

    committed(&engine.submit(meta(&engine, PlayerId(1), command), decision.cancel()));
    command += 1;
    let copy = *engine.stack_objects().last().expect("spell copy");
    let ObjectRole::Spell(spell) = &engine.state.objects().get(copy).expect("copy").role else {
        panic!("copy is a spell");
    };
    assert_eq!(
        spell.choices.targets().collect::<Vec<_>>(),
        [&crate::state::TargetRef::Player(PlayerId(2))]
    );

    pass(&mut engine, PlayerId(1), &mut command);
    pass(&mut engine, PlayerId(2), &mut command);
    assert_eq!(engine.player(PlayerId(2)).expect("player").life.get(), 17);
    assert_eq!(
        MagicEngine::production_replay(initial, engine.batches()).expect("replay"),
        engine.state
    );
}

/// One copy of one spell, with 1,000 unrelated permanents on the battlefield.
#[test]
fn a_spell_copy_beside_a_thousand_unrelated_permanents_is_one_copy() {
    const BEAR: &str = "00000000-0000-4000-8000-000000000042";
    let pack = CardPack::from_json_lines(&format!(
        "{COPY_SPELL_CARDS}\n{}",
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000042","name":"Plain Bear","layout":"normal","mana_cost":"{0}","type_line":"Creature — Bear","oracle_text":"","power":"2","toughness":"2"}"#,
    ))
    .expect("spell-copy card pack");
    let group = |oracle, zone, count| (pack.id_for_oracle(oracle).expect("card"), zone, count);
    let groups = [
        group(FORK, ZoneKind::Hand, 1),
        group(BOLT, ZoneKind::Hand, 1),
        group(BEAR, ZoneKind::Battlefield, 1_000),
    ];
    let mut engine =
        crate::game::test_support::crowded_engine(MatchId(*b"copy-spell-scale"), pack, &groups);
    let mut command = 1;
    let (original, decision) = suspend_fork(&mut engine, &mut command);
    committed(&engine.submit(meta(&engine, PlayerId(1), command), decision.cancel()));
    let stack = engine.stack_objects();
    assert_eq!(stack.len(), 2);
    assert_eq!(stack[0], original);
}
