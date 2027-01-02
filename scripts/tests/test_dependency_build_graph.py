from __future__ import annotations

import importlib.util
from pathlib import Path
import shutil
import tempfile
import unittest


SCRIPT = Path(__file__).resolve().parents[1] / "check-dependencies.py"
SPEC = importlib.util.spec_from_file_location("vizier_dependency_policy", SCRIPT)
assert SPEC is not None and SPEC.loader is not None
policy = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(policy)

VALID = """0vizier-compliance v0.1.0 (/work tree)
1vizier-content-magic-compiler v0.1.0
2vizier-content-magic v0.1.0
1vizier-magic v0.1.0
2vizier-magic-evaluator v0.1.0
3vizier-magic-state v0.1.0
2vizier-magic-state v0.1.0
3vizier-content-magic v0.1.0
2vizier-content-magic v0.1.0
1vizier-magic-wire v0.1.0
2vizier-magic v0.1.0
3vizier-content-magic v0.1.0
"""


class AdapterBuildGraphTests(unittest.TestCase):
    def test_cold_compiler_and_runtime_are_independent_siblings(self) -> None:
        self.assertEqual(policy.runtime_compiler_edge_failures(VALID), [])

    def test_direct_and_transitive_runtime_compiler_edges_fail(self) -> None:
        for extra in [
            "2vizier-content-magic-compiler v0.1.0\n",
            "2generic-bridge v0.1.0\n3vizier-content-magic-compiler v0.1.0\n",
        ]:
            tree = VALID.replace("1vizier-magic-wire", extra + "1vizier-magic-wire")
            failures = policy.runtime_compiler_edge_failures(tree)
            self.assertEqual(len(failures), 1)
            self.assertIn("vizier-magic ->", failures[0])

    def test_repeated_paths_cannot_hide_a_runtime_compiler_edge(self) -> None:
        tree = VALID + "3vizier-content-magic-compiler v0.1.0\n"
        self.assertIn(
            "vizier-magic-wire -> vizier-magic -> vizier-content-magic-compiler",
            policy.runtime_compiler_edge_failures(tree)[0],
        )

    def test_incomplete_or_malformed_cargo_output_fails_closed(self) -> None:
        for tree in [
            "",
            VALID.replace("1vizier-magic-wire v0.1.0\n", ""),
            VALID + "bogus\n",
            VALID + "9missing-ancestor v1.0\n",
            VALID + "0another-root v1.0\n",
            VALID.replace("0vizier-compliance", "0other-package"),
        ]:
            with self.subTest(tree=tree), self.assertRaises(ValueError):
                policy.runtime_compiler_edge_failures(tree)


class AuthoringBuildGraphTests(unittest.TestCase):
    def test_normal_transitive_edges_are_refused_but_dev_edges_are_allowed(self) -> None:
        def graph(kind: str | None) -> dict:
            names = ["vizier-client-core", "bridge", "vizier-card-authoring"]
            return {
                "packages": [{"id": name, "name": name} for name in names],
                "resolve": {"nodes": [
                    {"id": name, "deps": ([] if index == 2 else [{
                        "pkg": names[index + 1], "dep_kinds": [{"kind": kind if index == 0 else None}]
                    }])} for index, name in enumerate(names)
                ]},
            }
        self.assertEqual(policy.runtime_authoring_edge_failures(graph("dev")), [])
        failures = policy.runtime_authoring_edge_failures(graph(None))
        self.assertEqual(len(failures), 1)
        self.assertIn("vizier-client-core -> bridge -> vizier-card-authoring", failures[0])


class KernelIdentifierTests(unittest.TestCase):
    def tree(self, **sources: str) -> Path:
        root = Path(tempfile.mkdtemp(prefix="kernel-identifiers-"))
        self.addCleanup(shutil.rmtree, root)
        for name, text in sources.items():
            crate, file = name.split("__")
            path = root / "crates" / crate / "src" / f"{file}.rs"
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(text, encoding="utf-8")
        return root

    def test_generic_kernel_code_and_game_references_pass(self) -> None:
        root = self.tree(
            **{"vizier-engine__lib": "pub fn move_batch<S: StateAccess>(state: &mut S, kind: GameKind) {\n"
                                     "    // Magic's ZoneKind table lives in vizier-magic; GameKind::Magic selects it.\n"
                                     "    if kind == GameKind::Magic {}\n}\n",
               "vizier-magic__lib": "pub struct MagicState { zones: ZoneKind }\n"},
        )
        self.assertEqual(policy.kernel_identifier_failures(root), [])

    def test_a_kernel_crate_naming_a_magic_type_fails_with_the_line(self) -> None:
        root = self.tree(
            **{"vizier-engine__lib": "use crate::hooks;\n"
                                     "pub fn untap_all(state: &mut MagicState, zone: ZoneKind, mana: ManaUnit) {}\n",
               "vizier-content-text__effect": "pub enum Shape { Battlefield, Count(u32) }\n"},
        )
        self.assertEqual(
            policy.kernel_identifier_failures(root),
            [
                "kernel crate names a Magic type: crates/vizier-content-text/src/effect.rs:1: Battlefield",
                "kernel crate names a Magic type: crates/vizier-engine/src/lib.rs:2: MagicState",
                "kernel crate names a Magic type: crates/vizier-engine/src/lib.rs:2: ZoneKind",
                "kernel crate names a Magic type: crates/vizier-engine/src/lib.rs:2: ManaUnit",
            ],
        )

    def test_the_shared_text_crate_parses_with_game_rows_and_declares_no_phrase(self) -> None:
        root = self.tree(
            **{"vizier-content-text__shape": "pub fn framed<'a>(text: &'a str, rows: &[Row<()>]) -> Option<&'a str> {\n"
                                             "    let rest = text.strip_prefix('{')?; // \"When \" belongs to a game\n"
                                             "    assert!(!rest.is_empty(), \"empty operand\");\n"
                                             "    Some(rest).filter(|_| rows.len() != 0).ok_or(\"no rows\").ok()\n}\n"
                                             "#[cfg(test)]\nmod tests {\n    const R: &[Row<()>] = &[Row::new(\"Draw \", ())];\n}\n",
               "vizier-content-text__shape_tests": "fn t() { assert!(text.starts_with(\"When \")); }\n",
               "vizier-content-magic-compiler__dialect": "const R: &[Row<()>] = &[Row::new(\"Draw \", ())];\n"},
        )
        self.assertEqual(policy.text_phrase_failures(root), [])

    def test_a_phrase_in_the_shared_text_crate_fails_with_its_line(self) -> None:
        root = self.tree(
            **{"vizier-content-text__oracle": "pub fn entry(text: &str) -> Option<&str> {\n"
                                              "    let rest = text.strip_prefix(\"When \")?;\n"
                                              "    for (separator, explicit) in [\n"
                                              "        (\n            \" enters the battlefield, \",\n            true,\n        ),\n"
                                              "    ] {}\n"
                                              "    matches!(rest, \"Draw a card.\" | \"draw a card.\");\n"
                                              "    const R: &[Row<()>] = &[Row::new(\" life.\", ())];\n"
                                              "    (rest == \"x\").then_some(rest)\n}\n"},
        )
        self.assertEqual(
            policy.text_phrase_failures(root),
            [
                'shared text crate declares a phrase: crates/vizier-content-text/src/oracle.rs:2: "When "',
                'shared text crate declares a phrase: crates/vizier-content-text/src/oracle.rs:5: " enters the battlefield, "',
                'shared text crate declares a phrase: crates/vizier-content-text/src/oracle.rs:9: "Draw a card."',
                'shared text crate declares a phrase: crates/vizier-content-text/src/oracle.rs:9: "draw a card."',
                'shared text crate declares a phrase: crates/vizier-content-text/src/oracle.rs:10: " life."',
                'shared text crate declares a phrase: crates/vizier-content-text/src/oracle.rs:11: "x"',
            ],
        )

    def test_the_shared_text_crate_is_a_kernel_package(self) -> None:
        self.assertIn("vizier-content-text", policy.KERNEL_PACKAGES)

    def test_the_shared_artifact_codec_builds_without_a_game(self) -> None:
        self.assertIn("vizier-content-codec", policy.GAME_NEUTRAL_PACKAGES)
        self.assertNotIn("vizier-content-codec", policy.KERNEL_PACKAGES)


class KernelBuildGraphTests(unittest.TestCase):
    def graph(self, edge_kind: str | None = None) -> dict:
        return {
            "packages": [{"id": name, "name": name} for name in
                         ["vizier-engine", "bridge", "vizier-magic"]],
            "resolve": {"nodes": [
                {"id": "vizier-engine", "deps": [{"pkg": "bridge", "dep_kinds": [{"kind": None}]}]},
                {"id": "bridge", "deps": [{"pkg": "vizier-magic", "dep_kinds": [{"kind": edge_kind}]}]},
                {"id": "vizier-magic", "deps": []},
            ]},
        }

    def test_transitive_normal_and_build_game_dependencies_fail(self) -> None:
        for kind in [None, "build"]:
            self.assertEqual(policy.kernel_game_dependency_failures(self.graph(kind)), [
                "shared kernel depends on a game: vizier-engine -> bridge -> vizier-magic"
            ])

    def test_dependency_development_edges_do_not_build_for_the_kernel(self) -> None:
        self.assertEqual(policy.kernel_game_dependency_failures(self.graph("dev")), [])

    def test_kernel_tests_cannot_depend_on_a_game(self) -> None:
        graph = self.graph()
        graph["resolve"]["nodes"][0]["deps"] = [
            {"pkg": "vizier-magic", "dep_kinds": [{"kind": "dev"}]}
        ]
        self.assertEqual(policy.kernel_game_dependency_failures(graph), [
            "shared kernel depends on a game: vizier-engine -> vizier-magic"
        ])


class PackageSourceTests(unittest.TestCase):
    REGISTRY = "registry+https://github.com/rust-lang/crates.io-index"
    COMMIT = "0123456789abcdef0123456789abcdef01234567"
    GIT = f"git+https://example.test/protocol?rev={COMMIT}#{COMMIT}"

    def failures(self, source: str | None, license: str = "Apache-2.0", git: list[str] | None = None) -> list[str]:
        graph = {
            "workspace_members": ["own"],
            "packages": [
                {"id": "own", "name": "own", "version": "0.1.0", "source": None, "license": "Apache-2.0"},
                {"id": "other", "name": "other", "version": "1.0.0", "source": source, "license": license},
            ],
        }
        return policy.package_failures(graph, {
            "allowed_git_sources": [self.GIT] if git is None else git,
            "allowed_license_identifiers": ["Apache-2.0", "MIT"],
            "allowed_registry_sources": [self.REGISTRY],
        })

    def test_the_named_sources_pass(self) -> None:
        self.assertEqual(self.failures(self.REGISTRY), [])
        self.assertEqual(self.failures(self.GIT), [])

    def test_any_other_form_of_a_named_git_source_fails(self) -> None:
        other = "f" * 40
        for source in [
            f"git+https://example.test/protocol?rev={other}#{other}",
            f"git+https://example.test/protocol?rev={self.COMMIT}#{other}",
            f"git+https://example.test/protocol?branch=main#{self.COMMIT}",
            f"git+https://example.test/protocol#{self.COMMIT}",
            f"git+https://example.test/other?rev={self.COMMIT}#{self.COMMIT}",
            None,
        ]:
            self.assertEqual(self.failures(source), [f"other@1.0.0: source {source!r} is not allowed"])

    def test_a_git_source_needs_a_policy_entry_and_a_license(self) -> None:
        self.assertEqual(len(self.failures(self.GIT, git=[])), 1)
        self.assertEqual(
            self.failures(self.GIT, license="GPL-3.0-only"),
            ["other@1.0.0: disallowed license identifiers ['GPL-3.0-only']"],
        )

    def test_the_policy_cannot_allow_a_moving_git_source(self) -> None:
        for source in [
            f"git+https://example.test/protocol?branch=main#{self.COMMIT}",
            "git+https://example.test/protocol?rev=0123456#0123456",
            "git+https://example.test/protocol",
        ]:
            failures = self.failures(source, git=[source])
            self.assertEqual(failures, [f"allowed Git source {source!r} is not pinned to a full commit"])


if __name__ == "__main__":
    unittest.main()
