//! Lower object-set movement and its follow-up from a region or an event receipt.

use std::collections::BTreeSet;

use vizier_rules::{
    CONTINUATION_VERSION, Capability, IR_VERSION, MAXIMUM_BOUNDED_ITEMS, ObjectSetZoneChangeMode,
    Operation, Program, ProgramKind, ProposalKind, RegionKind, Register, SelectorKind, ValueType,
};

use crate::ability_spec::spell_effects;
use crate::{
    AbilityAst, EffectPlayer, EffectRecipient, EffectSpec, ManaColor, ObjectSetSelector,
    ObjectSetZoneChangeFollowup, ObjectSetZoneChangeReason, ObjectSetZoneChangeSelection,
    PermanentType, TargetSpecPredicate, ZoneMoveDestination, ZoneMovePlacement,
};

pub(super) fn reveal_and_discard_nonlands() -> (AbilityAst, &'static str, &'static str) {
    (
        spell_effects(
            vec![crate::ability_spec::one(TargetSpecPredicate::Player)],
            vec![EffectSpec::ObjectSetZoneChange {
                selection: ObjectSetZoneChangeSelection::Region(ObjectSetSelector {
                    color: None,
                    color_negated: false,
                    region: RegionKind::Hand,
                    region_owner: Some(EffectPlayer::Target),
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
                }),
                excluded_types: vec![PermanentType::Land],
                destination: ZoneMoveDestination::OwnerRegion {
                    region: RegionKind::Graveyard,
                    placement: ZoneMovePlacement::Top,
                },
                reason: ObjectSetZoneChangeReason::Discard,
                reveal: true,
                followup: ObjectSetZoneChangeFollowup::None,
            }],
            None,
        ),
        "spell.targeted_reveal_discard_nonlands",
        "discard.targeted_reveal_nonlands",
    )
}

pub(crate) fn exile_creatures_draw(color: ManaColor) -> (AbilityAst, &'static str, &'static str) {
    (
        spell_effects(
            Vec::new(),
            vec![EffectSpec::ObjectSetZoneChange {
                selection: ObjectSetZoneChangeSelection::Region(
                    crate::compiler_object_set::creature_selector(Some(color), None),
                ),
                excluded_types: Vec::new(),
                destination: ZoneMoveDestination::SharedRegion {
                    region: RegionKind::Exile,
                    placement: ZoneMovePlacement::Top,
                },
                reason: ObjectSetZoneChangeReason::Move,
                reveal: false,
                followup: ObjectSetZoneChangeFollowup::DrawPreviousController,
            }],
            None,
        ),
        "spell.exile_white_creatures_controller_draw",
        "zone.exile_object_set_controller_draw",
    )
}

pub(crate) fn is_damage_death_control_loss_move(effect: &EffectSpec) -> bool {
    matches!(
        effect,
        EffectSpec::ObjectSetZoneChange {
            selection: ObjectSetZoneChangeSelection::DamageDeathArrivalsThisTurn {
                damage_source: EffectRecipient::Source,
                permanent_type: PermanentType::Creature,
            },
            excluded_types,
            destination: ZoneMoveDestination::SourceControllerBattlefield,
            reason: ObjectSetZoneChangeReason::Move,
            reveal: false,
            followup: ObjectSetZoneChangeFollowup::SacrificeArrivalsOnControlLoss {
                subject: EffectRecipient::Source,
            },
        } if excluded_types.is_empty()
    )
}

pub(super) fn lower_effect(effect: &EffectSpec) -> Option<Program> {
    if is_damage_death_control_loss_move(effect) {
        return Some(vizier_content_magic::damage_history_return::return_program());
    }
    let EffectSpec::ObjectSetZoneChange {
        selection: ObjectSetZoneChangeSelection::Region(selector),
        excluded_types,
        destination,
        reason,
        reveal,
        followup,
    } = effect
    else {
        return None;
    };
    let target_player = Register::new(0, ValueType::Player);
    let (parameters, mut registers, mut operations, mut objects) = if selector.region_owner
        == Some(EffectPlayer::Target)
    {
        let region = Register::new(1, ValueType::Region);
        let objects = Register::new(2, ValueType::ObjectSet);
        (
            vec![target_player],
            crate::compiler_object_set::RegisterAllocator::after(objects),
            vec![
                Operation::ValidateTarget {
                    target: target_player,
                    target_spec: 1,
                },
                Operation::ResolveRegion {
                    out: region,
                    kind: selector.region,
                    owner: Some(target_player),
                },
                Operation::Select {
                    out: objects,
                    selector: SelectorKind::ObjectsInRegion,
                    inputs: vec![region],
                    maximum: MAXIMUM_BOUNDED_ITEMS,
                },
            ],
            objects,
        )
    } else {
        let mut registers =
            crate::compiler_object_set::RegisterAllocator::after(Register::new(0, ValueType::Unit));
        let (operations, objects) =
            crate::compiler_object_set::select_objects(selector, None, None, &mut registers)?;
        (Vec::new(), registers, operations, objects)
    };
    if *reveal {
        let viewers = registers.next(ValueType::PlayerSet);
        operations.extend([
            Operation::Select {
                out: viewers,
                selector: SelectorKind::PlayersInTurnOrder,
                inputs: Vec::new(),
                maximum: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::Reveal,
                inputs: vec![objects, viewers],
            },
        ]);
    }
    objects = crate::compiler_object_set::exclude_types(
        &mut operations,
        &mut registers,
        objects,
        excluded_types,
    );
    let mode = match (
        reason,
        reveal,
        followup,
        destination,
        excluded_types.as_slice(),
    ) {
        (
            ObjectSetZoneChangeReason::Discard,
            true,
            ObjectSetZoneChangeFollowup::None,
            ZoneMoveDestination::OwnerRegion {
                region: RegionKind::Graveyard,
                ..
            },
            [PermanentType::Land],
        ) => ObjectSetZoneChangeMode::Discard,
        (
            ObjectSetZoneChangeReason::Move,
            false,
            ObjectSetZoneChangeFollowup::DrawPreviousController,
            ZoneMoveDestination::SharedRegion {
                region: RegionKind::Exile,
                ..
            },
            [],
        ) => ObjectSetZoneChangeMode::ExileAndDraw,
        _ => return None,
    };
    let mode_register = registers.next(ValueType::Int);
    operations.extend([
        Operation::ConstInt {
            out: mode_register,
            value: i64::from(mode.tag()),
        },
        Operation::ApplyAction {
            kind: vizier_rules::ActionKind::ObjectSetZoneChange,
            inputs: vec![objects, mode_register],
            continuation_slot: None,
            item_bound: MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::Return,
    ]);
    let mut required_capabilities = BTreeSet::from([
        Capability::CandidateSelection,
        Capability::DiscardProposal,
        Capability::DrawProposal,
        Capability::RegionQuery,
        Capability::RevealProposal,
        Capability::ZoneMoveProposal,
        Capability::CoreAction(vizier_rules::ActionKind::ObjectSetZoneChange),
    ]);
    if !parameters.is_empty() {
        required_capabilities.insert(Capability::TargetValidation);
    }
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
