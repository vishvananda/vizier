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
// Upstream source commit for the checksum-pinned oracle-ir-grammar 0.27.0 crate.
const ORACLE_GRAMMAR_REVISION: &str = "47e22cc4da66b9150f7d446fa86ba32278cc5925";

// faces-oracle-20261219100206-s243-g0.27.0-r4, produced by the pinned grammar.
#[cfg(feature = "oracle-grammar")]
pub(crate) const PUBLISHED_ORACLE_FACES_BYTES: u64 = 31_014_944;

#[cfg(feature = "oracle-grammar")]
pub(crate) const PUBLISHED_ORACLE_FACES_SHA256: [u8; 32] = [
    0x66, 0xb0, 0x4c, 0x01, 0xd6, 0xca, 0x17, 0xe5, 0xdd, 0x48, 0xcd, 0xfc, 0x5e, 0xa4, 0xb6, 0x3f,
    0x07, 0x68, 0xbd, 0xda, 0x4b, 0x1d, 0x6a, 0xca, 0xba, 0x10, 0xd1, 0xcd, 0xb5, 0x45, 0x94, 0x46,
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
    for (name, version) in [("oracle-ir", "0.20.0"), ("oracle-ir-grammar", "0.27.0")] {
        let dependency = format!("{name} = {{ version = \"={version}\",");
        assert!(manifest.lines().any(|line| line.starts_with(&dependency)));
    }
    let lock = include_str!("../../../Cargo.lock");
    for (name, version) in [
        ("oracle-ir", "0.20.0"),
        ("oracle-ir-contract", "0.22.0"),
        ("oracle-ir-grammar", "0.27.0"),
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
