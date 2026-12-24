//! The ordered land activation and pool transfer use the same player
//! throughout. A transfer must read the receipt of the mana loss.
use oracle_ir_grammar::model::{ir, mtg_types::CardType};
use vizier_rules::{
    ActionKind, Capability, MAXIMUM_BOUNDED_ITEMS, Operation, ProgramKind, ValueType,
};

pub(crate) enum ManaSequence {
    TapAndEmpty,
    Transfer,
}

pub(super) fn lower(
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<super::NodeBody> {
    let [target] = announcement.targets.as_slice() else {
        return None;
    };
    if target.chooser.is_some()
        || !target.constraints.is_empty()
        || target.distribute.is_some()
        || target.slot.0 != 0
        || !matches!(target.kind, ir::TargetKind::Player)
        || !matches!(target.count, ir::Count::Exactly(ir::Expr::Constant(1)))
        || !matches!(target.filter, ir::ObjectFilter::Any)
        || !matches!(target.players, Some(ir::PlayerSet::All))
    {
        return None;
    }
    let program = match sequence(&body.instructions)? {
        ManaSequence::Transfer => crate::compiler_mana::transfer_program(),
        ManaSequence::TapAndEmpty => {
            let mut scope = super::bindings::Scope::default();
            let player = scope.emitter.target(ValueType::Target);
            scope.emitter.require(Capability::TargetValidation);
            scope.emitter.push(Operation::ValidateTarget {
                target: player,
                target_spec: 1,
            });
            let mana_only = scope.emitter.register(ValueType::Bool);
            scope.emitter.push(Operation::ConstBool {
                out: mana_only,
                value: false,
            });
            super::operation::apply(
                &mut scope,
                ActionKind::TapLandsControlledByTargetPlayer,
                vec![player, mana_only],
                MAXIMUM_BOUNDED_ITEMS,
            );
            super::operation::apply(
                &mut scope,
                ActionKind::EmptyTargetPlayerManaPool,
                vec![player],
                1,
            );
            scope.emitter.finish(ProgramKind::Resolution)
        }
    };
    Some(super::NodeBody {
        targets: vec![crate::ability_spec::one(crate::TargetSpecPredicate::Player)],
        ..super::NodeBody::from_program(program)
    })
}

pub(crate) fn sequence(instructions: &[ir::Instruction]) -> Option<ManaSequence> {
    tap_lands_and_empty_mana(instructions).or_else(|| forced_land_mana_transfer(instructions))
}

fn first_player(players: &ir::PlayerSet) -> bool {
    matches!(
        players,
        ir::PlayerSet::One(ir::PlayerRef::Target {
            slot: ir::TargetSlot(0),
            index: 0
        })
    )
}

fn tap_lands_and_empty_mana(instructions: &[ir::Instruction]) -> Option<ManaSequence> {
    use ir::{Instruction::Effect, Operation};
    let [
        Effect {
            operation:
                Operation::SetTapped {
                    objects,
                    tapped: true,
                },
            ..
        },
        Effect {
            operation:
                Operation::Keyword {
                    actor,
                    action: ir::KeywordAction::LoseUnspentMana,
                },
            ..
        },
    ] = instructions
    else {
        return None;
    };
    (target_controlled_lands(objects) && first_player(actor)).then_some(ManaSequence::TapAndEmpty)
}

fn forced_land_mana_transfer(instructions: &[ir::Instruction]) -> Option<ManaSequence> {
    use ir::{
        Instruction::Effect, KeywordAction, ManaProduction, ObjectKeywordAction, Operation,
        PlayerRef, PlayerSet,
    };
    let [
        Effect {
            operation:
                Operation::KeywordEach {
                    actor: activator,
                    action: ObjectKeywordAction::ActivateManaAbility,
                    objects,
                },
            ..
        },
        Effect {
            operation:
                Operation::Keyword {
                    actor: loser,
                    action: KeywordAction::LoseUnspentMana,
                },
            result: lost,
        },
        Effect {
            operation:
                Operation::AddMana {
                    players: PlayerSet::One(PlayerRef::AbilityController),
                    mana: ManaProduction::LostThisWay(receipt),
                    restriction: None,
                },
            ..
        },
    ] = instructions
    else {
        return None;
    };
    (first_player(activator)
        && target_controlled_lands(objects)
        && first_player(loser)
        && lost.0 != u32::MAX
        && receipt.0 == lost.0)
        .then_some(ManaSequence::Transfer)
}

fn target_controlled_lands(objects: &ir::ObjectSet) -> bool {
    use ir::ObjectFilter as Filter;
    let Some(Filter::AllOf(filters)) = objects.battlefield_filter() else {
        return false;
    };
    matches!(
        filters.as_slice(),
        [Filter::CardType(CardType::Land), Filter::ControlledBy(controller)]
            | [Filter::ControlledBy(controller), Filter::CardType(CardType::Land)]
            if first_player(controller)
    )
}
