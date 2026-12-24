use super::{
    ActionKind, Lowered, Lowering, MAXIMUM_BOUNDED_ITEMS, NodeCapability, Scope, apply, ir,
};

pub(super) fn combat_partition_operand(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
) -> Lowered<()> {
    use super::super::bindings::CombatPartition;
    use ir::{ObjectFilter as Filter, ObjectRef, PlayerRef, PlayerSet};
    use oracle_ir_grammar::model::mtg_types::CardType;
    if let Some(CombatPartition::Defender(defender)) = scope.combat_partition {
        if let ir::Operation::Piles {
            actor: PlayerSet::One(PlayerRef::Bound(actor)),
            objects,
            names,
            count: None,
            chooser: None,
        } = operation
            && actor.0 == defender
            && names.as_slice() == ["Left", "Right"]
            && matches!(objects.battlefield_filter(), Some(Filter::AllOf(parts)) if matches!(parts.as_slice(),
                [Filter::CardType(CardType::Creature), Filter::ControlledBy(PlayerSet::One(PlayerRef::Bound(controller))), Filter::Not(flying)]
                    if controller.0 == defender && matches!(flying.as_ref(), Filter::HasKeyword(ir::Keyword::Flying))))
        {
            scope.combat_partition = Some(CombatPartition::Divided);
            return Ok(());
        }
    } else if let Some(CombatPartition::Attacker(attacker)) = scope.combat_partition {
        if let ir::Operation::ChoosePile {
            actor: PlayerSet::One(PlayerRef::AbilityController),
            from: None,
            names,
            object: Some(ObjectRef::Bound(object)),
            random: false,
            then: None,
        } = operation
            && object.0 == attacker
            && names.as_slice() == ["Left", "Right"]
        {
            scope.combat_partition = Some(CombatPartition::Chosen(attacker));
            return Ok(());
        }
    } else if let Some(CombatPartition::Chosen(attacker)) = scope.combat_partition
        && let ir::Operation::CreateContinuousEffect {
            source: ObjectRef::Source,
            affected: ir::EffectSubjects::Objects(ir::ObjectSet::One(ObjectRef::Bound(object))),
            changes,
            duration: ir::Duration::EndOfCombat,
            evaluation: ir::EffectEvaluation::LiveObjects,
        } = operation
        && object.0 == attacker
        && matches!(changes.as_slice(), [ir::Change::Rule(ir::RuleChange::Prohibit(ir::ObjectAction::BeBlocked(Filter::Not(except))))]
                if matches!(except.as_ref(), Filter::AnyOf(allowed) if matches!(allowed.as_slice(),
                    [Filter::AllOf(pile), Filter::AllOf(flyers)]
                        if matches!(pile.as_slice(), [Filter::CardType(CardType::Creature), Filter::InPile(Some(ObjectRef::Bound(bound)))] if bound.0 == attacker)
                        && matches!(flyers.as_slice(), [Filter::CardType(CardType::Creature), Filter::HasKeyword(ir::Keyword::Flying)]))))
    {
        let controller = scope.controller();
        apply(
            scope,
            ActionKind::PartitionDefendersAndRestrictBlocks,
            vec![controller],
            MAXIMUM_BOUNDED_ITEMS,
        );
        scope.combat_partition = Some(CombatPartition::Complete);
        return Ok(());
    }
    Err(lowering.refuse(
        "Operation",
        operation,
        NodeCapability::Binding("combat partition operand"),
    ))
}
