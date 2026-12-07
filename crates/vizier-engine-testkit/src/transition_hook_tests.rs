use std::cell::RefCell;

use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stage {
    Replace,
    Capture,
    Expand,
}

struct HookState {
    state: ReferenceZoneState,
    calls: RefCell<Vec<Stage>>,
    reject_at: Option<Stage>,
    missing_placement: bool,
}

impl HookState {
    fn enter(&self, stage: Stage) -> Result<(), ZoneChangeFailure> {
        self.calls.borrow_mut().push(stage);
        if self.reject_at == Some(stage) {
            return Err(ZoneChangeFailure::TransitionMismatch);
        }
        Ok(())
    }
}

impl ZoneChangeState for HookState {
    type Request = ReferenceRequest;
    type Transition = ReferenceTransition;
    type Error = ZoneChangeFailure;

    fn object_game(&self, object: ObjectId) -> Option<GameInstanceId> {
        self.state.object_game(object)
    }

    fn last_known_count(&self) -> usize {
        self.state.last_known_count()
    }

    fn membership(
        &self,
        game: GameInstanceId,
        location: ObjectLocation,
    ) -> Result<(RegionOrder, Vec<ObjectId>), ZoneChangeFailure> {
        self.state.membership(game, location)
    }
}

impl ZoneChangeRules<()> for HookState {
    fn replace_request<'a>(
        &self,
        request: &'a ReferenceRequest,
    ) -> Result<Cow<'a, ReferenceRequest>, ZoneChangeFailure> {
        self.enter(Stage::Replace)?;
        let mut replaced = request.clone();
        if let Some((_, destination, _)) = &mut replaced.destination {
            *destination = location(0);
        }
        Ok(Cow::Owned(replaced))
    }

    fn build_transition(
        &self,
        context: &(),
        request: &ReferenceRequest,
        last_known: LastKnownId,
    ) -> Result<(ReferenceTransition, Vec<RegionPlacement>), ZoneChangeFailure> {
        self.enter(Stage::Capture)?;
        self.state.build_transition(context, request, last_known)
    }

    fn expand_departures(
        &self,
        (): &(),
        pending: &mut [(ReferenceTransition, Vec<RegionPlacement>)],
    ) -> Result<(), ZoneChangeFailure> {
        self.enter(Stage::Expand)?;
        let (transition, placements) = &mut pending[0];
        let mut extra = transition.successors[0].clone();
        extra.object.object = ObjectId::from_parts(99, 1);
        transition.successors.push(extra);
        if !self.missing_placement {
            placements.push(placements[0]);
        }
        Ok(())
    }
}

fn hook_fixture() -> (HookState, Vec<ReferenceRequest>) {
    let (state, requests) = fixture(RegionOrder::TopAtEnd);
    (
        HookState {
            state,
            calls: RefCell::new(Vec::new()),
            reject_at: None,
            missing_placement: false,
        },
        requests,
    )
}

#[test]
fn replacements_precede_capture_and_expansion_precedes_placement() {
    let (state, requests) = hook_fixture();
    let before = state.state.clone();
    let plan = propose_zone_changes(&state, &(), &requests).unwrap();
    assert_eq!(
        *state.calls.borrow(),
        [
            Stage::Replace,
            Stage::Capture,
            Stage::Replace,
            Stage::Capture,
            Stage::Expand
        ]
    );
    let successors = plan
        .transitions
        .iter()
        .flat_map(|transition| &transition.successors)
        .collect::<Vec<_>>();
    assert_eq!(successors.len(), 3);
    for (successor, index) in successors.iter().zip(1..=3) {
        assert_eq!(
            successor.position,
            ZonePosition {
                location: location(0),
                index
            }
        );
    }
    assert_eq!(state.state, before);
}

#[test]
fn hook_failures_and_incomplete_expansion_refuse_the_entire_plan() {
    for stage in [Stage::Replace, Stage::Capture, Stage::Expand] {
        let (mut state, requests) = hook_fixture();
        state.reject_at = Some(stage);
        let before = state.state.clone();
        assert_eq!(
            propose_zone_changes(&state, &(), &requests),
            Err(ZoneChangeFailure::TransitionMismatch)
        );
        assert_eq!(state.calls.borrow().last(), Some(&stage));
        assert_eq!(state.state, before);
    }
    let (mut state, requests) = hook_fixture();
    state.missing_placement = true;
    assert_eq!(
        propose_zone_changes(&state, &(), &requests),
        Err(ZoneChangeFailure::TransitionMismatch)
    );
}

#[test]
fn all_sources_are_validated_before_any_hook_runs() {
    let (state, mut requests) = hook_fixture();
    requests[1].object = ObjectId::from_parts(1, 2);
    assert_eq!(
        propose_zone_changes(&state, &(), &requests),
        Err(ZoneChangeFailure::UnknownObject)
    );
    assert!(state.calls.borrow().is_empty());
    requests[1] = requests[0].clone();
    assert_eq!(
        propose_zone_changes(&state, &(), &requests),
        Err(ZoneChangeFailure::DuplicateObject)
    );
    assert!(state.calls.borrow().is_empty());
}
