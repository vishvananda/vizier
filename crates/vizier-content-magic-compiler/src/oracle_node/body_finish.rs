//! Check that every instruction with a deferred consumer has been paired.
use super::{Extent, Lowered, Lowering, NodeCapability, Scope, draw_settlement, ir};
use crate::oracle_node::bindings::Resolution;
use vizier_rules::{ActionKind, Operation};

pub(super) fn check(
    lowering: &mut Lowering,
    scope: &mut Scope,
    program: &ir::Program,
    mut result: Lowered<()>,
) -> Lowered<()> {
    // Only the resolution cursor commits a counter change before a later read.
    if scope.extent == Extent::Whole
        && scope.counts_after_change
        && scope
            .emitter
            .effects()
            .any(vizier_rules::choice_prefix::bypasses_cursor)
    {
        result = Err(lowering.refuse(
            "Program",
            program,
            NodeCapability::Engine("count after counter change"),
        ));
    }
    if scope.extent == Extent::Whole && scope.combat_partition.take().is_some() {
        result = Err(lowering.refuse(
            "Program",
            program,
            NodeCapability::Binding("unfinished combat partition"),
        ));
    }
    if scope.extent == Extent::Whole && scope.life_stakes.take().is_some() {
        result = Err(lowering.refuse(
            "Program",
            program,
            NodeCapability::Binding("unfinished life stakes"),
        ));
    }
    if scope.extent == Extent::Whole && scope.coordinated_taps.take().is_some() {
        result = Err(lowering.refuse(
            "Program",
            program,
            NodeCapability::Binding("unfinished coordinated selection"),
        ));
    }
    if scope.extent == Extent::Whole && scope.copy_creation.take().is_some() {
        result = Err(lowering.refuse(
            "Program",
            program,
            NodeCapability::Binding("unconsumed copy creation"),
        ));
    }
    if scope.extent == Extent::Whole
        && scope
            .target_mana_payment
            .is_some_and(|(_, stage)| stage != 3)
    {
        result = Err(lowering.refuse(
            "Program",
            program,
            NodeCapability::Binding("unconsumed target payment"),
        ));
    }
    if scope.extent == Extent::Whole
        && scope.draw_settlement.is_some()
        && !matches!(
            scope.draw_settlement,
            Some(draw_settlement::Stage::Complete)
        )
    {
        result = Err(lowering.refuse(
            "Program",
            program,
            NodeCapability::Binding("unfinished drawn-card settlement"),
        ));
    }
    if scope.extent == Extent::Whole
        && scope
            .destruction_payment
            .take()
            .is_some_and(|stage| stage.payment.is_some())
    {
        result = Err(lowering.refuse(
            "Program",
            program,
            NodeCapability::Binding("unconsumed destroyed object payments"),
        ));
    }
    if scope.extent == Extent::Whole && scope.sacrifice_power_damage.take().is_some() {
        result = Err(lowering.refuse(
            "Program",
            program,
            NodeCapability::Binding("unconsumed sacrifice power damage"),
        ));
    }
    if scope.extent == Extent::Whole && scope.damage_sacrifice.take().is_some() {
        result = Err(lowering.refuse(
            "Program",
            program,
            NodeCapability::Binding("unconsumed sacrifice receipt"),
        ));
    }
    if scope.extent == Extent::Whole && scope.registered_attack_player.is_some() {
        result = Err(lowering.refuse(
            "Program",
            program,
            NodeCapability::Binding("registered attack player consumer"),
        ));
    }
    if scope.extent == Extent::Whole && scope.hand_exchange.take().is_some() {
        result = Err(lowering.refuse(
            "Program",
            program,
            NodeCapability::Binding("unconsumed hand exchange"),
        ));
    }
    if scope.extent == Extent::Whole && scope.connive_group.take().is_some() {
        result = Err(lowering.refuse(
            "Program",
            program,
            NodeCapability::Binding("connive subset consumer"),
        ));
    }
    if scope.extent == Extent::Whole && scope.color_choice_payment.take().is_some() {
        result = Err(lowering.refuse(
            "Program",
            program,
            NodeCapability::Binding("unconsumed color choice payment"),
        ));
    }
    if scope.private_hand_choice.is_some() {
        result = Err(lowering.refuse(
            "Program",
            program,
            NodeCapability::Binding("unconsumed private hand choice"),
        ));
    }
    if scope.hand_symbols.is_some() {
        result = Err(lowering.refuse(
            "Program",
            program,
            NodeCapability::Binding("unconsumed hand selection"),
        ));
    }
    if scope.extent == Extent::Whole && scope.untap_payment.take().is_some() {
        result = Err(lowering.refuse(
            "Program",
            program,
            NodeCapability::Binding("unconsumed untap payment"),
        ));
    }
    if scope.extent == Extent::Whole && scope.step_host_payment.is_some() {
        result = Err(lowering.refuse(
            "Program",
            program,
            NodeCapability::Binding("unconsumed step payment"),
        ));
    }
    if scope.extent == Extent::Whole && scope.source_ante_payment.is_some() {
        result = Err(lowering.refuse(
            "Program",
            program,
            NodeCapability::Binding("unconsumed source ante payment"),
        ));
    }
    if scope.extent == Extent::Whole && scope.tap_mana_payment.is_some() {
        result = Err(lowering.refuse(
            "Program",
            program,
            NodeCapability::Binding("unconsumed tap payment"),
        ));
    }
    if scope.extent == Extent::Whole && scope.attached_destroy_pending {
        result = Err(lowering.refuse(
            "Program",
            program,
            NodeCapability::Binding("unconsumed attached destruction"),
        ));
    }
    if scope.extent == Extent::Whole && scope.source_counter_removal.is_some() {
        result = Err(lowering.refuse(
            "Program",
            program,
            NodeCapability::Engine("source counter removal that no instruction reads"),
        ));
    }
    if scope.extent == Extent::Whole && scope.attached_counter.is_some() {
        result = Err(lowering.refuse(
            "Program",
            program,
            NodeCapability::Binding("unconsumed attached counter placement"),
        ));
    }
    if scope.extent == Extent::Whole
        && scope.source_combat_marker
        && !scope.continuous.is_empty()
        && !combat_prevention_pair(program)
    {
        result = Err(lowering.refuse(
            "Program",
            program,
            NodeCapability::Engine(
                "source combat prevention with unproved additional instructions",
            ),
        ));
    }
    if scope.extent == Extent::Whole
        && scope.source_combat_marker
        && !scope.emitter.source_combat_marker_isolated()
    {
        result = Err(lowering.refuse(
            "Program",
            program,
            NodeCapability::Engine(
                "source combat prevention beside another instruction that captures",
            ),
        ));
    }
    // A payment of the resolution is no operation of the body, so the count
    // of the waits before an attacking entry does not see it. After it, a
    // choice of cards would be a second decision.
    if scope.payment.is_some()
        && scope.emitter.effects().any(puts_attacking)
        && scope.emitter.effects().any(chooses_cards)
    {
        result = Err(lowering.refuse(
            "Program",
            program,
            NodeCapability::Engine("attacking entry after another decision"),
        ));
    }
    // The engine runs a program after its earlier decision only for an
    // ability. No resolution owner of a spell asks such a decision first.
    if scope.resolution == Resolution::Spell
        && (scope.controller_sacrifice.is_some()
            || scope.object_choice.is_some()
            || scope.number_choice.is_some())
        && scope.emitter.effects().any(puts_attacking)
    {
        result = Err(lowering.refuse(
            "Program",
            program,
            NodeCapability::Engine("attacking entry after a spell decision"),
        ));
    }
    result
}

fn combat_prevention_pair(program: &ir::Program) -> bool {
    matches!(
        program.instructions.as_slice(),
        [
            ir::Instruction::Effect {
                operation: ir::Operation::CreateReplacement { .. },
                ..
            },
            ir::Instruction::Effect {
                operation: ir::Operation::CreateContinuousEffect { .. },
                ..
            },
        ]
    )
}

/// Whether the operation, or one inside it, asks for a choice of cards. The
/// work is linear in the program.
fn chooses_cards(operation: &Operation) -> bool {
    matches!(
        operation,
        Operation::ApplyAction {
            kind: ActionKind::ObjectSelection | ActionKind::BindLibrarySelection,
            ..
        }
    ) || vizier_rules::register_flow::blocks(operation)
        .into_iter()
        .any(|block| block.iter().any(chooses_cards))
}

/// Whether the operation, or one inside it, asks what an entering creature
/// attacks. The work is linear in the program.
fn puts_attacking(operation: &Operation) -> bool {
    matches!(
        operation,
        Operation::ApplyAction {
            kind: ActionKind::PutAttackingWithChoice,
            ..
        }
    ) || vizier_rules::register_flow::blocks(operation)
        .into_iter()
        .any(|block| block.iter().any(puts_attacking))
}
