//! Every subsequent controller may continue looking at the same exile incarnation.
use crate::game::{EngineFault, query::RulesQuery};
use crate::state::{
    EffectKind, MagicEventKind, ObjectReference, RulesSource, TypedValue, ZoneKind,
};

pub(in crate::game) fn next_grant(
    state: &crate::state::MagicState,
    pack: &crate::CardPack,
    rules: &crate::state::CharacteristicRules,
) -> Result<Option<MagicEventKind>, EngineFault> {
    let tag = super::HIDEAWAY;
    for (_, effect) in state.active_effects() {
        let EffectKind::Query(permission) = &effect.kind else {
            continue;
        };
        if permission.query != tag {
            continue;
        }
        if state
            .instances
            .get(effect.game)
            .is_none_or(|game| game.status != crate::state::GameInstanceStatus::Running)
        {
            continue;
        }
        let address = crate::state::FlowAddress {
            game: effect.game,
            flow: effect.flow.unwrap_or(state.active_flow_address().flow),
        };
        let query = RulesQuery::for_flow(state, address, pack, rules)
            .map_err(|_| EngineFault::InvalidInFlightCursor)?;
        let RulesSource::Object(ObjectReference::Live(source)) = effect.source else {
            continue;
        };
        let [
            TypedValue::Object(ObjectReference::Live(card)),
            TypedValue::Integer(_),
        ] = effect.captured.as_slice()
        else {
            continue;
        };
        if query
            .object(*card)
            .is_none_or(|object| object.location != query.location(ZoneKind::Exile, None))
        {
            continue;
        }
        let Some(controller) = query
            .current_characteristics(source)
            .map_err(|_| EngineFault::Characteristics)?
            .controller
        else {
            continue;
        };
        if query.object_knowledge(controller, *card).0 == crate::state::KnowledgeMask::ALL.0 {
            continue;
        }
        return crate::game::knowledge::objects_mutation(
            query,
            &RulesSource::Rule(tag),
            controller,
            &[*card],
        );
    }
    Ok(None)
}
