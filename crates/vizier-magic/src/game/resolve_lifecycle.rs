use super::{MagicEngine, MagicEventKind};
use vizier_core::ObjectId;

pub(in crate::game) fn resolving_mutations(
    engine: &MagicEngine,
    object: ObjectId,
) -> Vec<MagicEventKind> {
    (!engine.rules_query().is_resolving_object(object))
        .then(|| start_resolving(engine, object))
        .into_iter()
        .collect()
}

pub(in crate::game) fn start_resolving(engine: &MagicEngine, object: ObjectId) -> MagicEventKind {
    MagicEventKind::StackResolvingChanged {
        game: engine.state.active_game_id(),
        flow: engine.active_flow_id(),
        before: None,
        after: Some(object),
        observed_start: None,
        observed_draw_floor: None,
        illegal_slots: super::super::resolution_evaluation::settled::illegal_slots(
            engine.rules_query(),
            object,
        ),
    }
}

pub(in crate::game) fn stop_resolving(engine: &MagicEngine, object: ObjectId) -> MagicEventKind {
    MagicEventKind::StackResolvingChanged {
        game: engine.state.active_game_id(),
        flow: engine.active_flow_id(),
        before: Some(object),
        after: None,
        observed_start: None,
        observed_draw_floor: None,
        illegal_slots: Vec::new(),
    }
}
