use std::collections::BTreeSet;

use vizier_rules::{ActionKind, Operation, Program, ProgramKind, RegionKind, Register, ValueType};

use crate::rules_text::AbilitySource;
use crate::{
    AbilityDefinition, AbilityKind, AbilityOwner, AbilityPrograms, AbilityTrait, AbilityZone,
    ActivationAuthority, ActivationDefinition, ActivationSourceDisposition, ActivationTiming,
    AdditionalCostDefinition, CostExprId, ManaCostExpr, ManaKind, ManaSymbol, MechanicId,
    TargetChooser, TargetGroupDefinition, TargetPredicate, ZonePredicate,
};

use super::render_single_exile;

pub(crate) fn assert_simple_target_exile_rendering_includes_activation() {
    let mut catalog = crate::test_packs::supported().catalog;
    let creature_type = catalog
        .registries
        .card_types
        .id_for("Creature")
        .expect("creature type");
    let enchantment_type = catalog
        .registries
        .card_types
        .id_for("Enchantment")
        .expect("enchantment type");
    let face = catalog
        .faces
        .iter()
        .find(|face| face.type_line.card_types.contains(&creature_type))
        .expect("a creature face in the supported cardpack");
    let card_name = catalog.card(face.card).expect("owning card").name;
    let source = AbilitySource {
        id: AbilityOwner::Face(face.id),
        name: face.name,
        card_name,
        type_line: &face.type_line,
        abilities: &face.abilities,
        render_budget: None,
        token_depth: 0,
    };

    let cost_id = CostExprId::from_index(
        u32::try_from(catalog.costs.index_extent()).expect("cost table fits in u32"),
    );
    catalog.costs.push(ManaCostExpr {
        symbols: vec![ManaSymbol::Generic(1), ManaSymbol::Kind(ManaKind::White)],
    });
    let program_id = crate::ProgramId::from_index(
        u32::try_from(catalog.programs.index_extent()).expect("program table fits in u32"),
    );
    let target = Register::new(0, ValueType::Target);
    let controller = Register::new(1, ValueType::Player);
    let ability_register = Register::new(2, ValueType::Ability);
    let exile_region = Register::new(3, ValueType::Region);
    let ordinal = Register::new(4, ValueType::Int);
    let grant = Register::new(5, ValueType::Bool);
    let exile = Register::new(6, ValueType::Bool);
    catalog.programs.push(Program {
        version: 1,
        continuation_version: 1,
        kind: ProgramKind::Resolution,
        parameters: vec![target, controller, ability_register],
        captures: vec![],
        required_capabilities: BTreeSet::new(),
        operations: vec![
            Operation::ValidateTarget {
                target,
                target_spec: 1,
            },
            Operation::ResolveRegion {
                out: exile_region,
                kind: RegionKind::Exile,
                owner: None,
            },
            Operation::ConstInt {
                out: ordinal,
                value: 0,
            },
            Operation::ConstBool {
                out: grant,
                value: false,
            },
            Operation::ConstBool {
                out: exile,
                value: false,
            },
            Operation::ApplyAction {
                kind: ActionKind::RelocateObject,
                inputs: vec![
                    target,
                    exile_region,
                    controller,
                    ability_register,
                    ordinal,
                    grant,
                    exile,
                ],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    });
    let mut ability = AbilityDefinition {
        id: crate::AbilityDefId::from_index(0),
        owner: source.id,
        ordinal: 0,
        kind: AbilityKind::Activated,
        active_zones: ZonePredicate {
            zones: vec![AbilityZone::Battlefield],
        },
        activation: Some(Box::new(ActivationDefinition {
            loyalty_cost: None,
            mana_cost: Some(cost_id),
            dynamic_mana_cost: None,
            variable_mana_cost_counter: None,
            variable_mana_cost_value: None,
            taps_source: false,
            untaps_source: false,
            source_disposition: ActivationSourceDisposition::Sacrifice,
            source_counter_cost: None,
            is_mana_ability: false,
            notes_mana_kind_slot: None,
            mana_kind_choices: vec![],
            mana_spend_restrictions: vec![],
            timing: ActivationTiming::Any,
            conditions: vec![],
            tracking: crate::ActivationTracking::None,
            authority: ActivationAuthority::Controller,
            cost_adjustment: None,
            mana_colors_among: None,
        })),
        additional_costs: vec![],
        target_count_cost_increase: None,
        variable_mana_requirement: None,
        variable_mana_life_gain_bound: None,
        variable_maximum: None,
        trigger: None,
        trigger_rule: None,
        resolution_payment: None,
        resolution_sacrifice: None,
        resolution_object_choice: None,
        resolution_number_choice: None,
        resolution_subgame: None,
        resolution_objects: vec![],
        resolution_mana_spend_restrictions: vec![],
        static_contributions: vec![],
        targets: vec![TargetGroupDefinition {
            maximum_source_counter: None,
            minimum: 1,
            maximum: 1,
            predicate: TargetPredicate::PermanentTypes(vec![enchantment_type]),
            distinct: true,
            chooser: TargetChooser::AbilityController,
        }],
        mode_choice: None,
        traits: BTreeSet::<AbilityTrait>::new(),
        captures: vec![],
        link: None,
        emblem_definition: None,
        named_conjure_definitions: Vec::new(),
        token_definitions: vec![],
        mechanic: MechanicId::from_index(0),
        programs: AbilityPrograms {
            resolution: Some(program_id),
            ..AbilityPrograms::default()
        },
        display: None,
    };

    let tokens = render_single_exile(&catalog, source, &ability).expect("rendered exile ability");
    let rendered = tokens.iter().fold(String::new(), |mut text, token| {
        text.push_str(&token.plain_text(&catalog).expect("valid text token"));
        text
    });

    assert_eq!(
        rendered,
        "{1}{W}, Sacrifice this creature: Exile target enchantment."
    );

    ability.additional_costs = vec![AdditionalCostDefinition::PayLife(
        crate::NumberExpr::Constant(3),
    )];
    let tokens =
        render_single_exile(&catalog, source, &ability).expect("rendered life-cost ability");
    let rendered = tokens.iter().fold(String::new(), |mut text, token| {
        text.push_str(&token.plain_text(&catalog).expect("valid text token"));
        text
    });
    assert_eq!(
        rendered,
        "{1}{W}, Pay 3 life, Sacrifice this creature: Exile target enchantment."
    );

    ability.additional_costs = vec![AdditionalCostDefinition::DiscardChosenCard];
    let tokens = render_single_exile(&catalog, source, &ability).expect("rendered exile ability");
    let rendered = tokens.iter().fold(String::new(), |mut text, token| {
        text.push_str(&token.plain_text(&catalog).expect("valid text token"));
        text
    });
    assert_eq!(
        rendered,
        "{1}{W}, Discard a card, Sacrifice this creature: Exile target enchantment."
    );
}
