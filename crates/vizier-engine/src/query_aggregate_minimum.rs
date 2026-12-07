//! Minimum-valued identities over a game-qualified finite collection.

/// Return every identity tied for the minimum value, sorted by identity.
/// An empty collection returns no identities. The game admits and qualifies
/// the collection and supplies current values; this scan does no arithmetic.
pub fn minimum_keys<K: Ord, V: Ord>(items: impl IntoIterator<Item = (K, V)>) -> Vec<K> {
    let mut minimum = None;
    let mut chosen = Vec::new();
    for (key, value) in items {
        if minimum.as_ref().is_none_or(|current| value < *current) {
            minimum = Some(value);
            chosen.clear();
            chosen.push(key);
        } else if minimum.as_ref() == Some(&value) {
            chosen.push(key);
        }
    }
    chosen.sort_unstable();
    chosen
}
