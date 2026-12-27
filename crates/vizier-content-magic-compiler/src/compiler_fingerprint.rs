#[cfg(any(test, feature = "oracle-grammar"))]
use vizier_core::Hash256;

// This identifies the compiler input/output contract, not a particular Rust
// source build. Compiled semantics are independently committed by the
// ruleset, complete per-card catalogs, and syntax evidence in every cardpack.
#[must_use]
#[cfg(test)]
pub(super) const fn compiler_hash() -> Hash256 {
    ORACLE_COMPILER_CONTRACT_HASH
}

// SHA-256 of "vizier-magic-compiler-contract/evidence-v1".
#[cfg(test)]
const ORACLE_COMPILER_CONTRACT_HASH: Hash256 = Hash256([
    0x3b, 0xcd, 0x07, 0x62, 0x10, 0x50, 0xf6, 0xbb, 0x06, 0xcb, 0x42, 0x93, 0x39, 0x1f, 0x59, 0x22,
    0x2f, 0xfb, 0x3c, 0x09, 0xd6, 0x07, 0xef, 0x1c, 0xc8, 0x93, 0x4c, 0x26, 0x13, 0x00, 0xac, 0x1d,
]);

#[cfg(feature = "oracle-grammar")]
// Upstream source commit for the checksum-pinned oracle-ir-grammar 0.33.0 crate.
const ORACLE_GRAMMAR_REVISION: &str = "e3151c988dd356215fc21ad57358b7c6b6d73fce";

// faces-oracle-20261219100206-s245-g0.33.0-r4, produced by the pinned grammar.
#[cfg(feature = "oracle-grammar")]
pub(crate) const PUBLISHED_ORACLE_FACES_BYTES: u64 = 31_016_486;

#[cfg(feature = "oracle-grammar")]
pub(crate) const PUBLISHED_ORACLE_FACES_SHA256: [u8; 32] = [
    0xda, 0x61, 0xa1, 0x59, 0x15, 0xde, 0x90, 0x84, 0x1f, 0x52, 0xdd, 0x8c, 0x89, 0x4c, 0xa4, 0xdb,
    0xdf, 0xd3, 0xc0, 0x2c, 0x0a, 0x3e, 0xec, 0x09, 0xf2, 0xdf, 0x5c, 0xae, 0xf6, 0xee, 0x3f, 0x03,
];

#[cfg(feature = "oracle-grammar")]
pub(crate) fn oracle_grammar_hash(published: bool) -> Hash256 {
    let mut hash = vizier_core::CanonicalHasher::new(b"vizier-magic-oracle-grammar-compiler-v2");
    hash.bytes(ORACLE_GRAMMAR_REVISION.as_bytes());
    hash.bytes(&oracle_ir_grammar::model::ir::SCHEMA_VERSION.to_le_bytes());
    if published {
        hash.bytes(&PUBLISHED_ORACLE_FACES_SHA256);
    }
    hash.finish()
}

#[cfg(all(test, feature = "oracle-grammar"))]
#[test]
fn oracle_grammar_fingerprints_bind_the_pinned_frontends() {
    use std::fmt::Write as _;

    let manifest = include_str!("../Cargo.toml");
    for (name, version) in [("oracle-ir", "0.22.0"), ("oracle-ir-grammar", "0.33.0")] {
        let dependency = format!("{name} = {{ version = \"={version}\",");
        assert!(manifest.lines().any(|line| line.starts_with(&dependency)));
    }
    let lock = include_str!("../../../Cargo.lock");
    for (name, version) in [
        ("oracle-ir", "0.22.0"),
        ("oracle-ir-contract", "0.25.0"),
        ("oracle-ir-grammar", "0.33.0"),
    ] {
        let package = format!("name = \"{name}\"\nversion = \"{version}\"\n");
        let entry = lock
            .split("\n[[package]]\n")
            .find_map(|entry| entry.strip_prefix(&package))
            .unwrap_or_else(|| panic!("missing locked {name} {version}"));
        assert!(entry.starts_with(
            "source = \"registry+https://github.com/rust-lang/crates.io-index\"\nchecksum = "
        ));
    }
    let snapshots: serde_json::Value =
        serde_json::from_str(include_str!("../../../research/snapshot-manifest.json")).unwrap();
    let faces = &snapshots["entries"]["oracle_grammar_faces"];
    let mut digest = String::with_capacity(PUBLISHED_ORACLE_FACES_SHA256.len() * 2);
    for byte in PUBLISHED_ORACLE_FACES_SHA256 {
        write!(&mut digest, "{byte:02x}").unwrap();
    }
    assert_eq!(faces["bytes"].as_u64(), Some(PUBLISHED_ORACLE_FACES_BYTES));
    assert_eq!(faces["sha256"].as_str(), Some(digest.as_str()));
    assert_ne!(oracle_grammar_hash(false), oracle_grammar_hash(true));
    assert_ne!(oracle_grammar_hash(false), compiler_hash());
}
