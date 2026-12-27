//! "You may remove a loyalty counter from a planeswalker you control rather
//! than pay this Vehicle's crew cost" (rules 118.9 and 702.122a). The
//! activation that pays the stated cost is a second activated ability of the
//! Vehicle with the body of crew, so the activated frame lowers it.
use oracle_ir_grammar::model::ir;
use oracle_ir_grammar::model::mtg_types::CardType;

/// The second ability, for a static that states another crew cost of its own
/// source. `None` is another static.
pub(super) fn activation(ability: &ir::Ability) -> Option<ir::Ability> {
    let ir::Ability::Static {
        kind: ir::StaticKind::Ordinary,
        affected: ir::EffectSubjects::Players(ir::PlayerSet::One(ir::PlayerRef::AbilityController)),
        changes,
    } = ability
    else {
        return None;
    };
    let [
        ir::Change::PlayerRule(ir::PlayerRule::KeywordCost {
            keyword: ir::CostedKeyword::Crew,
            cards: ir::ObjectFilter::SameObject(ir::ObjectRef::Source),
            change: ir::KeywordCostChange::Alternate(price),
            per: None,
            first_each_turn: false,
        }),
    ] = changes.as_slice()
    else {
        return None;
    };
    let ir::Operand::Cost(cost) = price.as_ref() else {
        return None;
    };
    let becomes_creature = ir::Operation::CreateContinuousEffect {
        source: ir::ObjectRef::Source,
        affected: ir::EffectSubjects::Objects(ir::ObjectSet::One(ir::ObjectRef::Source)),
        changes: vec![
            ir::Change::AddCardType(CardType::Artifact),
            ir::Change::AddCardType(CardType::Creature),
        ],
        duration: ir::Duration::EndOfTurn,
        evaluation: ir::EffectEvaluation::Snapshot,
    };
    Some(ir::Ability::Activated {
        origin: ir::ActivationOrigin::Ordinary,
        cost: paid_by_the_controller(cost),
        limits: ir::ActivationLimits {
            once: false,
            once_each_turn: false,
            sorcery: false,
            condition: None,
            activators: None,
            keyword: None,
            modifiers: Vec::new(),
        },
        announcement: ir::Announcement {
            targets: Vec::new(),
            modes: None,
        },
        body: ir::Program {
            instructions: vec![ir::Instruction::Effect {
                result: ir::ResultId(u32::MAX),
                operation: becomes_creature,
            }],
        },
    })
}

/// The player whom the static affects pays, and the controller of the
/// ability is that player.
fn paid_by_the_controller(cost: &ir::Cost) -> ir::Cost {
    let mut cost = cost.clone();
    for part in &mut cost.parts {
        if let ir::CostPart::RemoveCounters { removals } = part {
            for removal in removals {
                if matches!(removal.player, ir::PlayerRef::Affected) {
                    removal.player = ir::PlayerRef::AbilityController;
                }
            }
        }
    }
    cost
}
