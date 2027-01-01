#[allow(
    clippy::wildcard_imports,
    reason = "this private implementation shard shares its parent module's imports"
)]
use super::*;

pub(super) fn hash_damage_interception(hash: &mut CanonicalHasher, value: DamageInterception) {
    hash.value(&value);
}

pub(super) fn hash_replacement_proposal(
    hash: &mut CanonicalHasher,
    value: &RuleReplacementProposal,
) {
    match value {
        RuleReplacementProposal::Destruction {
            target,
            player,
            prior_objects,
        } => {
            hash.tag(6);
            hash_object(hash, *target);
            hash.u32(player.0);
            hash.u64(prior_objects.len() as u64);
            for &object in prior_objects {
                hash_object(hash, object);
            }
        }
        RuleReplacementProposal::DeathZoneMove {
            target,
            player,
            prior_objects,
        } => {
            hash.tag(4);
            hash_object(hash, *target);
            hash.u32(player.0);
            hash.u64(prior_objects.len() as u64);
            for &object in prior_objects {
                hash_object(hash, object);
            }
        }
        RuleReplacementProposal::LifeGain {
            player,
            amount,
            occurrence,
        } => {
            hash.tag(3);
            hash.u32(player.0);
            hash.i64(*amount);
            hash.u32(*occurrence);
        }
        RuleReplacementProposal::TokenCreation {
            player,
            occurrence,
            input,
            groups,
        } => {
            hash.tag(7);
            hash.u32(player.0);
            hash.u32(*occurrence);
            hash.bool(input.is_some());
            if let Some(id) = input {
                hash_object(hash, *id);
            }
            hash.u64(groups.len() as u64);
            for (group, target) in groups {
                hash.u32(*group);
                hash.bool(target.is_some());
                if let Some(id) = target {
                    hash_object(hash, *id);
                }
            }
        }
        RuleReplacementProposal::CountedEvent { player, occurrence } => {
            hash.tag(5);
            hash.u32(player.0);
            hash.u32(*occurrence);
        }
        RuleReplacementProposal::Draw { player, occurrence } => {
            hash.tag(1);
            hash.u32(player.0);
            hash.u32(*occurrence);
        }
        RuleReplacementProposal::Turn {
            player,
            extra_turn,
            occurrence,
            source,
        } => {
            hash.tag(2);
            hash.u32(player.0);
            hash.bool(*extra_turn);
            hash.u32(*occurrence);
            match source {
                None => hash.tag(0),
                Some(crate::state::ObjectReference::Live(object)) => {
                    hash.tag(1);
                    hash_object(hash, *object);
                }
                Some(crate::state::ObjectReference::LastKnown(last_known)) => {
                    hash.tag(2);
                    hash.u32(last_known.index());
                }
            }
        }
    }
}

pub(super) fn hash_replacement_option(
    hash: &mut CanonicalHasher,
    option: PendingReplacementOption,
) {
    hash.u32(option.id);
    hash.tag(match option.kind {
        crate::ReplacementChoiceKind::SkipDraw => 1,
        crate::ReplacementChoiceKind::SkipTurn => 2,
        crate::ReplacementChoiceKind::LifeGainWithDraw => 3,
        crate::ReplacementChoiceKind::DeathExile => 4,
        crate::ReplacementChoiceKind::DeathReturnToHand => 5,
        crate::ReplacementChoiceKind::Regeneration => 7,
        crate::ReplacementChoiceKind::UmbraArmor => 8,
        crate::ReplacementChoiceKind::AuraIndestructible => 9,
        crate::ReplacementChoiceKind::DestructionRemoveDamage => 10,
        crate::ReplacementChoiceKind::ShieldCounter => 11,
        crate::ReplacementChoiceKind::DeathToLibrary => 12,
        crate::ReplacementChoiceKind::LifeGainAsLoss => 13,
        crate::ReplacementChoiceKind::LifeGainPrevented => 14,
        crate::ReplacementChoiceKind::CountMultiplied => 21,
        crate::ReplacementChoiceKind::CountIncreased => 22,
        crate::ReplacementChoiceKind::CountHalved => 23,
        crate::ReplacementChoiceKind::CountOfTokens => 24,
        crate::ReplacementChoiceKind::CopyAttachedTokens => 25,
        crate::ReplacementChoiceKind::MayCopyCreatureTokens => 26,
        crate::ReplacementChoiceKind::TokenCopyCreature => 27,
    });
    if let Some(source) = option.source {
        hash.tag(1);
        hash_object(hash, source);
    } else {
        hash.tag(0);
    }
    if let Some(effect) = option.effect {
        hash.value(&effect);
    }
}

pub(super) fn hash_damage_affected(hash: &mut CanonicalHasher, value: DamageAffected) {
    match value {
        DamageAffected::Player(player) => {
            hash.tag(1);
            hash.u32(player.0);
        }
        DamageAffected::Object(object) => {
            hash.tag(2);
            hash_object(hash, object);
        }
    }
}

pub(super) fn hash_target_groups(hash: &mut CanonicalHasher, groups: &[PendingTargetGroup]) {
    hash.u64(groups.len().try_into().expect("target group count"));
    for group in groups {
        hash.u32(group.id);
        hash.u32(group.minimum);
        hash.u32(group.maximum);
        hash.bool(group.ordered);
        hash.bool(group.allow_repeated);
        hash_targets(hash, &group.legal_targets);
        hash.u64(
            group
                .candidate_partitions
                .len()
                .try_into()
                .expect("partition count"),
        );
        for partition in &group.candidate_partitions {
            hash_targets(hash, partition);
        }
        // A group without a relation keeps its earlier bytes.
        if !group.relations.is_empty() {
            hash.tag(3);
            hash.u64(group.relations.len().try_into().expect("relation count"));
            for relation in &group.relations {
                hash_relation(hash, relation);
            }
        }
    }
}

fn hash_relation(hash: &mut CanonicalHasher, relation: &crate::game::TargetGroupRelation<Target>) {
    use crate::game::TargetGroupRule;
    match relation.rule {
        TargetGroupRule::Distinct => hash.tag(1),
        TargetGroupRule::Shared => hash.tag(2),
        TargetGroupRule::OnePerKey => hash.tag(3),
        TargetGroupRule::TotalAtMost(limit) => {
            hash.tag(4);
            hash.i64(limit);
        }
        TargetGroupRule::OtherThanGroup(group) => {
            hash.tag(5);
            hash.u32(group);
        }
        TargetGroupRule::ControlledByChosenOf(group) => {
            hash.tag(6);
            hash.u32(group);
        }
        TargetGroupRule::AtMostChosenOf(group) => {
            hash.tag(26);
            hash.u32(group);
        }
    }
    hash.u64(relation.members.len().try_into().expect("member count"));
    for (target, values) in &relation.members {
        hash_targets(hash, std::slice::from_ref(target));
        hash.u64(values.len().try_into().expect("value count"));
        for value in values {
            hash.i64(*value);
        }
    }
}

fn hash_targets(hash: &mut CanonicalHasher, targets: &[Target]) {
    hash.u64(targets.len().try_into().expect("legal target count"));
    for target in targets {
        match target {
            Target::Player(player) => {
                hash.tag(1);
                hash.u32(player.0);
            }
            Target::Object(object) => {
                hash.tag(2);
                hash_object(hash, *object);
            }
        }
    }
}

pub(super) fn hash_object(hash: &mut CanonicalHasher, object: ObjectId) {
    hash.u32(object.slot);
    hash.u32(object.generation);
}

pub(super) fn decision_id(
    transaction: TransactionId,
    stage: u8,
) -> Result<DecisionId, EngineFault> {
    transaction
        .0
        .checked_mul(256)
        .and_then(|value| value.checked_add(u64::from(stage)))
        .map(DecisionId)
        .ok_or(EngineFault::DecisionIdOverflow)
}

pub(super) fn hash_damage_event(hash: &mut CanonicalHasher, damage: &DamageEvent) {
    hash.u64(
        damage
            .assignments
            .len()
            .try_into()
            .expect("damage assignment count"),
    );
    for assignment in &damage.assignments {
        hash.value(&assignment.source);
        hash.bool(assignment.combat);
        hash.bool(assignment.deathtouch);
        if !assignment.exceptions.is_empty() {
            for list in assignment.exceptions.lists() {
                hash.u64(list.len().try_into().expect("recipient count"));
                for object in list {
                    hash_object(hash, *object);
                }
            }
        }
        hash.bool(assignment.infect.is_some());
        if let Some(infect) = &assignment.infect {
            hash.bool(infect.creatures_only);
            hash.u64(infect.creatures.len().try_into().expect("creature count"));
            for object in &infect.creatures {
                hash_object(hash, *object);
            }
            if !infect.spared_creatures.is_empty() || !infect.spared_players.is_empty() {
                hash.u64(u64::MAX);
                hash.u64(
                    infect
                        .spared_creatures
                        .len()
                        .try_into()
                        .expect("creature count"),
                );
                for object in &infect.spared_creatures {
                    hash_object(hash, *object);
                }
                hash.u64(
                    infect
                        .spared_players
                        .len()
                        .try_into()
                        .expect("player count"),
                );
                for player in &infect.spared_players {
                    hash.u64(u64::from(player.0));
                }
            }
            if !infect.counted_creatures.is_empty() {
                hash.u64(u64::MAX - 1);
                hash.u64(
                    infect
                        .counted_creatures
                        .len()
                        .try_into()
                        .expect("creature count"),
                );
                for (object, counters) in &infect.counted_creatures {
                    hash_object(hash, *object);
                    hash.i64(counters.get());
                }
            }
        }
        hash.u64(
            assignment
                .recipients
                .len()
                .try_into()
                .expect("damage recipient count"),
        );
        for recipient in &assignment.recipients {
            match recipient {
                crate::state::DamageRecipient::Player {
                    game,
                    player,
                    amount,
                } => {
                    hash.tag(1);
                    hash.u32(game.index());
                    hash.u32(player.0);
                    hash.i64(amount.get());
                }
                crate::state::DamageRecipient::Object { object, amount } => {
                    hash.tag(2);
                    hash_object(hash, *object);
                    hash.i64(amount.get());
                }
            }
        }
    }
    crate::state::hash_damage_prevention(hash, &damage.prevention);
    crate::state::hash_damage_life_loss(hash, &damage.results);
}

pub(super) fn hash_object_group_selections(
    hash: &mut CanonicalHasher,
    selections: &[ObjectGroupSelection],
) {
    hash.u64(
        selections
            .len()
            .try_into()
            .expect("object-group selection count"),
    );
    for selection in selections {
        hash_object_group_choice(hash, &selection.choice);
        hash.u64(
            selection
                .objects
                .len()
                .try_into()
                .expect("selected object count"),
        );
        for object in &selection.objects {
            hash_object(hash, *object);
        }
    }
}

pub(super) fn hash_discard_placement_selections(
    hash: &mut CanonicalHasher,
    selections: &[DiscardPlacementSelection],
) {
    hash.u64(
        selections
            .len()
            .try_into()
            .expect("discard selection count"),
    );
    for selection in selections {
        if let Some(source) = selection.source {
            hash.tag(1);
            hash_object(hash, source);
        } else {
            hash.tag(0);
        }
        hash.u64(
            selection
                .cards
                .len()
                .try_into()
                .expect("discard card count"),
        );
        for card in &selection.cards {
            hash_object(hash, *card);
        }
        hash.u64(
            selection
                .library_top
                .len()
                .try_into()
                .expect("library-top count"),
        );
        for card in &selection.library_top {
            hash_object(hash, *card);
        }
    }
}

fn hash_object_group_choice(hash: &mut CanonicalHasher, choice: &ObjectGroupChoiceSpec) {
    hash.tag(match choice.kind {
        ObjectGroupChoiceKind::CleanupDiscard => 1,
        ObjectGroupChoiceKind::SacrificePermanents => 2,
        ObjectGroupChoiceKind::LibrarySelection => 3,
        ObjectGroupChoiceKind::CostPayment => 4,
        ObjectGroupChoiceKind::OpeningHandBottom => 5,
        ObjectGroupChoiceKind::CoordinatedLandSelection => 6,
        ObjectGroupChoiceKind::PutPermanentFromHand => 7,
        ObjectGroupChoiceKind::PhaseOutSubset => 8,
        ObjectGroupChoiceKind::RevealHandCards => 10,
        ObjectGroupChoiceKind::CommanderReturn => 11,
        ObjectGroupChoiceKind::FaceUpHost => 12,
        ObjectGroupChoiceKind::PlayerOrPlaneswalker => 13,
        ObjectGroupChoiceKind::MiracleReveal => 9,
    });
    if let Some(source) = choice.source {
        hash.tag(1);
        hash_object(hash, source);
    } else {
        hash.tag(0);
    }
    hash.u32(choice.minimum);
    hash.u32(choice.maximum);
    hash.bool(choice.ordered);
    hash.u64(choice.candidates.len().try_into().expect("candidate count"));
    for object in &choice.candidates {
        hash_object(hash, *object);
    }
}

pub(super) fn hash_extended_choice_stage(
    hash: &mut CanonicalHasher,
    stage: &InFlightStage,
    selections: &[RuleReplacementSelection],
) {
    match stage {
        InFlightStage::ReplacementChoice { proposal, options } => {
            hash_replacement_proposal(hash, proposal);
            replacement::hash_selections(hash, selections);
            hash.u64(options.len().try_into().expect("replacement option count"));
            for option in options {
                hash_replacement_option(hash, *option);
            }
        }
        InFlightStage::ObjectGroupChoice {
            source,
            kind,
            minimum,
            maximum,
            ordered,
            candidates,
        } => {
            hash.tag(match kind {
                ObjectGroupChoiceKind::CleanupDiscard => 1,
                ObjectGroupChoiceKind::SacrificePermanents => 2,
                ObjectGroupChoiceKind::LibrarySelection => 3,
                ObjectGroupChoiceKind::CostPayment => 4,
                ObjectGroupChoiceKind::OpeningHandBottom => 5,
                ObjectGroupChoiceKind::CoordinatedLandSelection => 6,
                ObjectGroupChoiceKind::PutPermanentFromHand => 7,
                ObjectGroupChoiceKind::PhaseOutSubset => 8,
                ObjectGroupChoiceKind::RevealHandCards => 10,
                ObjectGroupChoiceKind::CommanderReturn => 11,
                ObjectGroupChoiceKind::FaceUpHost => 12,
                ObjectGroupChoiceKind::PlayerOrPlaneswalker => 13,
                ObjectGroupChoiceKind::MiracleReveal => 9,
            });
            if let Some(source) = source {
                hash.tag(1);
                hash_object(hash, *source);
            } else {
                hash.tag(0);
            }
            hash.u32(*minimum);
            hash.u32(*maximum);
            hash.bool(*ordered);
            hash.u64(
                candidates
                    .len()
                    .try_into()
                    .expect("object-group candidate count"),
            );
            for object in candidates {
                hash_object(hash, *object);
            }
        }
        InFlightStage::DiscardPlacementChoice { source, cards } => {
            if let Some(source) = source {
                hash.tag(1);
                hash_object(hash, *source);
            } else {
                hash.tag(0);
            }
            hash.u64(cards.len().try_into().expect("discard card count"));
            for object in cards {
                hash_object(hash, *object);
            }
        }
        _ => unreachable!("extended choice hashing requires an extended choice stage"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{DamageSourceAssignment, InfectDamage, ObjectReference};

    #[test]
    fn suspended_damage_fence_distinguishes_infect_and_captured_creatures() {
        let damage = |infect| DamageEvent {
            results: Vec::new(),
            assignments: vec![DamageSourceAssignment {
                source: ObjectReference::Live(ObjectId::from_parts(1, 1)),
                combat: true,
                deathtouch: false,
                infect,
                recipients: Vec::new(),
                exceptions: crate::state::DamageExceptions::default(),
            }],
            prevention: Vec::new(),
        };
        let hash = |damage: &DamageEvent| {
            let mut hash = CanonicalHasher::new(b"suspended-infect-test");
            hash_damage_event(&mut hash, damage);
            hash.finish()
        };
        let variants = [
            None,
            Some(InfectDamage::default()),
            Some(InfectDamage {
                creatures_only: true,
                ..InfectDamage::default()
            }),
            Some(InfectDamage {
                creatures_only: false,
                creatures: vec![ObjectId::from_parts(2, 1)],
                ..InfectDamage::default()
            }),
            Some(InfectDamage {
                creatures_only: false,
                creatures: vec![ObjectId::from_parts(3, 1)],
                ..InfectDamage::default()
            }),
        ];
        let hashes = variants
            .into_iter()
            .map(|infect| hash(&damage(infect)))
            .collect::<std::collections::BTreeSet<_>>();
        assert_eq!(hashes.len(), 5);
    }
}
