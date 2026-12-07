use vizier_core::{CanonicalHasher, ObjectId, PlayerId};

pub(super) fn hash_object_choice(
    hash: &mut CanonicalHasher,
    candidates: &[ObjectId],
    chosen: &[ObjectId],
) {
    hash.u64(candidates.len().try_into().expect("candidate count"));
    for object in candidates {
        super::super::hash_object(hash, *object);
    }
    hash.u64(chosen.len().try_into().expect("chosen object count"));
    for object in chosen {
        super::super::hash_object(hash, *object);
    }
}

pub(super) fn hash_choice(hash: &mut CanonicalHasher, objects: &[ObjectId], players: &[PlayerId]) {
    hash.u64(objects.len().try_into().expect("permanent candidate count"));
    for object in objects {
        super::super::hash_object(hash, *object);
    }
    hash.u64(players.len().try_into().expect("player candidate count"));
    for player in players {
        hash.u32(player.0);
    }
}
