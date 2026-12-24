//! Return an Aura's enchanted creature when it dies.

use crate::{
    AbilityZone, CounterKind, EffectPrimitive, EffectSpec, PermanentType, TriggerEventKind,
    TriggerSubject, ZoneMoveDestination,
};

pub(crate) fn lower_trigger(spec: &crate::AbilitySpec) -> Option<vizier_rules::Program> {
    let trigger = spec.trigger.as_ref()?;
    if spec.kind != crate::AbilityKind::Triggered
        || trigger.event != TriggerEventKind::ZoneChange
        || trigger.subject != TriggerSubject::AttachedObject
        || trigger.from_zone != Some(AbilityZone::Battlefield)
        || trigger.to_zone != Some(AbilityZone::Graveyard)
        || trigger.object_filter
            != Some(crate::TargetSpecPredicate::PermanentTypes(vec![
                PermanentType::Creature,
            ]))
    {
        return None;
    }
    let [
        EffectSpec::Primitive(EffectPrimitive::MoveResolutionObject {
            object: 0,
            destination,
            entry,
        }),
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    let plus_one_counter = match entry {
        Some((CounterKind::PlusOnePlusOne, 1)) => true,
        None => false,
        Some(_) => return None,
    };
    let destination = match destination {
        ZoneMoveDestination::OwnerHand => {
            vizier_content_magic::attached_creature_return::Destination::OwnerHand
        }
        ZoneMoveDestination::OwnerRegion {
            region: vizier_rules::RegionKind::Battlefield,
            placement: crate::ZoneMovePlacement::Top,
        } => vizier_content_magic::attached_creature_return::Destination::OwnerBattlefield,
        ZoneMoveDestination::SourceControllerBattlefield => {
            vizier_content_magic::attached_creature_return::Destination::SourceControllerBattlefield
        }
        ZoneMoveDestination::SourceControllerBattlefieldTapped
        | ZoneMoveDestination::OwnerBattlefieldTapped
        | ZoneMoveDestination::SharedRegion { .. }
        | ZoneMoveDestination::OwnerRegion { .. }
        | ZoneMoveDestination::PlayerRegion { .. } => return None,
    };
    if plus_one_counter
        && destination == vizier_content_magic::attached_creature_return::Destination::OwnerHand
    {
        return None;
    }
    if destination
        == vizier_content_magic::attached_creature_return::Destination::SourceControllerBattlefield
        && !plus_one_counter
    {
        return None;
    }
    Some(vizier_content_magic::attached_creature_return::program(
        destination,
        plus_one_counter,
    ))
}

#[cfg(test)]
pub(crate) mod tests {
    pub(crate) fn attached_creature_death_returns_to_the_named_owner_destination() {
        for (id, trigger) in [
            (
                "00000000-0000-4000-8000-00000000cafe",
                "When enchanted creature dies, return that card to its owner's hand.",
            ),
            (
                "00000000-0000-4000-8000-00000000caf1",
                "When enchanted creature dies, return that card to the battlefield under its owner's control.",
            ),
        ] {
            assert_compiles_and_renders(id, trigger);
        }
    }

    pub(crate) fn entry_counter_is_part_of_relocation_under_trigger_controller() {
        assert_compiles_and_renders(
            "00000000-0000-4000-8000-00000000caf2",
            "When enchanted creature dies, return that card to the battlefield under your control with a +1/+1 counter on it.",
        );
    }

    pub(crate) fn attached_creature_death_return_compiles_and_renders_without_identity() {
        assert_compiles_and_renders(
            "00000000-0000-4000-8000-00000000caf3",
            "When enchanted creature dies, return that card to the battlefield under its owner's control. Return this card to the battlefield attached to that creature at the beginning of the next end step.",
        );
    }

    fn assert_compiles_and_renders(id: &str, trigger: &str) {
        let ruleset = crate::default_ruleset().expect("ruleset");
        let text = format!("Enchant creature\n{trigger}");
        let source = serde_json::json!({
            "oracle_id": id,
            "name": "Generic Returning Creature Aura",
            "layout": "normal",
            "mana_cost": "{2}{B}",
            "type_line": "Enchantment — Aura",
            "keywords": ["Enchant"],
            "oracle_text": text,
        });
        let source = source.to_string();
        let compiled = crate::compile_oracle_fixture(&source, &ruleset)
            .expect("attached creature return compiles");
        let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).expect("evidence");
        let artifact =
            crate::compile_oracle_fixture_artifact(&source, &evidence).expect("cardpack");
        let pack = crate::load_cardpack(&artifact).expect("decode cardpack");
        let report = crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
            .render_card(pack.catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(
            report.plain_text(&pack.catalog).expect("rendered text"),
            text
        );
    }
}
