//! Lower object-set movement and its follow-up from a region or an event receipt.

use std::collections::BTreeSet;

use vizier_rules::{
    CONTINUATION_VERSION, Capability, IR_VERSION, MAXIMUM_BOUNDED_ITEMS, ObjectSetZoneChangeMode,
    Operation, Program, ProgramKind, ProposalKind, RegionKind, Register, SelectorKind, ValueType,
};

use crate::{
    EffectPlayer, EffectRecipient, EffectSpec, ObjectSetZoneChangeFollowup,
    ObjectSetZoneChangeReason, ObjectSetZoneChangeSelection, PermanentType, ZoneMoveDestination,
};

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
