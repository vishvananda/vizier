pub(crate) use crate::compiler_dungeon::exile_play;
use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, IntegerComparison,
    IterationAuthority, MAXIMUM_BOUNDED_ITEMS, Operation, Program, ProgramKind, ProposalKind,
    QueryKind, RegionKind, Register, SelectorKind, ValueType,
};

use crate::ability_spec::{
    AbilitySpec, EffectPlayer, EffectRecipient, EffectSpec, ObjectSetSelector,
    ResolutionNumberExpressionSpec, ResolutionObjectChoiceSpec, ResolutionPaymentCostSpec,
    ResolutionPaymentSpec, ResolutionSacrificeSpec, TargetSpecPredicate, TriggerSpec, one,
    spell_effects,
};
use crate::{
    AbilityAst, AbilityZone, EffectPrimitive, MagicLibraryRegion, NumberExpr, NumberVariable,
    PermanentType, SourceTapCondition, TriggerControllerScope, TriggerEventKind, TriggerPlayer,
    TriggerStep, TriggerSubject, ZoneMoveDestination, ZoneMovePlacement,
};

#[path = "compiler_ordered_zones_attached_library.rs"]
pub(crate) mod attached_library;
#[path = "compiler_ordered_zones_attached_return.rs"]
mod attached_return;
#[path = "compiler_ordered_zones_attached_source.rs"]
mod attached_source;
#[path = "compiler_targeted_aura_reattachment.rs"]
pub(crate) mod aura_reattachment;
#[path = "compiler_ordered_zones_card_flow.rs"]
pub(super) mod card_flow;
#[path = "compiler_ordered_zones_graveyard_exile.rs"]
mod graveyard_exile;
pub(super) use card_flow::hash_effect;
#[path = "compiler_ordered_zones_inspection.rs"]
mod inspection;
#[path = "compiler_ordered_zones_library.rs"]
mod library_top;
#[cfg(feature = "oracle-grammar")]
pub(super) use library_top::activated_graveyard_return;
pub(crate) use library_top::inspected_hand_choice;
#[path = "compiler_ordered_zones_region_card_move.rs"]
mod region_card_move;
#[path = "compiler_scry.rs"]
mod scry;
pub(crate) use scry::scry_effect;
pub(super) use scry::{append_scry, scry_count};
#[cfg(feature = "oracle-grammar")]
pub(crate) use scry::{attack_scry, draw_then_scry, source_attack, spell as scry_spell};
#[path = "compiler_ordered_zones_choice.rs"]
mod top_choice;

#[path = "compiler_ordered_zones_source_trigger.rs"]
mod source_trigger;
use source_trigger::source_zone_trigger;
#[path = "compiler_ordered_zones_aura_reanimation.rs"]
pub(crate) mod aura_reanimation;
#[path = "compiler_ordered_zones_source_conditional_return.rs"]
mod source_conditional_return;

#[path = "compiler_ordered_zones_special.rs"]
mod special;
pub(crate) use special::order_target_hand_cards;
#[cfg(feature = "oracle-grammar")]
pub(crate) use special::repeated_opponent_graveyard_card;
#[path = "compiler_ordered_zones_surveil.rs"]
pub(crate) mod surveil;

pub(crate) fn shuffle_own_graveyard(
    activation: crate::ActivationSpec,
    additional_costs: Vec<crate::AdditionalCostSpec>,
) -> (AbilityAst, &'static str, &'static str) {
    (
        AbilityAst::ActivatedEffects {
            activation,
            additional_costs,
            targets: Vec::new(),
            mode_choice: None,
            effects: vec![
                EffectSpec::Primitive(EffectPrimitive::MoveObjectSet {
                    choice: vizier_content_text::effect::ObjectSetChoice::All,
                    selection: crate::MagicMovementSetSelection {
                        selector: ObjectSetSelector {
                            color: None,
                            color_negated: false,
                            region: RegionKind::Graveyard,
                            region_owner: Some(EffectPlayer::AbilityController),
                            permanent_types: Vec::new(),
                            controller: None,
                            owner: None,
                            required_subtypes: Vec::new(),
                            excluded_subtypes: Vec::new(),
                            excluded_keywords: Vec::new(),
                            nontoken: false,
                            tapped: None,
                            tap_history: crate::ObjectSetTapHistory::Any,
                            original_expansion: None,
                            exclude_source: false,
                        },
                        object_owner: None,
                    },
                    destination: ZoneMoveDestination::PlayerRegion {
                        region: RegionKind::Library,
                        player: EffectPlayer::AbilityController,
                        placement: ZoneMovePlacement::Top,
                    },
                }),
                EffectSpec::Primitive(EffectPrimitive::ShuffleRegion {
                    region: MagicLibraryRegion {
                        player: EffectPlayer::AbilityController,
                    },
                }),
            ],
            duration: None,
        },
        "activated.move_owned_region_then_shuffle",
        "zone.move_region_then_shuffle",
    )
}

pub(super) fn condition_program(spec: &AbilitySpec) -> Option<Program> {
    matches!(
        spec.effects.as_slice(),
        [EffectSpec::ConditionalSourceGraveyardReturn]
    )
    .then(ordered_creatures_above_source_condition)
}

fn ordered_creatures_above_source_condition() -> Program {
    let source = Register::new(0, ValueType::Target);
    let card_types = Register::new(1, ValueType::Int);
    let count = Register::new(2, ValueType::Int);
    let minimum = Register::new(3, ValueType::Int);
    let holds = Register::new(4, ValueType::Bool);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerCondition,
        parameters: vec![source],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::StateQuery]),
        operations: vec![
            Operation::ConstInt {
                out: card_types,
                value: i64::from(PermanentType::Creature.runtime_bit()),
            },
            Operation::Query {
                out: count,
                kind: QueryKind::ObjectsAboveSourceByCardTypeCount,
                inputs: vec![source, card_types],
            },
            Operation::ConstInt {
                out: minimum,
                value: 3,
            },
            Operation::CompareInt {
                out: holds,
                left: count,
                right: minimum,
                comparison: IntegerComparison::GreaterThanOrEqual,
            },
            Operation::If {
                condition: holds,
                then_operations: vec![Operation::Return],
                else_operations: vec![Operation::Fail { code: 1 }],
            },
        ],
    }
}
pub(crate) fn staged_filtered_region_choice_dynamic_payment(
    sacrificed_type: PermanentType,
    searched_type: PermanentType,
    declined_destination: ZoneMoveDestination,
) -> AbilityAst {
    let selected_objects = ObjectSetSelector {
        color: None,
        color_negated: false,
        region: RegionKind::Library,
        region_owner: Some(EffectPlayer::AbilityController),
        permanent_types: vec![searched_type],
        controller: None,
        owner: None,
        required_subtypes: Vec::new(),
        excluded_subtypes: Vec::new(),
        excluded_keywords: Vec::new(),
        nontoken: false,
        tapped: None,
        tap_history: crate::ObjectSetTapHistory::Any,
        original_expansion: None,
        exclude_source: false,
    };
    AbilityAst::SpellEffects(crate::SpellEffectSpec {
        additional_costs: Vec::new(),
        targets: Vec::new(),
        mode_choice: None,
        target_count_cost_increase: None,
        effects: vec![
            EffectSpec::Primitive(EffectPrimitive::MoveObjectSet {
                choice: vizier_content_text::effect::ObjectSetChoice::All,
                selection: crate::MagicMovementSetSelection {
                    selector: selected_objects.clone(),
                    object_owner: None,
                },
                destination: ZoneMoveDestination::SourceControllerBattlefield,
            }),
            EffectSpec::Primitive(EffectPrimitive::ShuffleRegion {
                region: MagicLibraryRegion {
                    player: EffectPlayer::AbilityController,
                },
            }),
        ],
        duration: None,
        casting_restriction: None,
        variable_mana_requirement: None,
        variable_maximum: None,
        variable_definition: None,
        resolution_payment: Some(Box::new(ResolutionPaymentSpec {
            cost: ResolutionPaymentCostSpec::DynamicGeneric(
                ResolutionNumberExpressionSpec::SubtractFloorZero {
                    minuend: Box::new(ResolutionNumberExpressionSpec::ObjectManaValue {
                        object_index: 1,
                    }),
                    subtrahend: Box::new(ResolutionNumberExpressionSpec::ObjectManaValue {
                        object_index: 0,
                    }),
                },
            ),
            payer: TriggerPlayer::AbilityController,
            effect_on: crate::ResolutionPaymentOutcome::Paid,
            repetition: crate::ResolutionPaymentRepetition::Once,
            preparation_effects: Vec::new(),
            alternate_effects: vec![
                EffectSpec::Primitive(EffectPrimitive::MoveObjectSet {
                    choice: vizier_content_text::effect::ObjectSetChoice::All,
                    selection: crate::MagicMovementSetSelection {
                        selector: selected_objects,
                        object_owner: None,
                    },
                    destination: declined_destination,
                }),
                EffectSpec::Primitive(EffectPrimitive::ShuffleRegion {
                    region: MagicLibraryRegion {
                        player: EffectPlayer::AbilityController,
                    },
                }),
            ],
        })),
        resolution_sacrifice: Some(Box::new(ResolutionSacrificeSpec {
            unless_opponent_counters: None,
            predicate: TargetSpecPredicate::PermanentTypes(vec![sacrificed_type]),
            controller: TriggerPlayer::AbilityController,
            chooser: crate::ResolutionSacrificeChooser::Controller,
            exclude_source: false,
            source_only: false,
            minimum: 1,
            effect_on: crate::ResolutionSacrificeOutcome::Sacrificed,
        })),
        resolution_object_choice: Some(Box::new(ResolutionObjectChoiceSpec {
            predicate: TargetSpecPredicate::ZoneCards {
                zone: AbilityZone::Library,
                card_types: vec![searched_type],
                required_supertypes: Vec::new(),
                required_subtypes: Vec::new(),
            },
            source_player: TriggerPlayer::AbilityController,
            chooser: TriggerPlayer::AbilityController,
            minimum: 0,
            maximum: 1,
            reveal: false,
        })),
    })
}

pub(super) fn order_target_graveyard_cards(
    card_type: PermanentType,
) -> (AbilityAst, &'static str, &'static str) {
    (
        spell_effects(
            vec![
                one(TargetSpecPredicate::Player),
                crate::TargetSpec {
                    count_binding: crate::TargetCountBinding::Fixed,
                    minimum: 0,
                    maximum: MAXIMUM_BOUNDED_ITEMS,
                    predicate: TargetSpecPredicate::TargetPlayerZoneCards {
                        zone: AbilityZone::Graveyard,
                        card_types: vec![card_type],
                        player_target_group: 1,
                    },
                    distinct: true,
                    chooser: crate::TargetChooser::AbilityController,
                },
            ],
            vec![EffectSpec::MoveTargetGroupToRegionInChosenOrder {
                target_group: 2,
                player: EffectPlayer::Target,
                destination: ZoneMoveDestination::PlayerRegion {
                    region: RegionKind::Library,
                    player: EffectPlayer::Target,
                    placement: ZoneMovePlacement::Top,
                },
            }],
            None,
        ),
        "spell.move_target_player_zone_cards_in_chosen_order",
        "zone.move_target_group_in_chosen_order",
    )
}

pub(super) fn ordered_graveyard_return_ast() -> AbilityAst {
    AbilityAst::TriggeredEffects {
        trigger: Box::new(TriggerSpec {
            event: TriggerEventKind::StepOrPhase,
            step: Some(TriggerStep::Upkeep),
            source_tap_condition: SourceTapCondition::Any,
            additional_events: Vec::new(),
            activation_cost_filter: crate::TriggerActivationCostFilter::Any,
            activation_kind_filter: crate::TriggerActivationKindFilter::Any,
            observation_condition: None,
            intervening_condition: None,
            from_zone: None,
            to_zone: None,
            zone_change_reason: crate::ZoneChangeReasonFilter::Any,
            object_filter: None,
            controller_scope: TriggerControllerScope::SourceController,
            exclude_source: false,
            subject: TriggerSubject::Any,
            resolution_payment: None,
            resolution_sacrifice: None,
        }),
        active_zones: vec![AbilityZone::Graveyard],
        targets: Vec::new(),
        mode_choice: None,
        effects: vec![EffectSpec::ConditionalSourceGraveyardReturn],
        duration: None,
    }
}

include!("compiler_ordered_zones_attached_tap.rs");

pub(super) fn lower_effects(spec: &AbilitySpec) -> Option<Program> {
    if let Some(program) = crate::compiler_selected_library::lower(spec) {
        return Some(program);
    }
    if let Some(program) = crate::compiler_library_search::shuffle::lower(spec) {
        return Some(program);
    }
    if let Some(program) = mill::lower_attacking_defender(spec) {
        return Some(program);
    }
    if let Some(program) = mill::lower_target_trigger(spec) {
        return Some(program);
    }
    if let Some(program) = attached_source::lower(spec) {
        return Some(program);
    }
    if let Some(program) = region_card_move::lower_effects(spec) {
        return Some(program);
    }
    if let Some(program) = attached_library::lower_effects(spec) {
        return Some(program);
    }
    if let Some(program) = attached_return::lower_effects(spec) {
        return Some(program);
    }
    if let Some(program) = crate::compiler_equip::lower_attachment(spec) {
        return Some(program);
    }
    if matches!(spec.effects.as_slice(), [EffectSpec::AttachTargetToTarget]) {
        return Some(if spec.resolution_object_choice.is_some() {
            vizier_content_magic::aura_reattachment::program()
        } else {
            attach_target_to_target_program()
        });
    }
    if let Some(program) =
        crate::compiler_library_search::lower_unstaged_selected_library_search(spec)
    {
        return Some(program);
    }
    if let Some(program) = lower_selected_region(spec) {
        return Some(program);
    }
    if let Some(program) = top_choice::lower_effects(spec) {
        return Some(program);
    }
    if let Some(program) = surveil::lower_effects(spec) {
        return Some(program);
    }
    if let Some(program) = special::lower_effects(spec) {
        return Some(program);
    }
    let effects = spec.effects.as_slice();
    if let Some(program) = lower_move_target_group_in_chosen_order(effects) {
        return Some(program);
    }
    if let Some(program) = lower_move_region_then_shuffle(effects) {
        return Some(program);
    }
    if let Some(program) = lower_destroy_then_target_controller_change(effects) {
        return Some(program);
    }
    if let Some(program) = lower_optional_attachment(effects) {
        return Some(program);
    }
    if let Some(program) = library_top::lower_effects(spec) {
        return Some(program);
    }
    if let Some(program) = scry::lower_effects(spec) {
        return Some(program);
    }
    if let Some(program) = inspection::lower_look_then_shuffle_effects(spec) {
        return Some(program);
    }
    inspection::lower_reorder_effects(spec)
}

fn attach_target_to_target_program() -> Program {
    let aura = Register::new(0, ValueType::Target);
    let target = Register::new(1, ValueType::Target);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![aura, target],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CoreAction(ActionKind::AttachTargetToTarget),
            Capability::TargetValidation,
        ]),
        operations: vec![
            Operation::ValidateTarget {
                target: aura,
                target_spec: 1,
            },
            Operation::ValidateTarget {
                target,
                target_spec: 2,
            },
            Operation::ApplyAction {
                kind: ActionKind::AttachTargetToTarget,
                inputs: vec![aura, target],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}

fn lower_selected_region(spec: &AbilitySpec) -> Option<Program> {
    let choice = spec.resolution_object_choice.as_ref()?;
    let (
        EffectSpec::Primitive(EffectPrimitive::MoveObjectSet {
            choice: vizier_content_text::effect::ObjectSetChoice::All,
            selection:
                crate::MagicMovementSetSelection {
                    selector,
                    object_owner: None,
                },
            destination,
        }),
        following,
    ) = spec.effects.split_first()?
    else {
        return None;
    };
    let controller = Register::new(0, ValueType::Player);
    let shuffle = match following {
        [] => None,
        [effect] => Some(lower_controller_library_shuffle(effect, controller)?),
        _ => return None,
    };
    let (zone, required_subtypes) = match &choice.predicate {
        TargetSpecPredicate::ZoneCards {
            zone,
            card_types,
            required_subtypes,
            ..
        } if card_types == &selector.permanent_types => (zone, required_subtypes),
        // These resolution choices apply the card-type domain before handing
        // the selected objects to this movement program.
        TargetSpecPredicate::SourceControllerZoneCardsWithSubtypesAndManaValue {
            zone,
            required_subtypes,
            ..
        }
        | TargetSpecPredicate::ZonePermanentCards {
            zone,
            required_subtypes,
        } if selector.permanent_types.is_empty() => (zone, required_subtypes),
        _ => return None,
    };
    if selector.region_owner != Some(EffectPlayer::AbilityController)
        || selector.controller.is_some()
        || selector.color.is_some()
        || !selector.excluded_subtypes.is_empty()
        || choice.source_player != TriggerPlayer::AbilityController
        || choice.chooser != TriggerPlayer::AbilityController
        || choice.minimum > 1
        || choice.maximum != 1
        || *zone != ability_zone(selector.region)
        || required_subtypes != &selector.required_subtypes
    {
        return None;
    }

    let objects = Register::new(1, ValueType::ObjectSet);
    let source = Register::new(2, ValueType::Region);
    let object = Register::new(3, ValueType::Object);
    let present = Register::new(4, ValueType::Bool);
    let target = Register::new(5, ValueType::Target);
    let owner = Register::new(6, ValueType::Player);
    let destination_region = Register::new(7, ValueType::Region);
    let mut required_capabilities = BTreeSet::from([
        Capability::StateQuery,
        Capability::RegionQuery,
        Capability::ZoneMoveProposal,
    ]);
    if shuffle.is_some() {
        required_capabilities.insert(Capability::CoreAction(ActionKind::ShuffleLibrary));
    }
    let (destination_setup, destination_for_object) = match destination {
        ZoneMoveDestination::SourceControllerBattlefield
        | ZoneMoveDestination::SourceControllerBattlefieldTapped => (
            vec![Operation::ResolveRegion {
                out: destination_region,
                kind: RegionKind::Battlefield,
                owner: None,
            }],
            Vec::new(),
        ),
        ZoneMoveDestination::SharedRegion {
            region,
            placement: ZoneMovePlacement::Top,
        } => (
            vec![Operation::ResolveRegion {
                out: destination_region,
                kind: *region,
                owner: None,
            }],
            Vec::new(),
        ),
        ZoneMoveDestination::OwnerRegion {
            region,
            placement: ZoneMovePlacement::Top,
        } => {
            required_capabilities.insert(Capability::OwnerQuery);
            (
                Vec::new(),
                vec![
                    Operation::Query {
                        out: owner,
                        kind: QueryKind::ObjectOwner,
                        inputs: vec![object],
                    },
                    Operation::ResolveRegion {
                        out: destination_region,
                        kind: *region,
                        owner: Some(owner),
                    },
                ],
            )
        }
        ZoneMoveDestination::OwnerHand
        | ZoneMoveDestination::OwnerBattlefieldTapped
        | ZoneMoveDestination::OwnerRegion { .. }
        | ZoneMoveDestination::SharedRegion { .. }
        | ZoneMoveDestination::PlayerRegion { .. } => return None,
    };
    let mut move_object = destination_for_object;
    move_object.push(Operation::AsTarget {
        out: target,
        input: object,
    });
    let mut inputs = vec![target, destination_region, controller];
    if *destination == ZoneMoveDestination::SourceControllerBattlefieldTapped {
        let tapped = Register::new(8, ValueType::Bool);
        move_object.push(Operation::ConstBool {
            out: tapped,
            value: true,
        });
        inputs.push(tapped);
    }
    move_object.push(Operation::ProposeEvent {
        kind: ProposalKind::ZoneMove,
        inputs,
    });
    let mut operations = vec![Operation::ResolveRegion {
        out: source,
        kind: selector.region,
        owner: Some(controller),
    }];
    operations.extend(destination_setup);
    operations.push(Operation::Simultaneous {
        maximum: MAXIMUM_BOUNDED_ITEMS,
        operations: vec![Operation::ForEach {
            collection: objects,
            item: object,
            maximum: MAXIMUM_BOUNDED_ITEMS,
            authority: IterationAuthority::FiniteCollection,
            operations: vec![
                Operation::Query {
                    out: present,
                    kind: QueryKind::ObjectInRegion,
                    inputs: vec![object, source],
                },
                Operation::If {
                    condition: present,
                    then_operations: move_object,
                    else_operations: Vec::new(),
                },
            ],
        }],
    });
    operations.extend(shuffle);
    operations.push(Operation::Return);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![controller, objects],
        captures: Vec::new(),
        required_capabilities,
        operations,
    })
}

fn lower_controller_library_shuffle(
    effect: &EffectSpec,
    controller: Register,
) -> Option<Operation> {
    let EffectSpec::Primitive(EffectPrimitive::ShuffleRegion {
        region: MagicLibraryRegion {
            player: EffectPlayer::AbilityController,
        },
    }) = effect
    else {
        return None;
    };
    Some(crate::compiler_library_search::shuffle::operation(
        controller, None, 1,
    ))
}

include!("compiler_ordered_zones_region.rs");

fn lower_move_target_group_in_chosen_order(effects: &[EffectSpec]) -> Option<Program> {
    let [
        EffectSpec::MoveTargetGroupToRegionInChosenOrder {
            target_group,
            player: EffectPlayer::Target,
            destination:
                ZoneMoveDestination::PlayerRegion {
                    region,
                    player: EffectPlayer::Target,
                    placement: ZoneMovePlacement::Top,
                },
        },
    ] = effects
    else {
        return None;
    };
    if *target_group == 0 {
        return None;
    }
    let target_player = Register::new(0, ValueType::Player);
    let ability = Register::new(1, ValueType::Ability);
    let target_group_value = Register::new(2, ValueType::Int);
    let targets = Register::new(3, ValueType::TargetSet);
    let destination = Register::new(4, ValueType::Region);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target_player, ability],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::RegionQuery,
            Capability::CoreAction(ActionKind::MoveTargetsToRegionInChosenOrder),
        ]),
        operations: vec![
            Operation::ConstInt {
                out: target_group_value,
                value: i64::from(*target_group),
            },
            Operation::Select {
                out: targets,
                selector: SelectorKind::LegalTargetsInGroup,
                inputs: vec![ability, target_group_value],
                maximum: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::ResolveRegion {
                out: destination,
                kind: *region,
                owner: Some(target_player),
            },
            Operation::ApplyAction {
                kind: ActionKind::MoveTargetsToRegionInChosenOrder,
                inputs: vec![target_player, targets, destination],
                continuation_slot: Some(0),
                item_bound: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Return,
        ],
    })
}

fn lower_move_region_then_shuffle(effects: &[EffectSpec]) -> Option<Program> {
    let [
        EffectSpec::Primitive(EffectPrimitive::MoveObjectSet {
            choice: vizier_content_text::effect::ObjectSetChoice::All,
            selection:
                crate::MagicMovementSetSelection {
                    selector,
                    object_owner: None,
                },
            destination:
                ZoneMoveDestination::PlayerRegion {
                    region: destination_kind,
                    player: EffectPlayer::AbilityController,
                    placement: ZoneMovePlacement::Top,
                },
        }),
        shuffle,
    ] = effects
    else {
        return None;
    };
    if selector.region_owner != Some(EffectPlayer::AbilityController)
        || !selector.permanent_types.is_empty()
        || selector.controller.is_some()
        || selector.color.is_some()
        || !selector.required_subtypes.is_empty()
        || !selector.excluded_subtypes.is_empty()
        || *destination_kind != RegionKind::Library
    {
        return None;
    }

    let controller = Register::new(0, ValueType::Player);
    let shuffle = lower_controller_library_shuffle(shuffle, controller)?;
    let source = Register::new(1, ValueType::Region);
    let objects = Register::new(2, ValueType::ObjectSet);
    let destination = Register::new(3, ValueType::Region);
    let object = Register::new(4, ValueType::Object);
    let target = Register::new(5, ValueType::Target);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![controller],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::RegionQuery,
            Capability::ZoneMoveProposal,
            Capability::CoreAction(ActionKind::ShuffleLibrary),
        ]),
        operations: vec![
            Operation::ResolveRegion {
                out: source,
                kind: selector.region,
                owner: Some(controller),
            },
            Operation::Select {
                out: objects,
                selector: SelectorKind::ObjectsInRegion,
                inputs: vec![source],
                maximum: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::ResolveRegion {
                out: destination,
                kind: *destination_kind,
                owner: Some(controller),
            },
            Operation::Simultaneous {
                maximum: MAXIMUM_BOUNDED_ITEMS,
                operations: vec![Operation::ForEach {
                    collection: objects,
                    item: object,
                    maximum: MAXIMUM_BOUNDED_ITEMS,
                    authority: IterationAuthority::FiniteCollection,
                    operations: vec![
                        Operation::AsTarget {
                            out: target,
                            input: object,
                        },
                        Operation::ProposeEvent {
                            kind: ProposalKind::ZoneMove,
                            inputs: vec![target, destination, controller],
                        },
                    ],
                }],
            },
            shuffle,
            Operation::Return,
        ],
    })
}

fn lower_destroy_then_target_controller_change(effects: &[EffectSpec]) -> Option<Program> {
    let EffectSpec::DestroyObject {
        recipient: EffectRecipient::Target,
        regeneration_allowed,
    } = effects.first()?
    else {
        return None;
    };
    let change = match effects.get(1)? {
        EffectSpec::LoseLife {
            amount: NumberExpr::Constant(amount),
            recipient: EffectRecipient::TargetController,
        } if effects.len() == 2 && *amount > 0 => TargetControllerChange::LoseFixedLife(*amount),
        EffectSpec::ObjectValueChange {
            object: EffectRecipient::Target,
            player: EffectRecipient::TargetController,
            value: crate::ObjectNumericValue::ManaValue,
            proposal: crate::ProposalKind::LifeChange,
            divisor: 1,
        } if effects.len() == 2 => TargetControllerChange::LifeByTargetManaValue,
        EffectSpec::Primitive(EffectPrimitive::DealDamage {
            kind: (),
            amount: NumberExpr::Variable(NumberVariable::ChosenX),
            recipient: EffectRecipient::TargetController,
        }) if effects.len() == 2 => TargetControllerChange::DamageByChosenX,
        EffectSpec::ObjectValueChange {
            object: EffectRecipient::Target,
            player: EffectRecipient::TargetController,
            value: crate::ObjectNumericValue::ManaValue,
            proposal: crate::ProposalKind::Damage,
            divisor: 1,
        } if effects.len() == 2 => TargetControllerChange::DamageByTargetManaValue,
        _ => return None,
    };
    let target = Register::new(0, ValueType::Target);
    let controller = Register::new(1, ValueType::Player);
    let amount = Register::new(2, ValueType::Int);
    let regeneration = Register::new(3, ValueType::Bool);
    let mut parameters = vec![target];
    let mut required_capabilities = BTreeSet::from([
        Capability::TargetValidation,
        Capability::StateQuery,
        Capability::CoreAction(ActionKind::DestroyObject),
    ]);
    required_capabilities.insert(match change {
        TargetControllerChange::LifeByTargetManaValue
        | TargetControllerChange::LoseFixedLife(_) => Capability::LifeChangeProposal,
        TargetControllerChange::DamageByChosenX
        | TargetControllerChange::DamageByTargetManaValue => Capability::DamageProposal,
    });
    let mut operations = vec![
        Operation::ValidateTarget {
            target,
            target_spec: 1,
        },
        Operation::Query {
            out: controller,
            kind: QueryKind::TargetController,
            inputs: vec![target],
        },
    ];
    match change {
        TargetControllerChange::LifeByTargetManaValue
        | TargetControllerChange::DamageByTargetManaValue => operations.push(Operation::Query {
            out: amount,
            kind: QueryKind::TargetManaValue,
            inputs: vec![target],
        }),
        TargetControllerChange::DamageByChosenX => parameters.push(amount),
        TargetControllerChange::LoseFixedLife(loss) => operations.push(Operation::ConstInt {
            out: amount,
            value: loss.checked_neg()?,
        }),
    }
    operations.extend([
        Operation::ConstBool {
            out: regeneration,
            value: *regeneration_allowed,
        },
        Operation::ApplyAction {
            kind: ActionKind::DestroyObject,
            inputs: vec![target, regeneration],
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::ProposeEvent {
            kind: match change {
                TargetControllerChange::LifeByTargetManaValue
                | TargetControllerChange::LoseFixedLife(_) => ProposalKind::LifeChange,
                TargetControllerChange::DamageByChosenX
                | TargetControllerChange::DamageByTargetManaValue => ProposalKind::Damage,
            },
            inputs: vec![controller, amount],
        },
        Operation::Return,
    ]);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters,
        captures: Vec::new(),
        required_capabilities,
        operations,
    })
}

#[derive(Clone, Copy)]
enum TargetControllerChange {
    LifeByTargetManaValue,
    LoseFixedLife(i64),
    DamageByChosenX,
    DamageByTargetManaValue,
}

fn lower_optional_attachment(effects: &[EffectSpec]) -> Option<Program> {
    let [
        EffectSpec::DestroyObject {
            recipient: EffectRecipient::AttachedObject,
            regeneration_allowed,
        },
        EffectSpec::MayAttachObject {
            player: TriggerPlayer::SubjectController,
            source: EffectRecipient::Source,
            selector,
        },
    ] = effects
    else {
        return None;
    };
    if selector.region != RegionKind::Battlefield
        || selector.permanent_types != [PermanentType::Land]
        || selector.controller.is_some()
        || selector.color.is_some()
        || !selector.required_subtypes.is_empty()
        || !selector.excluded_subtypes.is_empty()
    {
        return None;
    }

    let player = Register::new(0, ValueType::Player);
    let attached = Register::new(1, ValueType::Object);
    let source = Register::new(2, ValueType::Object);
    let attached_target = Register::new(3, ValueType::Target);
    let regeneration = Register::new(4, ValueType::Bool);
    let battlefield = Register::new(5, ValueType::Region);
    let card_type = Register::new(6, ValueType::Int);
    let candidates = Register::new(7, ValueType::ObjectSet);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![player, attached, source],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::RegionQuery,
            Capability::CoreAction(ActionKind::DestroyObject),
            Capability::CoreAction(ActionKind::MayAttachObject),
        ]),
        operations: vec![
            Operation::AsTarget {
                out: attached_target,
                input: attached,
            },
            Operation::ConstBool {
                out: regeneration,
                value: *regeneration_allowed,
            },
            Operation::ApplyAction {
                kind: ActionKind::DestroyObject,
                inputs: vec![attached_target, regeneration],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::ResolveRegion {
                out: battlefield,
                kind: RegionKind::Battlefield,
                owner: None,
            },
            Operation::ConstInt {
                out: card_type,
                value: i64::from(PermanentType::Land.runtime_bit()),
            },
            Operation::Select {
                out: candidates,
                selector: vizier_rules::SelectorKind::ObjectsInRegionByCardType,
                inputs: vec![battlefield, card_type],
                maximum: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::ApplyAction {
                kind: ActionKind::MayAttachObject,
                inputs: vec![player, source, candidates],
                continuation_slot: Some(0),
                item_bound: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Return,
        ],
    })
}

pub(super) fn lower_effect(effect: &EffectSpec) -> Option<Program> {
    if let Some(program) = aura_reanimation::lower(effect) {
        return Some(program);
    }
    if let Some(program) = source_conditional_return::lower(effect) {
        return Some(program);
    }
    if let Some(program) = region_card_move::lower_effect(effect) {
        return Some(program);
    }
    if let Some(program) = card_flow::lower_effect(effect) {
        return Some(program);
    }
    if let Some(program) = graveyard_exile::lower_effect(effect) {
        return Some(program);
    }
    if let EffectSpec::Primitive(EffectPrimitive::MoveObjectSet {
        choice: vizier_content_text::effect::ObjectSetChoice::All,
        selection:
            crate::MagicMovementSetSelection {
                selector,
                object_owner: Some(EffectRecipient::Target),
            },
        destination: ZoneMoveDestination::OwnerHand,
    }) = effect
        && selector.region == RegionKind::Battlefield
        && selector.region_owner.is_none()
        && selector.controller.is_none()
        && selector.color.is_none()
        && selector.required_subtypes.is_empty()
        && selector.excluded_subtypes.is_empty()
        && !selector.permanent_types.is_empty()
    {
        return Some(owned_set::move_owned_object_set_to_hand_program(selector));
    }
    if let EffectSpec::Primitive(crate::EffectPrimitive::Mill {
        count,
        recipient: EffectRecipient::Target,
    }) = effect
    {
        return Some(mill::mill_target_player_program(count));
    }
    if let EffectSpec::Primitive(crate::EffectPrimitive::Mill {
        count,
        recipient: EffectRecipient::AbilityController,
    }) = effect
    {
        return Some(mill::mill_controller_player_program(count));
    }
    if matches!(effect, EffectSpec::SacrificeBoundObject) {
        let target = Register::new(0, ValueType::Target);
        return Some(Program {
            version: IR_VERSION,
            continuation_version: CONTINUATION_VERSION,
            kind: ProgramKind::TriggerResolution,
            parameters: vec![target],
            captures: Vec::new(),
            required_capabilities: BTreeSet::from([Capability::CoreAction(
                ActionKind::SacrificeObject,
            )]),
            operations: vec![
                Operation::ApplyAction {
                    kind: ActionKind::SacrificeObject,
                    inputs: vec![target],
                    continuation_slot: None,
                    item_bound: 1,
                },
                Operation::Return,
            ],
        });
    }
    if let EffectSpec::Primitive(EffectPrimitive::MoveAttachedObject {
        policy:
            crate::MagicAttachedMovementPolicy {
                tapped,
                shuffle_library: false,
            },
        destination,
    }) = effect
    {
        let destination_region = match destination {
            ZoneMoveDestination::SourceControllerBattlefield => RegionKind::Battlefield,
            ZoneMoveDestination::SharedRegion {
                region: RegionKind::Exile,
                placement: ZoneMovePlacement::Top,
            } => RegionKind::Exile,
            _ => return None,
        };
        let source = Register::new(0, ValueType::Target);
        let controller = Register::new(1, ValueType::Player);
        let destination = Register::new(2, ValueType::Region);
        let tapped_value = Register::new(3, ValueType::Bool);
        let action = if *tapped {
            ActionKind::RelocateAttachedObjectWithTapState
        } else {
            ActionKind::MoveAttachedObject
        };
        return Some(Program {
            version: IR_VERSION,
            continuation_version: CONTINUATION_VERSION,
            kind: ProgramKind::TriggerResolution,
            parameters: vec![source, controller],
            captures: Vec::new(),
            required_capabilities: BTreeSet::from([
                Capability::RegionQuery,
                Capability::CoreAction(action),
            ]),
            operations: vec![
                Operation::ResolveRegion {
                    out: destination,
                    kind: destination_region,
                    owner: None,
                },
                Operation::ConstBool {
                    out: tapped_value,
                    value: *tapped,
                },
                Operation::ApplyAction {
                    kind: action,
                    inputs: vec![source, destination, controller, tapped_value],
                    continuation_slot: None,
                    item_bound: 1,
                },
                Operation::Return,
            ],
        });
    }
    None
}

#[cfg(test)]
#[path = "compiler_ordered_zones_tests.rs"]
mod tests;

#[path = "compiler_ordered_zones_mill.rs"]
mod mill;
pub(crate) use mill::append_mill;

#[path = "compiler_ordered_zones_owned_set.rs"]
mod owned_set;
