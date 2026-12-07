//! Return an Aura's enchanted creature when it dies.

use crate::{
    AbilityAst, AbilityZone, CounterKind, EffectPrimitive, EffectSpec, PermanentType,
    TriggerControllerScope, TriggerEventKind, TriggerSpec, TriggerSubject, ZoneChangeReasonFilter,
    ZoneMoveDestination,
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

pub(crate) fn trigger(
    destination: ZoneMoveDestination,
    entry: Option<(CounterKind, u16)>,
) -> AbilityAst {
    crate::ability_spec::trigger_ast(
        TriggerSpec {
            event: TriggerEventKind::ZoneChange,
            step: None,
            additional_events: Vec::new(),
            source_tap_condition: crate::SourceTapCondition::Any,
            activation_cost_filter: crate::TriggerActivationCostFilter::Any,
            activation_kind_filter: crate::TriggerActivationKindFilter::Any,
            observation_condition: None,
            intervening_condition: None,
            from_zone: Some(AbilityZone::Battlefield),
            to_zone: Some(AbilityZone::Graveyard),
            zone_change_reason: ZoneChangeReasonFilter::Any,
            object_filter: Some(crate::TargetSpecPredicate::PermanentTypes(vec![
                PermanentType::Creature,
            ])),
            controller_scope: TriggerControllerScope::Any,
            exclude_source: false,
            subject: TriggerSubject::AttachedObject,
            resolution_payment: None,
            resolution_sacrifice: None,
        },
        vec![EffectSpec::Primitive(
            EffectPrimitive::MoveResolutionObject {
                object: 0,
                destination,
                entry,
            },
        )],
    )
}

pub(crate) fn delayed_aura_return() -> (AbilityAst, &'static str, &'static str) {
    let mut ast = trigger(
        ZoneMoveDestination::OwnerRegion {
            region: vizier_rules::RegionKind::Battlefield,
            placement: crate::ZoneMovePlacement::Top,
        },
        None,
    );
    if let AbilityAst::TriggeredEffects { effects, .. } = &mut ast {
        effects.push(EffectSpec::ScheduleEffect {
            boundary: vizier_rules::ScheduleBoundaryKind::any(vizier_rules::ScheduleStep::End),
            unless_paid: None,
            effect: crate::ScheduledPayload::Resolve(Box::new(EffectSpec::AuraReturn(
                vizier_rules::AttachedAuraReturnKind::SourceAuraToBattlefieldAttached,
            ))),
        });
    }
    (
        ast,
        "trigger.attached_creature_and_aura_return_next_end_step",
        "trigger.attached_creature_and_aura_return_next_end_step",
    )
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn attached_creature_death_returns_to_the_named_owner_destination() {
        let cases = [
            (
                "When enchanted creature dies, return that card to its owner's hand.",
                ZoneMoveDestination::OwnerHand,
                None,
            ),
            (
                "When enchanted creature dies, return that card to the battlefield under its owner's control.",
                ZoneMoveDestination::OwnerRegion {
                    region: vizier_rules::RegionKind::Battlefield,
                    placement: crate::ZoneMovePlacement::Top,
                },
                None,
            ),
            (
                "When enchanted creature dies, return that card to the battlefield under your control with a +1/+1 counter on it.",
                ZoneMoveDestination::SourceControllerBattlefield,
                Some((CounterKind::PlusOnePlusOne, 1)),
            ),
        ];
        for (text, destination, entry) in cases {
            let ability = crate::compiler_aura::compile_attached_fixture("creature", text);
            let ast = ability.ast;
            assert!(matches!(
                ast,
                AbilityAst::TriggeredEffects { trigger, effects, .. }
                    if trigger.subject == TriggerSubject::AttachedObject
                        && trigger.event == TriggerEventKind::ZoneChange
                        && trigger.from_zone == Some(AbilityZone::Battlefield)
                        && trigger.to_zone == Some(AbilityZone::Graveyard)
                        && trigger.object_filter == Some(crate::TargetSpecPredicate::PermanentTypes(vec![PermanentType::Creature]))
                        && effects == [EffectSpec::Primitive(EffectPrimitive::MoveResolutionObject {
                            object: 0,
                            destination,
                            entry,
                        })]
            ));
        }
    }

    pub(crate) fn entry_counter_is_part_of_relocation_under_trigger_controller() {
        let ast = trigger(
            ZoneMoveDestination::SourceControllerBattlefield,
            Some((CounterKind::PlusOnePlusOne, 1)),
        );
        let program = lower_trigger(&crate::AbilitySpec::from_ast(&ast)).expect("lowering");
        assert_eq!(
            program,
            vizier_content_magic::return_with_counter::controlled_program(
                CounterKind::PlusOnePlusOne,
                1,
                true
            )
        );
        assert_ne!(
            program,
            vizier_content_magic::return_with_counter::program(CounterKind::PlusOnePlusOne, 1)
        );
    }

    pub(crate) fn attached_creature_death_return_compiles_and_renders_without_identity() {
        let cases = [
            (
                "00000000-0000-4000-8000-00000000caf3",
                "When enchanted creature dies, return that card to the battlefield under its owner's control. Return this card to the battlefield attached to that creature at the beginning of the next end step.",
            ),
            (
                "00000000-0000-4000-8000-00000000cafe",
                "When enchanted creature dies, return that card to its owner's hand.",
            ),
            (
                "00000000-0000-4000-8000-00000000caf1",
                "When enchanted creature dies, return that card to the battlefield under its owner's control.",
            ),
            (
                "00000000-0000-4000-8000-00000000caf2",
                "When enchanted creature dies, return that card to the battlefield under your control with a +1/+1 counter on it.",
            ),
        ];
        let ruleset = crate::default_ruleset().expect("ruleset");
        for (id, trigger) in cases {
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
            let evidence =
                crate::draft_evidence(std::slice::from_ref(&compiled)).expect("evidence");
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
            if text.contains("next end step") {
                let mut changed = pack.catalog.clone();
                let payload = changed
                    .abilities
                    .iter_mut()
                    .find(|ability| {
                        ability
                            .link
                            .is_some_and(|link| link.role == crate::AbilityLinkRole::Pair)
                    })
                    .unwrap();
                payload.trigger.as_mut().unwrap().step = Some(crate::TriggerStep::Upkeep);
                let report = crate::RulesTextRenderer::new(&changed, crate::ReminderPolicy::None)
                    .render_card(changed.cards[0].id);
                assert!(!report.is_complete());
            }
        }
    }
}
