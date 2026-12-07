#[path = "editor_spell_discovery_tests.rs"]
mod discovery;
use super::*;
use crate::state::{ManaKind, ModeId, RuleTag, RulesSource};
use crate::{CommandOrigin, MagicCommand, MagicCommandMeta, MagicOutcome, Target, TargetSelection};
use vizier_core::{ActorId, ClientCommandId};

pub(super) fn source() -> MagicEngine {
    let pack = CardPack::from_json_lines(concat!(
        r#"{"oracle_id":"00000000-0000-4000-8000-000000006931","name":"Editor Renewal","layout":"normal","mana_cost":"{1}{W}","type_line":"Instant","oracle_text":"Target player gains 3 life."}"#, "\n",
        r#"{"oracle_id":"8da8644c-75a1-4fe9-8e94-900d948d631c","name":"Healing Salve","layout":"normal","mana_cost":"{W}","type_line":"Instant","oracle_text":"Choose one —\n• Target player gains 3 life.\n• Prevent the next 3 damage that would be dealt to any target this turn."}"#, "\n",
        r#"{"oracle_id":"00000000-0000-4000-8000-000000006932","name":"Disintegrate","layout":"normal","mana_cost":"{X}{R}","type_line":"Sorcery","oracle_text":"Disintegrate deals X damage to any target. If it's a creature, it can't be regenerated this turn, and if it would die this turn, exile it instead."}"#, "\n",
        r#"{"oracle_id":"00000000-0000-4000-8000-000000006933","name":"Editor Counter","layout":"normal","mana_cost":"{U}","type_line":"Instant","oracle_text":"Counter target spell."}"#, "\n",
        r#"{"oracle_id":"00000000-0000-4000-8000-000000006935","name":"Editor Division","mana_cost":"{4}{R}","type_line":"Sorcery","oracle_text":"Editor Division deals 4 damage divided as you choose among any number of targets.","layout":"normal"}"#, "\n",
        r#"{"oracle_id":"00000000-0000-4000-8000-000000006936","name":"Editor Sacrifice","mana_cost":"{B}","type_line":"Instant","oracle_text":"As an additional cost to cast this spell, sacrifice a creature.\nAdd X mana of any one color, where X is 1 plus the sacrificed creature's mana value. Spend this mana only to cast creature spells.","layout":"normal"}"#, "\n",
        r#"{"oracle_id":"00000000-0000-4000-8000-000000006937","name":"Editor Land","mana_cost":"","type_line":"Basic Land — Forest","oracle_text":"","layout":"normal"}"#, "\n",
        r#"{"oracle_id":"00000000-0000-4000-8000-000000006938","name":"Editor Absent","mana_cost":"","type_line":"Instant","oracle_text":"Target player gains 3 life.","layout":"normal"}"#, "\n",
        r#"{"oracle_id":"00000000-0000-4000-8000-000000006939","name":"Editor Zero","mana_cost":"{0}","type_line":"Instant","oracle_text":"Target player gains 3 life.","layout":"normal"}"#, "\n",
        r#"{"oracle_id":"00000000-0000-4000-8000-000000006934","name":"Editor Bear","layout":"normal","mana_cost":"{1}{G}","type_line":"Creature — Bear","oracle_text":"","power":"2","toughness":"2"}"#, "\n",
    )).unwrap();
    PositionSetup::new(
        MatchId([101; 16]),
        [102; 32],
        pack,
        crate::PinnedMatchDecks {
            main: [(PlayerId(1), vec![]), (PlayerId(2), vec![])],
            sideboards: [(PlayerId(1), vec![]), (PlayerId(2), vec![])],
        },
    )
    .unwrap()
    .fork(
        0,
        MatchId([106; 16]),
        EditorSetupStart::Position {
            player: PlayerId(1),
            boundary: EditorTurnBoundary::PrecombatMain,
        },
    )
    .unwrap()
}

pub(super) fn mana(kind: ManaKind, amount: i64) -> EditorPaidMana {
    EditorPaidMana {
        kind,
        amount: amount.into(),
        snow: false,
    }
}
pub(super) fn recipe(engine: &MagicEngine, name: &str) -> EditorSpell {
    EditorSpell {
        definition: engine.pack.id_for_name(name).unwrap(),
        owner: PlayerId(1),
        controller: PlayerId(2),
        origin: EditorZone::Hand(PlayerId(1)),
        modes: vec![],
        x: None,
        printed_cost_option: 0,
        targets: vec![TargetSelection {
            group_id: 1,
            targets: vec![Target::Player(PlayerId(2))],
            divisions: vec![],
        }],
        paid_mana: vec![mana(ManaKind::Colorless, 1), mana(ManaKind::White, 1)],
    }
}
fn pass(engine: &mut MagicEngine) {
    let PriorityState::Window { holder, .. } = engine.active_flow().priority else {
        panic!("priority")
    };
    let meta = MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: ClientCommandId(engine.state.revision.0 + 200),
        actor: ActorId(u64::from(holder.0)),
        player: holder,
        base_revision: engine.state.revision,
        origin: CommandOrigin::Player,
    };
    let outcome = engine.submit(meta, MagicCommand::PassPriority);
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
}
fn resolve_and_restore(draft: &PositionDraft) -> MagicEngine {
    let mut fork = draft.fork(draft.revision(), MatchId([103; 16])).unwrap();
    let mut continuations = Vec::new();
    for viewer in [PlayerId(1), PlayerId(2)] {
        let graph = fork.semantic_reference_graph(viewer).unwrap();
        let empty =
            std::collections::BTreeMap::from([(PlayerId(1), vec![]), (PlayerId(2), vec![])]);
        let hypothesis = crate::SemanticRootHypothesis {
            libraries: empty.clone(),
            hands: empty.clone(),
            outside_game: empty,
            rights: fork.recipient_hidden_rights(viewer).unwrap(),
            ..Default::default()
        };
        let mut independent = MagicEngine::from_semantic_graph(
            MatchId([104; 16]),
            [105; 32],
            fork.pack.clone(),
            &graph,
            &hypothesis,
        )
        .unwrap();
        assert_eq!(independent.semantic_reference_graph(viewer).unwrap(), graph);
        pass(&mut independent);
        pass(&mut independent);
        assert!(independent.active_flow().stack.resolving.is_none());
        continuations.push((viewer, independent));
    }
    let mut restored =
        MagicEngine::from_serialization_record(fork.pack.clone(), fork.serialization_record())
            .unwrap();
    pass(&mut fork);
    pass(&mut fork);
    pass(&mut restored);
    pass(&mut restored);
    assert_eq!(fork.state, restored.state);
    for (viewer, independent) in continuations {
        assert_eq!(
            independent.semantic_reference_graph(viewer).unwrap(),
            fork.semantic_reference_graph(viewer).unwrap()
        );
    }
    assert_eq!(
        MagicEngine::production_replay(fork.initial_state().clone(), fork.batches()).unwrap(),
        fork.state
    );
    fork
}

#[test]
fn fresh_spell_records_payment_without_spending_casting_or_mutating_source() {
    let source = source();
    let original = source.serialization_record();
    let mut draft = source.begin_position_edit().unwrap();
    draft
        .apply(
            0,
            &[PositionEdit::ConstructSpell(recipe(
                &source,
                "Editor Renewal",
            ))],
        )
        .unwrap();
    let spell = draft.engine().stack_objects()[0];
    let ObjectRole::Spell(payload) = &draft.engine().state.active_object(spell).unwrap().role
    else {
        panic!("spell")
    };
    assert_eq!(payload.controller, PlayerId(2));
    assert_eq!(payload.payment.payments.len(), 2);
    assert!(
        payload
            .payment
            .payments
            .iter()
            .all(|paid| paid.source == RulesSource::Rule(RuleTag(106)))
    );
    for id in [PlayerId(1), PlayerId(2)] {
        assert_eq!(
            draft.engine().player(id).unwrap().turn_usage,
            source.player(id).unwrap().turn_usage
        );
        assert_eq!(
            draft.engine().player(id).unwrap().mana,
            source.player(id).unwrap().mana
        );
    }
    let fork = resolve_and_restore(&draft);
    assert_eq!(fork.player(PlayerId(2)).unwrap().life, 23_i64.into());
    assert_eq!(
        fork.objects_in(fork.location(ZoneKind::Graveyard, Some(PlayerId(1))))
            .len(),
        1
    );
    assert_eq!(source.serialization_record(), original);
}

#[test]
fn constructed_modal_and_variable_spells_resolve_their_real_programs() {
    let source = source();
    let mut modal = recipe(&source, "Healing Salve");
    let card = source.pack.catalog().card(modal.definition).unwrap();
    let choice = source
        .pack
        .spell_ability_definition_for_face(card.default_face)
        .unwrap()
        .mode_choice
        .as_ref()
        .unwrap();
    modal.modes = vec![ModeId(choice.modes[0].ordinal)];
    modal.paid_mana = vec![mana(ManaKind::White, 1)];
    let mut draft = source.begin_position_edit().unwrap();
    draft
        .apply(0, &[PositionEdit::ConstructSpell(modal)])
        .unwrap();
    assert_eq!(
        resolve_and_restore(&draft)
            .player(PlayerId(2))
            .unwrap()
            .life,
        23_i64.into()
    );
    let mut variable = recipe(&source, "Disintegrate");
    variable.x = Some(3_i64.into());
    variable.paid_mana = vec![mana(ManaKind::Red, 1), mana(ManaKind::Blue, 3)];
    let mut draft = source.begin_position_edit().unwrap();
    draft
        .apply(0, &[PositionEdit::ConstructSpell(variable)])
        .unwrap();
    assert_eq!(
        resolve_and_restore(&draft)
            .player(PlayerId(2))
            .unwrap()
            .life,
        17_i64.into()
    );
}

#[test]
fn fresh_permanent_and_counterspell_use_normal_stack_resolution() {
    let source = source();
    let mut bear = recipe(&source, "Editor Bear");
    bear.targets.clear();
    bear.paid_mana = vec![mana(ManaKind::Green, 1), mana(ManaKind::Red, 1)];
    let mut draft = source.begin_position_edit().unwrap();
    draft
        .apply(0, &[PositionEdit::ConstructSpell(bear)])
        .unwrap();
    let fork = resolve_and_restore(&draft);
    assert_eq!(
        fork.objects_in(fork.location(ZoneKind::Battlefield, None))
            .len(),
        1
    );
    let mut counter = recipe(&source, "Editor Counter");
    counter.targets[0].targets = vec![Target::Object(draft.engine().stack_objects()[0])];
    counter.paid_mana = vec![mana(ManaKind::Blue, 1)];
    draft
        .apply(1, &[PositionEdit::ConstructSpell(counter)])
        .unwrap();
    let fork = resolve_and_restore(&draft);
    assert!(fork.stack_objects().is_empty());
    assert!(
        fork.objects_in(fork.location(ZoneKind::Battlefield, None))
            .is_empty()
    );
}

#[test]
fn invalid_payment_targets_and_modes_roll_back_the_entire_batch() {
    let source = source();
    let base = recipe(&source, "Editor Renewal");
    let mut cases = Vec::new();
    let mut bad = base.clone();
    bad.paid_mana.clear();
    cases.push(bad);
    let mut bad = base.clone();
    bad.paid_mana = vec![mana(ManaKind::Red, 2)];
    cases.push(bad);
    let mut bad = base.clone();
    bad.paid_mana.push(mana(ManaKind::White, 1));
    cases.push(bad);
    let mut bad = base.clone();
    bad.targets.clear();
    cases.push(bad);
    let mut bad = base.clone();
    bad.targets[0].targets.push(Target::Player(PlayerId(1)));
    cases.push(bad);
    let mut bad = base.clone();
    bad.targets[0].targets = vec![Target::Object(ObjectId::from_parts(u32::MAX, 1))];
    cases.push(bad);
    let mut bad = base.clone();
    bad.modes = vec![ModeId(99)];
    cases.push(bad);
    let mut bad = base.clone();
    bad.x = Some(2_i64.into());
    cases.push(bad);
    let mut bad = base.clone();
    bad.targets[0].divisions = vec![3];
    cases.push(bad);
    let mut bad = base.clone();
    bad.targets.push(bad.targets[0].clone());
    cases.push(bad);
    let mut bad = base.clone();
    bad.targets[0].group_id = 0;
    cases.push(bad);
    let mut bad = base;
    bad.printed_cost_option = usize::MAX;
    cases.push(bad);
    for recipe in cases {
        let mut draft = source.begin_position_edit().unwrap();
        let before = draft.engine().serialization_record();
        assert!(
            draft
                .apply(
                    0,
                    &[
                        PositionEdit::Life {
                            player: PlayerId(1),
                            value: 1_i64.into()
                        },
                        PositionEdit::ConstructSpell(recipe)
                    ]
                )
                .is_err()
        );
        assert_eq!(draft.revision(), 0);
        assert_eq!(draft.engine().serialization_record(), before);
    }
}

#[test]
fn divided_spell_checks_total_and_distinct_targets_before_resolving() {
    let source = source();
    let mut spell = recipe(&source, "Editor Division");
    spell.paid_mana = vec![mana(ManaKind::Red, 5)];
    spell.targets[0].targets = vec![Target::Player(PlayerId(1)), Target::Player(PlayerId(2))];
    spell.targets[0].divisions = vec![1, 3];
    let mut draft = source.begin_position_edit().unwrap();
    draft
        .apply(0, &[PositionEdit::ConstructSpell(spell.clone())])
        .unwrap();
    let resolved = resolve_and_restore(&draft);
    assert_eq!(resolved.player(PlayerId(1)).unwrap().life, 19_i64.into());
    assert_eq!(resolved.player(PlayerId(2)).unwrap().life, 17_i64.into());
    for division in [
        vec![],
        vec![1],
        vec![0, 4],
        vec![-1, 5],
        vec![1, 2],
        vec![2, 3],
        vec![i64::MAX, i64::MAX],
    ] {
        let mut invalid = spell.clone();
        invalid.targets[0].divisions = division;
        let mut draft = source.begin_position_edit().unwrap();
        assert_eq!(
            draft.apply(0, &[PositionEdit::ConstructSpell(invalid)]),
            Err(PositionEditError::InvalidSpellChoices)
        );
        assert_eq!(draft.revision(), 0);
    }
    spell.targets[0].targets[1] = spell.targets[0].targets[0];
    let mut draft = source.begin_position_edit().unwrap();
    assert_eq!(
        draft.apply(0, &[PositionEdit::ConstructSpell(spell)]),
        Err(PositionEditError::InvalidSpellChoices)
    );
}

#[test]
fn absent_cost_land_and_additional_cost_refuse_but_explicit_zero_resolves() {
    let source = source();
    for name in ["Editor Absent", "Editor Land", "Editor Sacrifice"] {
        let mut draft = source.begin_position_edit().unwrap();
        assert_eq!(
            draft.apply(0, &[PositionEdit::ConstructSpell(recipe(&source, name))]),
            Err(PositionEditError::UnsupportedSpellConstruction)
        );
        assert_eq!(draft.revision(), 0);
    }
    let mut spell = recipe(&source, "Editor Zero");
    spell.paid_mana.clear();
    let mut draft = source.begin_position_edit().unwrap();
    draft
        .apply(0, &[PositionEdit::ConstructSpell(spell)])
        .unwrap();
    assert_eq!(
        resolve_and_restore(&draft)
            .player(PlayerId(2))
            .unwrap()
            .life,
        23_i64.into()
    );
}

#[test]
fn a_constructed_counter_cannot_target_its_own_allocated_identity() {
    let source = source();
    let mut draft = source.begin_position_edit().unwrap();
    let own_id = draft
        .engine()
        .state
        .objects()
        .next_ids_with_limit(1, crate::game::MAXIMUM_LIVE_ARENA_ENTRIES)
        .unwrap()[0];
    let mut spell = recipe(&source, "Editor Counter");
    spell.paid_mana = vec![mana(ManaKind::Blue, 1)];
    spell.targets[0].targets = vec![Target::Object(own_id)];
    assert_eq!(
        draft.apply(0, &[PositionEdit::ConstructSpell(spell)]),
        Err(PositionEditError::InvalidSpellChoices)
    );
    assert_eq!(draft.revision(), 0);
}
