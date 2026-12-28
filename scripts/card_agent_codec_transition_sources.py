"""Narrow protected-source fence for an approved codec header transition."""
from pathlib import Path
import re

import card_agent_characterization as legacy
from card_agent_reconciliation_patch_proof import _mask_rust

TOPOLOGY = "crates/vizier-magic-state/src/state/topology.rs"
WIRE = "crates/vizier-magic-wire/src/wire/"
ROOT = WIRE + "checkpoint.rs"
PARENT = WIRE + "checkpoint_tests.rs"
ROOT_DECL = '#[cfg(test)]\n#[path = "checkpoint_tests.rs"]\nmod tests;'
DECL = re.compile(r'(?m)^#\[path = "([a-z][a-z0-9_]*\.rs)"\]\nmod ([a-z][a-z0-9_]*);\n?')
CODEC = re.compile(rb'(?m)^pub const MTG_STATE_CODEC_VERSION: CodecVersion = CodecVersion\(([0-9]+)\);$')


def regular(repo, commit, name):
    entry = legacy.git(repo, "ls-tree", commit, "--", name)
    if not re.fullmatch(r"100644 blob [0-9a-f]{40}\t" + re.escape(name), entry):
        raise ValueError("codec proof requires a regular protected source: " + name)
    return legacy.blob(repo, commit, name)


def declarations(data):
    source = data.decode()
    masked = _mask_rust(source)
    result = []
    for match in DECL.finditer(source):
        # The path string is masked; the declaration itself must be active code.
        if not masked[match.start():match.end()].startswith("#[path = "):
            continue
        if not re.search(r"\]\nmod " + re.escape(match[2]) + r";", masked[match.start():match.end()]):
            raise ValueError("ambiguous test-only module declaration")
        result.append(match)
    return source, result


def without_declarations(text, matches):
    """Remove declarations and only their adjacent blank separator lines."""
    removed = set()
    for match in matches:
        start, end = match.span()
        while start and text[max(0, text.rfind("\n", 0, start - 1) + 1):start].strip() == "":
            start = max(0, text.rfind("\n", 0, start - 1) + 1)
        while end < len(text):
            next_end = text.find("\n", end)
            next_end = len(text) if next_end < 0 else next_end + 1
            if text[end:next_end].strip():
                break
            end = next_end
        removed.update(range(start, end))
    return ''.join(char for index, char in enumerate(text) if index not in removed).strip()


def test_changes(repo, base, source, changed, grants):
    """Existing cfg(test) root; only added direct leaf declarations in its child."""
    root = regular(repo, base, ROOT)
    if root != regular(repo, source, ROOT):
        raise ValueError("codec test wiring changed its production parent")
    root_text, root_declarations = declarations(root)
    roots = [m for m in root_declarations if m[1] == "checkpoint_tests.rs"]
    if (root_text.count(ROOT_DECL) != 1 or len(roots) != 1
            or _mask_rust(root_text)[:roots[0].start()].endswith('#[cfg(test)]\n') is False):
        raise ValueError("codec test wiring requires its unchanged cfg(test) root")
    before, old = declarations(regular(repo, base, PARENT))
    after, new = declarations(regular(repo, source, PARENT))
    old_pairs, new_pairs = [(m[1], m[2]) for m in old], [(m[1], m[2]) for m in new]
    if (len(set(new_pairs)) != len(new_pairs) or len({p[0] for p in new_pairs}) != len(new_pairs)
            or len({p[1] for p in new_pairs}) != len(new_pairs)
            or [pair for pair in new_pairs if pair in old_pairs] != old_pairs):
        raise ValueError("codec test wiring changed an existing module")
    if without_declarations(before, old) != without_declarations(after, new):
        raise ValueError("codec test parent permits declaration-only additions")
    leaves = {WIRE + leaf for leaf, _ in new_pairs}
    if changed - {PARENT} - leaves:
        raise ValueError("codec protected source is not a proven cfg(test) leaf")
    added = {WIRE + leaf for leaf, module in new_pairs if (leaf, module) not in old_pairs}
    if not added <= changed or not (changed | added) <= grants:
        raise ValueError("codec test changes require exact admitted path grants")
    selected = changed - {PARENT}
    for name in selected:
        regular(repo, source, name)
        if name not in added:
            regular(repo, base, name)
        body = _mask_rust(legacy.blob(repo, source, name).decode())
        if re.search(r"\bmod\s+\w+\s*;|\binclude\s*!", body):
            raise ValueError("codec test leaf has an unproven external inclusion")
    # Reject alternative inclusion: a filename alone is never proof of cfg(test).
    for commit in (base, source):
        names = set(legacy.git(repo, "ls-tree", "-r", "--name-only", commit, "--", "crates/vizier-magic-wire").splitlines())
        patterns = [argument for leaf in sorted(selected) for argument in ("-e", Path(leaf).name)]
        if patterns and commit == source:
            names.update(line.removeprefix(commit + ":") for line in legacy.git(
                repo, "grep", "-l", "-F", *patterns, commit, "--", "crates").splitlines())
        for name in names:
            if not name.endswith(".rs") or name == PARENT:
                continue
            text = legacy.blob(repo, commit, name).decode()
            masked = _mask_rust(text)
            if name.startswith("crates/vizier-magic-wire/") and re.search(r"\binclude\s*!", masked):
                raise ValueError("codec test provenance cannot resolve a dynamic include")
            for leaf in selected:
                module = next(module for path, module in new_pairs if WIRE + path == leaf)
                alternate_mod = name.startswith("crates/vizier-magic-wire/") and re.search(
                    r"\bmod\s+(?:" + re.escape(module) + "|" + re.escape(Path(leaf).stem) + r")\s*;", masked)
                if (name != leaf and Path(leaf).name in text) or alternate_mod:
                    raise ValueError("codec test leaf has an alternative inclusion")
    for name in legacy.git(repo, "diff", "--name-only", base, source, "--", "crates").splitlines():
        if name.endswith(".rs") and name != PARENT:
            # No changed source may introduce macro-computed inclusion that a
            # literal module-path check cannot resolve, even outside the fence.
            data = legacy.blob(repo, source, name).decode()
            if re.search(r"\binclude\s*!", _mask_rust(data)):
                raise ValueError("changed source has an unproven dynamic include")


def require_sources(repo, base, source, case_paths, binding):
    grants = set(binding["path_grant"])
    changed = set(legacy.git(repo, "diff", "--name-only", base, source, "--",
                             *legacy.PROOF_SOURCES, *case_paths).splitlines())
    if TOPOLOGY not in changed or not changed <= grants:
        raise ValueError("codec proof requires exact granted protected source changes")
    before, after = (regular(repo, commit, TOPOLOGY) for commit in (base, source))
    old, new = list(CODEC.finditer(before)), list(CODEC.finditer(after))
    if (len(old) != 1 or len(new) != 1 or int(old[0][1]) != binding["old_state_codec"]
            or int(new[0][1]) != binding["new_state_codec"]
            or CODEC.sub(b"APPROVED_STATE_CODEC", before) != CODEC.sub(b"APPROVED_STATE_CODEC", after)):
        raise ValueError("codec topology change must be exactly the approved constant")
    remaining = changed - {TOPOLOGY}
    if remaining:
        test_changes(repo, base, source, remaining, grants)
