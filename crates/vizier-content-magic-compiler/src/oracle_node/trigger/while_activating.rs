//! An event qualified by a player's activation (rules 602.2b and 702.167).
use super::{
    Lowered, Lowering, NodeCapability, NodeTrigger, TYPE, ZoneChangeReasonFilter, ir, is_source,
    zone_change,
};

pub(super) fn lower(
    lowering: &mut Lowering,
    event: &ir::EventSpec,
    observed: &ir::EventSpec,
    players: &ir::PlayerSet,
    abilities: &ir::ObjectFilter,
) -> Lowered<NodeTrigger> {
    if lowering.battlefield_only()
        && matches!(
            players,
            ir::PlayerSet::One(ir::PlayerRef::AbilityController)
        )
        && matches!(
            abilities,
            ir::ObjectFilter::OnStack(ir::StackTrait::Keyword(ir::AbilityKeyword::Craft))
        )
        && let ir::EventSpec::ZoneChange {
            objects,
            from: Some(ir::EventZone::Battlefield),
            to: ir::EventZone::Exile,
        } = observed
        && is_source(objects)
    {
        let mut trigger = zone_change(
            lowering,
            observed,
            Some(&ir::EventZone::Battlefield),
            &ir::EventZone::Exile,
        )?;
        trigger.spec.zone_change_reason = ZoneChangeReasonFilter::WhileControllerActivatesCraft;
        return Ok(trigger);
    }
    Err(lowering.refuse(
        TYPE,
        event,
        NodeCapability::Engine("event during an activation"),
    ))
}

#[cfg(test)]
mod tests {
    use super::super::lower_event;
    use super::*;
    use crate::{AbilityZone, TriggerSubject};

    #[test]
    fn craft_and_death_remain_distinct_source_events() {
        let event: ir::EventSpec = serde_json::from_str(
            r#"{"AnyOf":[
            {"WhileActivating":{
                "players":{"kind":"One","args":{"kind":"AbilityController"}},
                "abilities":{"kind":"OnStack","args":{"Keyword":"Craft"}},
                "event":{"ZoneChange":{
                    "objects":{"kind":"SameObject","args":{"kind":"Source"}},
                    "from":"Battlefield","to":"Exile"
                }}
            }},
            {"ZoneChange":{
                "objects":{"kind":"SameObject","args":{"kind":"Source"}},
                "from":"Battlefield","to":"Graveyard"
            }}
        ]}"#,
        )
        .unwrap();
        let trigger = lower_event(&mut Lowering::default(), &event).unwrap();
        let [death] = trigger.alternatives.as_slice() else {
            panic!("expected the independent death trigger");
        };
        for spec in [&trigger.spec, death] {
            assert_eq!(spec.subject, TriggerSubject::Source);
            assert_eq!(spec.from_zone, Some(AbilityZone::Battlefield));
        }
        assert_eq!(trigger.spec.to_zone, Some(AbilityZone::Exile));
        assert_eq!(
            trigger.spec.zone_change_reason,
            ZoneChangeReasonFilter::WhileControllerActivatesCraft
        );
        assert_eq!(death.to_zone, Some(AbilityZone::Graveyard));
        assert_eq!(death.zone_change_reason, ZoneChangeReasonFilter::Any);

        let original = serde_json::to_value(event).unwrap();
        for (path, wrong) in [
            (
                "/AnyOf/0/WhileActivating/abilities/args/Keyword",
                serde_json::json!("Equip"),
            ),
            (
                "/AnyOf/0/WhileActivating/players",
                serde_json::json!({"kind":"All"}),
            ),
            (
                "/AnyOf/0/WhileActivating/event/ZoneChange/from",
                serde_json::json!("Graveyard"),
            ),
            (
                "/AnyOf/0/WhileActivating/event/ZoneChange/to",
                serde_json::json!("Hand"),
            ),
            (
                "/AnyOf/0/WhileActivating/event/ZoneChange/objects",
                serde_json::json!({"kind":"Any"}),
            ),
        ] {
            let mut other = original.clone();
            *other.pointer_mut(path).unwrap() = wrong;
            let changed = serde_json::from_value(other).unwrap();
            assert!(
                lower_event(&mut Lowering::default(), &changed).is_err(),
                "{path}"
            );
        }
    }
}
