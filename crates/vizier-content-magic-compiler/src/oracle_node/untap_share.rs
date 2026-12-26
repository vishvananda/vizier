//! "Untap all artifacts you control during each other player's untap step",
//! "all permanents untap during each player's untap step" (rule 502.3). The
//! permission is a rule of each permanent that it names, read against that
//! permanent's controller.

use oracle_ir_grammar::model::ir;
use vizier_rules::ProhibitedAct;

use super::rule_change::Rule;

/// The rule that `change` gives to `affected`. It serves the untap steps of
/// the other players, so it holds when each affected permanent is controlled
/// by the player whom the ability calls "you", or when the sentence names the
/// step of each player. `None` leaves the change to the general rule, which
/// refuses it.
pub(super) fn rule(affected: &ir::EffectSubjects, change: &ir::Change) -> Option<Rule> {
    let ir::Change::Rule(ir::RuleChange::UntapStep {
        players,
        behavior: ir::UntapBehavior::Additional,
    }) = change
    else {
        return None;
    };
    let shared = if matches!(players, ir::PlayerSet::All) {
        matches!(affected, ir::EffectSubjects::Objects(..))
    } else {
        matches!(
            players,
            ir::PlayerSet::OthersThan(ir::PlayerRef::AbilityController)
        ) && yours(affected)
    };
    shared.then_some(Rule::Prohibit(ProhibitedAct::UntapInOtherSteps))
}

/// Whether the affected objects are the source or permanents you control.
fn yours(affected: &ir::EffectSubjects) -> bool {
    let ir::EffectSubjects::Objects(set) = affected else {
        return false;
    };
    if let ir::ObjectSet::One(object) = set {
        return matches!(object, ir::ObjectRef::Source);
    }
    matches!(
        set,
        ir::ObjectSet::Zone {
            scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
            kind: ir::ObjectKind::Permanent,
            filter,
        } if controlled(filter)
    )
}

fn controlled(filter: &ir::ObjectFilter) -> bool {
    if let ir::ObjectFilter::AllOf(parts) = filter {
        return parts.iter().any(controlled);
    }
    matches!(
        filter,
        ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(ir::PlayerRef::AbilityController))
    )
}
