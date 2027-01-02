//! "Whenever equipped creature deals combat damage to a player, you may
//! sacrifice it": a body that sacrifices the dealing creature needs a trigger
//! that keeps it (rules 603.10a and 608.2h). The plain observers of an
//! attached creature keep the damaged player alone.
use super::context::{Lowered, Lowering};
use super::event_subject::ObservedPermanent;
use super::trigger::{self, NodeTrigger, is_attached_host, is_source};
use oracle_ir_grammar::model::ir;
use oracle_ir_grammar::model::visit::{Visitor, Walk as _};

/// Lower the event of a triggered ability. Its watch keeps the dealer of each
/// hit where the body sacrifices that creature, or names it while the plain
/// observer keeps the damaged player alone.
pub(super) fn lower_event(
    lowering: &mut Lowering,
    event: &ir::EventSpec,
    body: &ir::Program,
    announcement: &ir::Announcement,
    condition: Option<&ir::Condition>,
) -> Lowered<NodeTrigger> {
    let mut named = EventValue { found: false };
    body.walk(&mut named);
    announcement.walk(&mut named);
    if let Some(condition) = condition {
        condition.walk(&mut named);
    }
    // A name that this list misses cannot drop a value that the program reads:
    // a trigger without its captures supplies no player, so the binding
    // refuses the read.
    lowering.event_unread = !named.found;
    let attached = names_attached_dealer(event);
    let trigger = lower_keeping(lowering, event, attached && sacrifices_subject(body));
    match trigger {
        Ok(trigger)
            if attached
                && names_event_object(body)
                && ObservedPermanent::available(&trigger, announcement).is_none() =>
        {
            lower_keeping(lowering, event, true)
        }
        trigger => trigger,
    }
}

fn lower_keeping(
    lowering: &mut Lowering,
    event: &ir::EventSpec,
    keeps: bool,
) -> Lowered<NodeTrigger> {
    let outer = std::mem::replace(&mut lowering.keeps_dealer, keeps);
    let trigger = lowering.field("event", |lowering| trigger::lower_event(lowering, event));
    lowering.keeps_dealer = outer;
    trigger
}

/// Any value that the event of the trigger supplies.
struct EventValue {
    found: bool,
}

impl Visitor for EventValue {
    fn object_ref(&mut self, object: &ir::ObjectRef) -> bool {
        self.found |= matches!(
            object,
            ir::ObjectRef::EventSubject
                | ir::ObjectRef::EventOther
                | ir::ObjectRef::EventDestination
                | ir::ObjectRef::EventStackObject
                | ir::ObjectRef::Discarded
                | ir::ObjectRef::Damage(_)
        );
        !self.found
    }

    fn object_set(&mut self, objects: &ir::ObjectSet) -> bool {
        self.found |= matches!(
            objects,
            ir::ObjectSet::Damage(_)
                | ir::ObjectSet::DamageSources(_)
                | ir::ObjectSet::EventGroup
                | ir::ObjectSet::EventGroupDeparture
                | ir::ObjectSet::EventDepartureAuras
        );
        !self.found
    }

    fn player_ref(&mut self, player: &ir::PlayerRef) -> bool {
        self.found |= matches!(
            player,
            ir::PlayerRef::EventSubject | ir::PlayerRef::EventOtherPlayer
        );
        !self.found
    }

    fn expr(&mut self, value: &ir::Expr) -> bool {
        self.found |= matches!(
            value,
            ir::Expr::EventAmount
                | ir::Expr::EventActivationX
                | ir::Expr::EventActivationCountersRemoved { .. }
        );
        !self.found
    }

    fn condition(&mut self, condition: &ir::Condition) -> bool {
        self.found |= matches!(condition, ir::Condition::EventWasSacrifice);
        !self.found
    }
}

struct EventObject {
    found: bool,
}

impl Visitor for EventObject {
    fn object_ref(&mut self, object: &ir::ObjectRef) -> bool {
        self.found |= matches!(object, ir::ObjectRef::EventSubject);
        !self.found
    }

    /// The plain observer reads "its controller" from the attachment.
    fn player_ref(&mut self, player: &ir::PlayerRef) -> bool {
        !self.found && !matches!(player, ir::PlayerRef::ControllerOf(_))
    }
}

fn names_event_object(body: &ir::Program) -> bool {
    let mut visitor = EventObject { found: false };
    body.walk(&mut visitor);
    visitor.found
}

/// "This creature or equipped creature": an object is never attached to
/// itself (rule 301.5c), so no damage has both dealers, and the two watches
/// of one ability may see the same recipients (rule 603.2c).
pub(super) fn disjoint_dealers(ability: &ir::Ability) -> bool {
    let ir::Ability::Triggered {
        event: ir::EventSpec::AnyOf(events),
        ..
    } = ability
    else {
        return false;
    };
    let [ir::EventSpec::Damage(first), ir::EventSpec::Damage(second)] = events.as_slice() else {
        return false;
    };
    let pair = |attached: &ir::DamageEvent, source: &ir::DamageEvent| {
        is_attached_host(&attached.sources) && is_source(&source.sources)
    };
    pair(first, second) || pair(second, first)
}

fn names_attached_dealer(event: &ir::EventSpec) -> bool {
    if let ir::EventSpec::Damage(damage) = event {
        return is_attached_host(&damage.sources);
    }
    if let ir::EventSpec::AnyOf(events) = event {
        return events.iter().any(names_attached_dealer);
    }
    false
}

fn sacrifices_subject(body: &ir::Program) -> bool {
    body.instructions.iter().any(|instruction| {
        let ir::Instruction::Effect { operation, .. } = instruction else {
            return false;
        };
        let ir::Operation::PayCost { cost, .. } = operation else {
            return false;
        };
        cost.parts.iter().any(|part| {
            matches!(
                part,
                ir::CostPart::Sacrifice {
                    objects: ir::ObjectSet::One(ir::ObjectRef::EventSubject),
                    ..
                }
            )
        })
    })
}

#[cfg(test)]
mod tests {
    use crate::oracle_node::CompilePath;

    fn lowers(type_line: &str, text: &str) -> bool {
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let rules = crate::default_ruleset().unwrap();
        let source = crate::oracle_node::tests::probe_source(type_line, text);
        let (path, result) = compiler.compile_with_path(&source, &rules);
        path == CompilePath::Node && result.is_ok()
    }

    #[test]
    fn a_body_that_names_the_enchanted_dealer_keeps_it() {
        assert!(lowers(
            "Enchantment — Aura",
            "Enchant creature\nWhenever enchanted creature deals combat damage to an opponent, it deals that much damage to each other opponent.",
        ));
    }

    #[test]
    fn a_watch_of_the_source_damage_counts_its_tokens() {
        assert!(lowers(
            "Creature — Vampire",
            "Whenever this creature deals damage, create that many Blood tokens.",
        ));
    }

    #[test]
    fn events_that_store_different_values_share_a_program_that_names_none() {
        assert!(lowers(
            "Enchantment",
            "Whenever an opponent attacks you with two or more creatures, draws their second card each turn, or casts their second spell each turn, you draw a card.",
        ));
    }

    #[test]
    fn an_entry_and_an_attack_of_described_permanents_name_it() {
        assert!(lowers(
            "Creature",
            "Whenever a commander you control enters or attacks, put a +1/+1 counter on it.",
        ));
    }

    #[test]
    fn three_events_share_a_program_that_names_none() {
        assert!(lowers(
            "Enchantment",
            "Whenever an opponent attacks you with two or more creatures, draws their second card \
             each turn, or casts their second spell each turn, you draw a card.",
        ));
    }

    /// The two events keep different players. A body that names one of them
    /// must not lower without it.
    #[test]
    fn a_body_that_names_a_player_of_an_unshared_event_refuses() {
        for body in ["that player loses 1 life", "they discard a card"] {
            let text = format!(
                "Whenever an opponent attacks you with two or more creatures or draws their \
                 second card each turn, {body}."
            );
            assert!(!lowers("Enchantment", &text), "{text}");
        }
    }
}
