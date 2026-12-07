use super::*;

#[test]
fn development_extensions_retain_ids_and_replace_every_physical_copy() {
    let compiler = compiler();
    let initial = compiler.compile(Vec::new()).unwrap();
    let mut original_source = local(1);
    original_source.mana_cost = Some("{7}".into());
    let first = compiler
        .extend_oracle(&initial.bytes, vec![original_source])
        .unwrap();
    let mut changed = local(2);
    changed.oracle_text = Some("Draw two cards.".into());
    let second = compiler.extend_oracle(&first.bytes, vec![changed]).unwrap();
    let old = CardPack::from_artifact(&first.bytes).unwrap();
    let new = CardPack::from_artifact(&second.bytes).unwrap();
    assert!(new.catalog().extends_without_relinking(old.catalog()));
    let old_id = first.definitions[0].definition;
    let new_id = second
        .definitions
        .iter()
        .find(|d| d.local_id.revision == 2)
        .unwrap()
        .definition;
    let old_id = vizier_magic::DefinitionId::from_index(old_id);
    let new_id = vizier_magic::DefinitionId::from_index(new_id);
    let forest = old.id_for_name("Forest").unwrap();
    let card = |definition, zone| PuzzleCard {
        definition,
        owner: PlayerId(1),
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let engine = MagicEngine::new_puzzle(
        MatchId([42; 16]),
        [3; 32],
        old,
        &PuzzleSetup {
            life: [17, 21],
            cards: vec![
                card(old_id, ZoneKind::Hand),
                card(old_id, ZoneKind::Graveyard),
                card(old_id, ZoneKind::Hand),
                card(forest, ZoneKind::Library),
                card(forest, ZoneKind::Library),
                card(forest, ZoneKind::Library),
            ],
        },
    )
    .unwrap();
    let original = engine.serialization_record();
    let mut draft = engine.begin_position_edit().unwrap();
    draft
        .apply(
            0,
            &[
                vizier_magic::PositionEdit::Add {
                    definition: old_id,
                    owner: PlayerId(1),
                    destination: vizier_magic::EditorZone::Exile,
                    placement: vizier_magic::state::RegionPlacement::Top,
                },
                vizier_magic::PositionEdit::Sideboard {
                    player: PlayerId(1),
                    cards: vec![vizier_magic::EditorSideboardCard::Add(old_id)],
                },
            ],
        )
        .unwrap();
    let mut migrated = draft
        .replace_definitions(1, new.clone(), &[(old_id, new_id)], MatchId([43; 16]))
        .unwrap();
    assert!(
        draft
            .replace_definitions(0, new.clone(), &[(old_id, new_id)], MatchId([44; 16]))
            .is_err()
    );
    let physical = migrated.state().serialization_record();
    assert_eq!(
        physical
            .components
            .iter()
            .filter(|(_, c)| c.definition == new_id)
            .count(),
        5
    );
    assert!(
        !physical
            .components
            .iter()
            .any(|(_, c)| c.definition == old_id)
    );
    assert_eq!(engine.serialization_record(), original);
    for (id, before) in draft.engine().state().active_objects() {
        let after = migrated.state().active_object(id).unwrap();
        assert_eq!(before.location, after.location);
        assert_eq!(before.role, after.role);
        let def = before
            .representation
            .card_like()
            .unwrap()
            .card_definition()
            .unwrap();
        assert_eq!(
            after.representation.card_like().unwrap().card_definition(),
            Some(if def == old_id { new_id } else { def })
        );
    }
    let context = migrated.state().active_flow_context().unwrap();
    let hand = context.location(ZoneKind::Hand, Some(PlayerId(1))).unwrap();
    let object = migrated
        .state()
        .active_objects()
        .find(|(_, o)| o.location == hand)
        .unwrap()
        .0;
    submit(
        &mut migrated,
        1,
        PlayerId(1),
        MagicCommand::CastSpell { object },
    );
    for sequence in 2..=3 {
        let PriorityState::Window { holder, .. } = migrated
            .state()
            .active_flow_context()
            .unwrap()
            .flow()
            .priority
        else {
            panic!("priority")
        };
        submit(&mut migrated, sequence, holder, MagicCommand::PassPriority);
    }
    assert_eq!(
        migrated
            .state()
            .active_objects()
            .filter(|(_, o)| o.location == hand)
            .count(),
        3
    );
    MagicEngine::from_serialization_record(new, migrated.serialization_record()).unwrap();
    assert!(
        compiler
            .extend_oracle(&first.bytes, vec![local(1)])
            .is_err()
    );
    let relinked = compiler.compile(vec![local(2)]).unwrap();
    assert!(
        draft
            .replace_definitions(
                1,
                CardPack::from_artifact(&relinked.bytes).unwrap(),
                &[(old_id, new_id)],
                MatchId([44; 16])
            )
            .is_err()
    );
    assert_eq!(engine.serialization_record(), original);
}

#[test]
fn appended_token_programs_keep_parent_token_ids() {
    let compiler = compiler();
    let mut source = local(1);
    source.oracle_text = Some("Create a 1/1 green Saproling creature token.".into());
    let first = compiler
        .extend_oracle(&compiler.compile(Vec::new()).unwrap().bytes, vec![source])
        .unwrap();
    let mut source = local(2);
    source.oracle_text = Some("Create a 1/1 white Soldier creature token.".into());
    let second = compiler.extend_oracle(&first.bytes, vec![source]).unwrap();
    let old = CardPack::from_artifact(&first.bytes).unwrap();
    let new = CardPack::from_artifact(&second.bytes).unwrap();
    assert!(new.catalog().extends_without_relinking(old.catalog()));
    assert!(new.catalog().tokens.len() > old.catalog().tokens.len());
}
