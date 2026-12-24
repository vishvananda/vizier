use super::{Extent, Lowering, NodeCapability, Scope, ir};
/// Every receipt produced in the sequence needs a matching consumer.
pub(super) fn check(lowering: &mut Lowering, scope: &mut Scope, program: &ir::Program) -> bool {
    let mut refused = false;
    if scope.chosen_damage_source.is_some() {
        lowering.refuse(
            "Program",
            program,
            NodeCapability::Engine(
                "a chosen source of damage for an effect other than such a shield",
            ),
        );
        refused = true;
    }
    for (unused, reason) in [
        (
            scope.extent == Extent::Whole && scope.arrival_grant.take().is_some(),
            "unfinished arrival grant",
        ),
        (
            scope.extent == Extent::Whole && scope.departure_pair.take().is_some(),
            "unpaired departure subscription",
        ),
        (scope.top_play_move.take().is_some(), "unconsumed top exile"),
        (
            scope.extent == Extent::Whole && scope.aura_host_return.take().is_some(),
            "unconsumed returned host",
        ),
        (
            scope.conversion_payment.take().is_some(),
            "unconsumed conversion payment",
        ),
        (
            scope.source_counter_choice.take().is_some(),
            "unconsumed source counter choice",
        ),
        (scope.called_flip.take().is_some(), "unconsumed called coin"),
        (
            scope.called_series.take().is_some(),
            "unconsumed called coin series",
        ),
        (
            scope.extent == Extent::Whole && scope.spent_x_face_down.take().is_some(),
            "unfinished spent X face-down choice",
        ),
        (
            scope
                .counter_control
                .is_some_and(|stage| stage != super::super::bindings::CounterControl::Complete),
            "unfinished counter and control operands",
        ),
        (
            scope.damage_death_move.take().is_some(),
            "unconsumed damage death move",
        ),
        (
            scope.tapped_basic_lands.take().is_some(),
            "unconsumed tapped land result",
        ),
        (
            scope.milled_creatures.take().is_some(),
            "missing mill consumer",
        ),
        (
            scope.extent == Extent::Whole && scope.alternate_top.take().is_some(),
            "unconsumed alternate top receipt",
        ),
        (
            scope.named_top.take().is_some(),
            "unfinished named top-card observation",
        ),
        (
            scope.consultation.take().is_some(),
            "unfinished named library consultation",
        ),
        (
            scope.exile_draw.take().is_some(),
            "unconsumed exile transition",
        ),
        (
            scope.object_coins.take().is_some(),
            "unconsumed object coins",
        ),
        (
            scope.attached_artifact_copy.take().is_some(),
            "unconsumed attached artifact copy",
        ),
        (
            scope.face_down_top_exile.take().is_some(),
            "unconsumed face-down exile",
        ),
        (
            scope.cloak_disguise_pile.take().is_some(),
            "unconsumed cloak disguise pile",
        ),
    ] {
        if unused {
            lowering.refuse("Program", program, NodeCapability::Binding(reason));
            refused = true;
        }
    }
    if scope.sacrifice_receipt.take().is_some() || scope.sacrifice_subtype.take().is_some() {
        lowering.refuse(
            "Program",
            program,
            NodeCapability::Binding("unconsumed sacrifice receipt"),
        );
        refused = true;
    }
    if scope.cloak_target_pile.take().is_some() {
        lowering.refuse(
            "Program",
            program,
            NodeCapability::Binding("unconsumed cloak pile"),
        );
        refused = true;
    }
    if scope.library_decision.take().is_some() {
        lowering.refuse(
            "Program",
            program,
            NodeCapability::Binding("unfinished private library decision"),
        );
        refused = true;
    }
    if matches!(
        scope.payment.as_ref().map(|payment| &payment.cost),
        Some(crate::ResolutionPaymentCostSpec::PerSelectedPermanent { .. })
    ) && !scope.selections.is_empty()
    {
        lowering.refuse(
            "Program",
            program,
            NodeCapability::Binding("unused paid selection"),
        );
        refused = true;
    }
    if scope.random_opponent {
        lowering.refuse(
            "Program",
            program,
            NodeCapability::Binding("unused random opponent"),
        );
        scope.random_opponent = false;
        refused = true;
    }
    if scope.fixed_coins.take().is_some() {
        lowering.refuse(
            "Program",
            program,
            NodeCapability::Binding("unfinished fixed coin batch"),
        );
        refused = true;
    }
    if matches!(
        scope.library_transfer,
        Some(super::super::library_transfer::LibraryTransfer::Pending { .. })
    ) {
        lowering.refuse(
            "Program",
            program,
            NodeCapability::Binding("unconsumed library transfer"),
        );
        refused = true;
    }
    scope.top_play_candidate = false;
    if scope.evidence_receipt.take().is_some() {
        lowering.refuse(
            "Program",
            program,
            NodeCapability::Binding("unconsumed evidence receipt"),
        );
        refused = true;
    }
    if scope.attached_payment.take().is_some() {
        lowering.refuse(
            "Program",
            program,
            NodeCapability::Binding("unconsumed attached payment"),
        );
        refused = true;
    }
    if scope.counter_payment.take().is_some() {
        lowering.refuse(
            "Program",
            program,
            NodeCapability::Binding("unconsumed counter payment"),
        );
        refused = true;
    }
    if scope.batch_payment.take().is_some() {
        lowering.refuse(
            "Program",
            program,
            NodeCapability::Binding("unconsumed batch payment"),
        );
        refused = true;
    }
    if scope.variable_payment.is_some() {
        lowering.refuse(
            "Program",
            program,
            NodeCapability::Binding("unused variable payment"),
        );
        refused = true;
    }
    if std::mem::take(&mut scope.creature_damage_protection) {
        lowering.refuse(
            "Program",
            program,
            NodeCapability::Binding("unconsumed creature damage protection"),
        );
        refused = true;
    }
    if !scope.in_repeated_choice && scope.repeated_choice.take().is_some() {
        lowering.refuse(
            "Program",
            program,
            NodeCapability::Binding("unconsumed repeated choice"),
        );
        refused = true;
    }
    refused
}
