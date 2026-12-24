use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, MAXIMUM_BOUNDED_ITEMS, Operation,
    Program, ProgramKind, RegionKind, Register, ValueType,
};

use crate::ability_spec::{AbilitySpec, EffectPlayer, EffectSpec};
use crate::{AbilityKind, ZoneMoveDestination, ZoneMovePlacement};

#[path = "compiler_ordered_zones_surveil_composed.rs"]
pub(crate) mod composed;
#[cfg(test)]
#[path = "compiler_surveil_entry.rs"]
pub(crate) mod entry;
#[cfg(test)]
#[path = "compiler_surveil_upkeep.rs"]
pub(crate) mod upkeep;

#[cfg(test)]
pub(crate) fn effect(count: u16) -> EffectSpec {
    EffectSpec::ReorderRegionTop {
        count,
        destination: Some(ZoneMoveDestination::PlayerRegion {
            region: RegionKind::Graveyard,
            player: EffectPlayer::AbilityController,
            placement: ZoneMovePlacement::Top,
        }),
    }
}

pub(crate) fn lower_effects(spec: &AbilitySpec) -> Option<Program> {
    if let [
        EffectSpec::Primitive(crate::EffectPrimitive::MoveTarget(movement)),
        surveil,
    ] = spec.effects.as_slice()
        && spec.targets.len() == 1
        && *movement == ZoneMoveDestination::OwnerHand.into()
    {
        let mut single = spec.clone();
        single.effects = vec![surveil.clone()];
        let mut tail = lower_effects(&single)?;
        let mut program = crate::compiler_effects::lower_direct_effect(
            &EffectSpec::Primitive(crate::EffectPrimitive::MoveTarget(movement.clone())),
            spec.kind,
            false,
        )?;
        let controller = program.parameters[1];
        let first = Register::new(11, ValueType::Region);
        let second = Register::new(12, ValueType::Region);
        let amount = Register::new(13, ValueType::Int);
        let EffectSpec::ReorderRegionTop { count, .. } = surveil else {
            return None;
        };
        tail.operations = operations(controller, first, second, amount, *count);
        program.operations.pop();
        program.operations.extend(tail.operations);
        program
            .required_capabilities
            .extend(tail.required_capabilities);
        return Some(program);
    }
    if let Some(program) = composed::lower_effects(spec) {
        return Some(program);
    }
    let [
        EffectSpec::ReorderRegionTop {
            count,
            destination:
                Some(ZoneMoveDestination::PlayerRegion {
                    region: RegionKind::Graveyard,
                    player: EffectPlayer::AbilityController,
                    placement: ZoneMovePlacement::Top,
                }),
        },
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    (1..=MAXIMUM_BOUNDED_ITEMS).contains(count).then_some(())?;
    let controller = Register::new(0, ValueType::Player);
    let library = Register::new(1, ValueType::Region);
    let graveyard = Register::new(2, ValueType::Region);
    let amount = Register::new(3, ValueType::Int);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: if spec.kind == AbilityKind::Triggered {
            ProgramKind::TriggerResolution
        } else {
            ProgramKind::Resolution
        },
        parameters: vec![controller],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::RegionQuery,
            Capability::CoreAction(ActionKind::InspectLibraryTop),
            Capability::CoreAction(ActionKind::ReorderRegionTop),
        ]),
        operations: operations(controller, library, graveyard, amount, *count),
    })
}

pub(crate) fn operations(
    controller: Register,
    library: Register,
    graveyard: Register,
    amount: Register,
    count: u16,
) -> Vec<Operation> {
    vec![
        Operation::ResolveRegion {
            out: library,
            kind: RegionKind::Library,
            owner: Some(controller),
        },
        Operation::ResolveRegion {
            out: graveyard,
            kind: RegionKind::Graveyard,
            owner: Some(controller),
        },
        Operation::ConstInt {
            out: amount,
            value: i64::from(count),
        },
        Operation::ApplyAction {
            kind: ActionKind::InspectLibraryTop,
            inputs: vec![controller, controller, amount],
            continuation_slot: None,
            item_bound: count,
        },
        Operation::ApplyAction {
            kind: ActionKind::ReorderRegionTop,
            inputs: vec![controller, library, amount, graveyard],
            continuation_slot: Some(0),
            item_bound: count,
        },
        Operation::Return,
    ]
}

#[cfg(test)]
pub(crate) fn assert_surveil_examples() {
    entry::assert_entry_surveil_contract();
    upkeep::assert_upkeep_surveil_contract();
    tests::oracle_surveil_spell_compiles();
    tests::oracle_surveil_activations_compile_and_render();
    composed::tests::assigned_primary_effects_keep_the_trailing_surveil();
}

#[cfg(test)]
mod tests {

    pub(super) fn oracle_surveil_spell_compiles() {
        let ruleset = crate::default_ruleset().expect("ruleset");
        let source = serde_json::json!({
            "oracle_id": "67bc4116-539e-4748-95e1-033df78173ec",
            "name": "Contingency Plan",
            "layout": "normal",
            "mana_cost": "{1}{U}",
            "type_line": "Sorcery",
            "oracle_text": "Surveil 5. (Look at the top five cards of your library, then put any number of them into your graveyard and the rest on top of your library in any order.)",
            "keywords": ["Surveil"]
        }).to_string();
        let compiled = crate::compile_json_line(&source, &ruleset).expect("surveil spell");
        // Node lowering emits the same program under the spell mechanic.
        assert_eq!(compiled.abilities[0].mechanic_id, "oracle.spell");
        assert!(crate::catalog_builder::display::is_node_lowered(
            &compiled.abilities[0]
        ));
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
            .expect("linked ruleset");
        let catalog = crate::build_catalog(vec![compiled], &linked).expect("catalog");
        let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        let rendered = report.plain_text(&catalog).expect("rendered text");
        assert_eq!(rendered, "Surveil 5.");
    }

    pub(super) fn oracle_surveil_activations_compile_and_render() {
        let ruleset = crate::default_ruleset().expect("ruleset");
        for (name, cost, oracle) in [
            ("Generic Starfish", "{1}{B}", "{T}: Surveil 1."),
            ("Generic Wizard", "{3}{U}", "{2}{U}: Surveil 1."),
        ] {
            let source = serde_json::json!({
                "oracle_id": "00000000-0000-4000-8000-00000000025a",
                "name": name,
                "layout": "normal",
                "mana_cost": cost,
                "type_line": "Creature — Wizard",
                "power": "1",
                "toughness": "2",
                "oracle_text": oracle,
                "keywords": ["Surveil"]
            })
            .to_string();
            let compiled = crate::compile_json_line(&source, &ruleset).expect("surveil activation");
            // Node lowering emits the same program under the spell mechanic.
            assert_eq!(compiled.abilities[0].mechanic_id, "oracle.activated");
            assert!(crate::catalog_builder::display::is_node_lowered(
                &compiled.abilities[0]
            ));
            let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
                .expect("linked ruleset");
            let catalog = crate::build_catalog(vec![compiled], &linked).expect("catalog");
            let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
                .render_card(catalog.cards[0].id);
            assert!(report.is_complete(), "{:?}", report.errors);
            let rendered = report.plain_text(&catalog).expect("rendered text");
            assert_eq!(rendered, oracle);
        }
    }
}
