use super::*;

#[test]
fn magic_zone_moves_meet_the_kernel_contract_and_replay() {
    let pack = CardPack::from_json_lines(CARDS).expect("pack");
    let mut state = new_state();
    let hand = region(&state, ZoneKind::Hand, Some(PlayerId(1)));
    let graveyard = region(&state, ZoneKind::Graveyard, Some(PlayerId(1)));
    let first = add_card(&mut state, &pack, PlayerId(1), hand);
    let second = add_card(&mut state, &pack, PlayerId(1), hand);
    let requests = [first, second].map(|object| {
        ZoneChangeRequest::move_to(
            object,
            state.root_game,
            graveyard,
            RegionPlacement::Top,
            ObjectRole::ZoneCard,
        )
    });
    let rules = CharacteristicRules::default();
    let context = ZoneChangeContext {
        catalog: pack.catalog(),
        characteristic_rules: &rules,
    };
    let before = state.clone();
    vizier_engine_testkit::transition::check_zone_change_contract(&state, &context, &requests);
    let plan = propose_zone_changes(&state, &context, &requests).expect("proposal");
    assert_eq!(state.canonical_hash(), before.canonical_hash());
    assert_eq!(state.last_known.len(), before.last_known.len());
    assert_eq!(plan.transitions[0].successors[0].to.index, 0);
    assert_eq!(plan.transitions[1].successors[0].to.index, 1);
    let event = zone_event(&state, plan);
    let mut replay = before;
    apply_committed_event(&mut state, &event).expect("commit");
    apply_committed_event(&mut replay, &event).expect("replay");
    assert_eq!(state.canonical_hash(), replay.canonical_hash());
    assert!(state.objects().get(first).is_none());
    assert!(state.objects().get(second).is_none());
    state.validate().expect("valid committed state");
}
