use super::*;

#[test]
fn dropping_first_candidate_does_not_install_a_baseline() {
    let (base, fold, mut session) = initial();
    let view = root(&base, &fold, false, false);
    let boundary = PlayerViewHistoryBoundary::from_view(&view, 1);
    let prepared = session
        .prepare(view, 1, boundary, bootstrap(&fold), Summary::Recover)
        .unwrap();
    assert!(prepared.view().history_admission().is_some());
    drop(prepared);
    assert!(session.committed().is_none());
    assert!(session.admitted().is_none());
    assert_eq!(session.last_delivery(), 0);
}

#[test]
fn rejected_consumer_can_retry_the_same_delivery_without_double_counting() {
    let (base, fold, mut session) = initial();
    admit(
        &mut session,
        root(&base, &fold, false, false),
        1,
        bootstrap(&fold),
        Summary::Recover,
    );
    let delta = draw(&fold);
    let advanced = applied(&fold, &delta);
    let evidence = Evidence {
        committed: vec![delta],
        ..Evidence::default()
    };
    let candidate = root(&base, &advanced, false, false);
    let boundary = PlayerViewHistoryBoundary::from_view(&candidate, 2);
    let prepared = session
        .prepare(
            candidate.clone(),
            2,
            boundary,
            evidence.clone(),
            Summary::Recover,
        )
        .unwrap();
    assert_eq!(
        prepared.view().history_admission().unwrap().effective(),
        &advanced
    );
    assert!(!prepared.view().recipient().graph().rules_history.is_empty());
    drop(prepared);
    assert_eq!(session.committed(), Some(&fold));
    assert_eq!(session.last_delivery(), 1);
    assert!(session.admitted().is_none());
    let accepted = session
        .prepare(candidate, 2, boundary, evidence, Summary::Recover)
        .unwrap()
        .commit();
    assert_eq!(session.committed(), Some(&advanced));
    assert_eq!(session.last_delivery(), 2);
    assert_eq!(accepted.history_admission(), session.admitted());
}

#[test]
fn committing_a_pending_candidate_never_commits_its_overlay() {
    let (base, fold, mut session) = initial();
    let prefix = draw(&fold);
    let effective = applied(&fold, &prefix);
    let evidence = Evidence {
        pending: Some(prefix),
        ..bootstrap(&fold)
    };
    let candidate = root(&base, &effective, true, false);
    let boundary = PlayerViewHistoryBoundary::from_view(&candidate, 1);
    let accepted = session
        .prepare(candidate, 1, boundary, evidence, Summary::Recover)
        .unwrap()
        .commit();
    assert_eq!(
        accepted.history_admission().unwrap().effective(),
        &effective
    );
    assert_eq!(session.committed(), Some(&fold));
    admit(
        &mut session,
        root(&base, &fold, false, false),
        2,
        Evidence::default(),
        Summary::Recover,
    );
    assert_eq!(session.admitted().unwrap().effective(), &fold);
}
