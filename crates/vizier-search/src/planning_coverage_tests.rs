use super::*;

#[derive(Clone)]
struct PolicySubset(PlanningPosition, bool);

impl SearchPosition for PolicySubset {
    type Action = usize;
    type Observation = i32;
    type Error = ();

    fn actor(&self) -> PlayerId {
        self.0.actor()
    }
    fn terminal_score(&self, viewer: PlayerId) -> Option<SearchScore> {
        self.0.terminal_score(viewer)
    }
    fn observe(&self, viewer: PlayerId) -> i32 {
        self.0.observe(viewer)
    }
    fn transposition_key(&self) -> Hash256 {
        self.0.transposition_key()
    }
    fn information_key(&self, viewer: PlayerId) -> Hash256 {
        self.0.information_key(viewer)
    }
    fn planning_cycle_key(&self) -> Option<Hash256> {
        Some(self.0.transposition_key())
    }
    fn requires_horizon_completion(&self) -> bool {
        self.0.requires_horizon_completion()
    }
    fn legal_actions(&self, limit: usize) -> Result<SearchActions<usize>, ()> {
        let mut available = self.0.legal_actions(limit)?;
        if self.0.current == 1 {
            let before = available.actions.len();
            available.actions.retain(|action| *action != 2);
            available.complete &= available.actions.len() == before;
        }
        if self.1 {
            available.complete = true;
            available.enumeration_complete = false;
        }
        Ok(available)
    }
    fn fork_after(&self, action: &usize, budget: u32) -> Result<SearchTransition<Self>, ()> {
        Ok(match self.0.fork_after(action, budget)? {
            SearchTransition::Complete {
                position,
                work_used,
                horizon_cost,
            } => SearchTransition::Complete {
                position: Self(position, self.1),
                work_used,
                horizon_cost,
            },
            SearchTransition::WorkLimit { work_used } => SearchTransition::WorkLimit { work_used },
            SearchTransition::Illegal { work_used } => SearchTransition::Illegal { work_used },
        })
    }
}

#[test]
fn exhausted_policy_cycle_does_not_abort_a_scored_progress_alternative() {
    for actor in [PlayerId(1), PlayerId(2)] {
        for table_entries in [0, 256] {
            let mut deadend = step(999, true, &[(0, 0), (2, 1)]);
            deadend.actor = actor;
            let root = PolicySubset(
                graph(vec![
                    step(0, false, &[(1, 0), (3, 1)]),
                    deadend,
                    step(100, false, &[]), // Deliberately excluded, never a rules claim.
                    step(20, false, &[]),
                ]),
                false,
            );
            let limits = SearchLimits {
                table_entries,
                ..limits()
            };
            let result = minimax(&root, &Value, PlayerId(1), limits).unwrap();
            assert_eq!(result.completed_depth, 1);
            assert_eq!(result.action, Some(3));
            assert_eq!(result.score, Some(SearchScore::heuristic(20)));
            assert!(!result.interrupted);
            assert!(result.truncated_actions);
            let belief = belief_minimax(&[root], &Value, PlayerId(1), limits).unwrap();
            assert_eq!(belief.action, Some(3));
            assert_eq!(belief.excluded_actions, vec![1]);
            assert!(belief.truncated_actions && !belief.interrupted);
        }
    }
}

#[test]
fn exhausted_policy_root_reports_cycles_without_game_score() {
    let mut inner = graph(vec![
        step(0, false, &[]),
        step(999, true, &[(1, 0), (2, 1)]),
        step(100, false, &[]),
    ]);
    inner.current = 1;
    let root = PolicySubset(inner, false);
    let offered = root.legal_actions(8).unwrap();
    assert!(!offered.complete && offered.enumeration_complete);
    let report = minimax(&root, &Value, PlayerId(1), limits()).unwrap();
    assert!(report.no_progress && report.truncated_actions && !report.interrupted);
    assert!(report.score.is_none() && report.action.is_none());
    let belief = belief_minimax(&[root], &Value, PlayerId(1), limits()).unwrap();
    assert!(belief.no_progress && belief.truncated_actions && !belief.interrupted);
    assert!(belief.action.is_none() && belief.candidates.is_empty());
    assert_eq!(belief.excluded_actions, vec![1]);
}

#[test]
fn unknown_minimizing_prefix_still_interrupts_instead_of_excluding_its_option() {
    let mut opponent = step(999, true, &[(1, 0), (2, 1)]);
    opponent.actor = PlayerId(2);
    let root = PolicySubset(
        graph(vec![
            step(0, false, &[(1, 1)]),
            opponent,
            step(-100, false, &[]),
        ]),
        false,
    );
    let limits = SearchLimits {
        actions_per_node: 1,
        ..limits()
    };
    let report = minimax(&root, &Value, PlayerId(1), limits).unwrap();
    assert!(report.interrupted && report.truncated_actions && !report.no_progress);
    assert_eq!(report.completed_depth, 0);
    assert!(report.score.is_none());
    let belief = belief_minimax(&[root], &Value, PlayerId(1), limits).unwrap();
    assert!(belief.interrupted && belief.truncated_actions && !belief.no_progress);
    assert_eq!(belief.completed_depth, 0);
    assert!(belief.candidates.is_empty() && belief.excluded_actions.is_empty());
}

#[test]
fn full_action_claim_requires_exhausted_enumeration() {
    let root = PolicySubset(
        graph(vec![step(0, false, &[(1, 1)]), step(10, false, &[])]),
        true,
    );
    assert!(matches!(
        minimax(&root, &Value, PlayerId(1), limits()),
        Err(SearchError::ActionCoverageViolation)
    ));
    assert!(matches!(
        belief_minimax(&[root], &Value, PlayerId(1), limits()),
        Err(SearchError::ActionCoverageViolation)
    ));
}
