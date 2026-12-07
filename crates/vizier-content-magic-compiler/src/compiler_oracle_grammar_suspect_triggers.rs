//! Recognize ordinary enter/leave triggers with typed Suspect actions.
use super::super::{
    Lowered, entry_target, is_source_entry, lone_target_slot, single_operation, target_domain,
    unannounced, zone_triggers,
};
use crate::{
    AbilityAst, AbilityZone, EffectPrimitive, EffectRecipient, EffectSpec, NumberExpr,
    PermanentType, TargetSpecPredicate,
};
use oracle_ir_grammar::model::{ir, mtg_types::CardType};

pub(super) fn lower(
    event: &ir::EventSpec,
    announcement: &ir::Announcement,
    body: &ir::Program,
    reminder: bool,
) -> Option<Lowered> {
    use ir::{
        Count, EventZone, Expr, Instruction, ObjectFilter, ObjectKeywordAction, ObjectKind,
        ObjectSet, Operation, PlayerRef, PlayerSet, ZoneScope,
    };
    if is_source_entry(event)
        && unannounced(announcement)
        && matches!(
            single_operation(body),
            Some(Operation::KeywordEach {
                actor: PlayerSet::One(PlayerRef::AbilityController),
                action: ObjectKeywordAction::Unsuspect,
                objects: ObjectSet::Zone {
                    kind: ObjectKind::Permanent,
                    scope: ZoneScope::Shared(EventZone::Battlefield),
                    filter: ObjectFilter::CardType(CardType::Creature),
                },
            })
        )
    {
        let syntax = "object.unsuspect.source_enters";
        return Some((
            crate::compiler_triggers::source_entry_trigger_ast(
                None,
                None,
                vec![crate::compiler_suspect::unsuspect_set(
                    crate::compiler_object_set::creature_selector(None, None),
                )],
            ),
            syntax,
            syntax,
        ));
    }
    if !zone_triggers::is_source_death(event) {
        return None;
    }
    let target = lone_target_slot(announcement)?;
    if target.slot.0 != 0
        || !matches!(target.count, Count::UpTo(Expr::Constant(1)))
        || !target_domain(target, &ObjectKind::Permanent, EventZone::Battlefield)
        || entry_target::opponent_permanent(&target.filter)?
            != TargetSpecPredicate::OpponentPermanentTypes(vec![PermanentType::Creature])
    {
        return None;
    }
    let [
        Instruction::Effect {
            operation:
                Operation::GainLife {
                    players: PlayerSet::One(PlayerRef::AbilityController),
                    amount: Expr::Constant(amount),
                },
            ..
        },
        Instruction::Effect {
            operation:
                Operation::KeywordEach {
                    actor: PlayerSet::One(PlayerRef::AbilityController),
                    action: ObjectKeywordAction::Suspect,
                    objects: ObjectSet::Targets(ir::TargetSlot(0)),
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if !(1..=i64::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)).contains(amount) {
        return None;
    }
    let mut ast = crate::compiler_triggers::source_zone_change_effect_ast(
        Some(AbilityZone::Battlefield),
        Some(AbilityZone::Graveyard),
        EffectSpec::Primitive(EffectPrimitive::LifeGain {
            amount: NumberExpr::Constant(*amount),
            recipient: EffectRecipient::AbilityController,
        }),
    );
    let AbilityAst::TriggeredEffects {
        targets, effects, ..
    } = &mut ast
    else {
        return None;
    };
    let mut chosen = crate::ability_spec::one(TargetSpecPredicate::OpponentPermanentTypes(vec![
        PermanentType::Creature,
    ]));
    chosen.minimum = 0;
    targets.push(chosen);
    effects.push(EffectSpec::Primitive(EffectPrimitive::AssignDesignation {
        designation: crate::ObjectDesignation::Suspected,
        recipient: EffectRecipient::Target,
        optional: false,
    }));
    let syntax = if reminder {
        "object.suspect.source_dies_reminder"
    } else {
        "object.suspect.source_dies"
    };
    Some((ast, syntax, syntax))
}

#[cfg(test)]
mod tests {
    #[test]
    fn complete_absolving_lammasu_lowers_and_renders_exactly() {
        let source = include_str!("testdata/absolving-lammasu-source.jsonl");
        let rules = crate::default_ruleset().unwrap();
        let compiled = crate::compile_oracle_fixture(source, &rules).unwrap();
        let clearance = vizier_content_magic::suspect_program::clear_battlefield_creatures();
        let death = vizier_content_magic::suspect_program::gain_life_then_suspect(3).unwrap();
        for program in [&clearance, &death] {
            assert!(compiled.abilities.iter().any(|a| &a.program == program));
        }
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&compiled)).unwrap();
        let catalog = crate::build_catalog(vec![compiled], &linked).unwrap();
        let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        let rendered = report.plain_text(&catalog).unwrap();
        assert_eq!(
            rendered.trim(),
            serde_json::from_str::<serde_json::Value>(source).unwrap()["oracle_text"]
                .as_str()
                .unwrap()
                .trim()
        );
    }
}
