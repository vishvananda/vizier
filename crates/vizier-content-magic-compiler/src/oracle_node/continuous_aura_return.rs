use oracle_ir_grammar::model::ir;

/// Lower the independently stated removal and granted ability on an arrival.
pub(in super::super) fn aura_return_fact(
    operation: &ir::Operation,
) -> Option<super::super::bindings::AuraReturnFact> {
    use super::super::bindings::AuraReturnFact as Fact;
    use oracle_ir_grammar::model::mtg_types::CardType;
    let ir::Operation::CreateContinuousEffect {
        source: ir::ObjectRef::Source,
        affected: ir::EffectSubjects::Objects(ir::ObjectSet::One(object)),
        changes,
        duration: ir::Duration::Indefinite,
        evaluation: ir::EffectEvaluation::Snapshot,
    } = operation
    else {
        return None;
    };
    let result = super::super::objects::battlefield_arrival(object)?;
    let [
        ir::Change::LosesAbility(lost),
        ir::Change::GrantAbility(granted),
    ] = changes.as_slice()
    else {
        return None;
    };
    if !matches!(lost.as_ref(), ir::Operand::Term { family, form, operands }
        if family == "CheckHasable" && form == "Enchant"
        && matches!(operands.as_slice(), [ir::Operand::Objects(objects)]
        if matches!(objects.battlefield_filter(), Some(ir::ObjectFilter::CardType(CardType::Creature)))))
    {
        return None;
    }
    Some(Fact::Change {
        result,
        damage: super::super::trigger::noted_upkeep_damage(granted)?,
    })
}
