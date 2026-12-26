//! "Reinforce X": the number of counters is the X that the reinforce cost
//! announces (rules 702.77a and 107.3a). It is an ordinary activated ability
//! with X in its cost, so the activated frame lowers it, from the hand and
//! with the source discarded.
use oracle_ir::counter::CounterKind;
use oracle_ir_grammar::model::ir;
use oracle_ir_grammar::model::mtg_types::CardType;

use super::context::{Lowered, Lowering};
use super::frame::{self, NodeAbility};

pub(super) fn lower(lowering: &mut Lowering, cost: &ir::Cost) -> Lowered<NodeAbility> {
    let creature = ir::TargetSpec {
        slot: ir::TargetSlot(0),
        kind: ir::TargetKind::Object(ir::ObjectDomain {
            kind: ir::ObjectKind::Permanent,
            zones: vec![ir::EventZone::Battlefield],
        }),
        count: ir::Count::Exactly(ir::Expr::Constant(1)),
        filter: ir::ObjectFilter::CardType(CardType::Creature),
        players: None,
        distribute: None,
        constraints: Vec::new(),
        chooser: None,
    };
    let counters = ir::Operation::PutCounters {
        placements: vec![ir::CounterPlacement {
            recipients: ir::Recipients::Objects(ir::ObjectSet::One(ir::ObjectRef::Target {
                slot: ir::TargetSlot(0),
                index: 0,
            })),
            kind: CounterKind::PowerToughness(1, 1),
            amount: ir::Expr::AnnouncedX,
            selection: None,
        }],
    };
    let ability = ir::Ability::Activated {
        origin: ir::ActivationOrigin::Ordinary,
        cost: cost.clone(),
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
            targets: vec![creature],
            modes: None,
        },
        body: ir::Program {
            instructions: vec![ir::Instruction::Effect {
                result: ir::ResultId(u32::MAX),
                operation: counters,
            }],
        },
    };
    frame::lower_ability(lowering, &ability)
}
