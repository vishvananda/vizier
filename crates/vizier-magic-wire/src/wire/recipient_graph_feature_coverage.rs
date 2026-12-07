//! Coverage accounting for recipient graph round trips.
use super::*;

pub(super) fn features(graph: &SemanticReferenceGraph, found: &mut BTreeSet<&'static str>) {
    let rows = graph
        .battlefield
        .iter()
        .chain(graph.stack.iter().filter_map(|entry| entry.spell.as_ref()))
        .chain(graph.zones.iter().flat_map(|zone| &zone.cards));
    for row in rows {
        if row.permanent.is_some() {
            found.insert("permanent");
        }
        if !row.relations.is_empty() {
            found.insert("row relations");
        }
        if row.references.paid_cost.is_some() {
            found.insert("paid cost");
        }
        if row
            .references
            .target_groups
            .iter()
            .any(|group| !group.is_empty())
        {
            found.insert("targets");
        }
    }
    let checks = [
        ("stack", !graph.stack.is_empty()),
        (
            "spell",
            graph.stack.iter().any(|entry| entry.spell.is_some()),
        ),
        ("combat", graph.combat.is_some()),
        ("pending", graph.pending),
        ("effects", !graph.effects.is_empty()),
        ("relations", !graph.relations.is_empty()),
        ("snapshots", !graph.snapshots.is_empty()),
        ("ability snapshots", !graph.ability_snapshots.is_empty()),
        (
            "mana",
            graph.players.iter().any(|player| !player.mana.is_empty()),
        ),
        (
            "graveyard",
            graph.zones.iter().any(|zone| !zone.cards.is_empty()),
        ),
    ];
    found.extend(
        checks
            .into_iter()
            .filter_map(|(name, seen)| seen.then_some(name)),
    );
}
