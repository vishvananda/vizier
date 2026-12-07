"""Resolve and execute explicitly reviewed private evidence, never templates.

Ownership alone does not prove a case: an admitted ID names committed source,
paired fixture bytes and a full root-test selector, which must actually run.
"""
from functools import cache
import json
from pathlib import Path
import re
import subprocess

import card_agent_proven_features as features
import release_binding as binding

MANIFEST = "policy/private-proof-tests.json"
PACKETS = "design/real-card-compliance-packets.jsonl"
POLICY = "policy/proven-features.json"
CRATE = Path("crates/vizier-compliance/src")
SELECTOR = re.compile(r"[a-z][a-z0-9_]*(?:::[a-z][a-z0-9_]*)+")


def _tracked(root: Path, paths: set[str]) -> bool:
    rows = subprocess.check_output(
        ["git", "ls-tree", "-r", "--name-only", "-z", "HEAD", "--", *sorted(paths)], cwd=root,
    )
    return paths <= {row.decode() for row in rows.split(b"\0") if row}


def _public_templates(root: Path) -> set[str]:
    return {row.case_id for entry in features.features(root / POLICY) for row in features.entry_templates(entry)}


def _rust_tokens(text: str) -> list[str] | None:
    """Tokenize enough Rust to locate a direct test body, refusing malformed text.

    Comments and literal contents cannot forge fixture macro calls or braces.
    """
    tokens = []
    pos = 0
    while pos < len(text):
        if text[pos].isspace():
            pos += 1
        elif text.startswith("//", pos):
            end = text.find("\n", pos + 2)
            pos = len(text) if end < 0 else end + 1
        elif text.startswith("/*", pos):
            pos += 2
            depth = 1
            while depth and pos < len(text):
                if text.startswith("/*", pos):
                    depth += 1
                    pos += 2
                elif text.startswith("*/", pos):
                    depth -= 1
                    pos += 2
                else:
                    pos += 1
            if depth:
                return None
        elif raw := re.match(r'(?:br|r)(#{0,255})"', text[pos:]):
            end_mark = '"' + raw.group(1)
            end = text.find(end_mark, pos + raw.end())
            if end < 0:
                return None
            tokens.append("<raw-string>")
            pos = end + len(end_mark)
        elif text[pos] == '"' or text.startswith('b"', pos):
            start = pos
            pos += 2 if text[pos] == "b" else 1
            while pos < len(text) and text[pos] != '"':
                pos += 2 if text[pos] == "\\" else 1
            if pos >= len(text):
                return None
            pos += 1
            tokens.append(text[start:pos])
        elif text[pos] == "'" and (char := re.match(r"'(?:\\.|[^'\\])'", text[pos:])):
            tokens.append("<char>")
            pos += char.end()
        elif word := re.match(r"[A-Za-z_][A-Za-z0-9_]*", text[pos:]):
            tokens.append(word.group())
            pos += word.end()
        else:
            tokens.append(text[pos])
            pos += 1
    return tokens


def _top_level_indices(tokens: list[str]):
    depth = 0
    for i, token in enumerate(tokens):
        if depth == 0:
            yield i
        depth += (token == "{") - (token == "}")


def _module_source(
    tokens: list[str], parent: Path, module: str,
) -> tuple[Path, ...]:
    """Resolve a directly declared external module without guessing aliases."""
    slots = [i for i in _top_level_indices(tokens) if tokens[i:i + 3] == ["mod", module, ";"]]
    if len(slots) != 1:
        return ()
    end = slots[0]
    if end >= 4 and tokens[end - 1] == ")":
        start = end - 2
        while start >= 0 and tokens[start] not in ("(", ")"):
            start -= 1
        if start > 0 and tokens[start - 1:start + 1] == ["pub", "("]:
            end = start - 1
    elif end and tokens[end - 1] == "pub":
        end -= 1
    paths = []
    while end and tokens[end - 1] == "]":
        start = end - 2
        depth = 1
        while start >= 0 and depth:
            depth += (tokens[start] == "]") - (tokens[start] == "[")
            start -= 1
        if start < 0 or tokens[start] != "#":
            break
        attr = tokens[start + 2:end - 1]
        if attr[:1] == ["cfg_attr"] and "path" in attr:
            # Do not infer a source when cfg can redirect this declaration.
            return ()
        if attr[:1] == ["path"]:
            if len(attr) != 3 or attr[1] != "=" or not re.fullmatch(r'"[a-zA-Z0-9_./-]+"', attr[2]):
                return ()
            paths.append(Path(attr[2][1:-1]))
        end = start
    if paths:
        if len(paths) != 1 or paths[0].is_absolute() or ".." in paths[0].parts:
            return ()
        return (parent.parent / paths[0],)
    directory = parent.parent if parent.name in {"lib.rs", "mod.rs"} else parent.with_suffix("")
    return directory / f"{module}.rs", directory / module / "mod.rs"


def _direct_test_includes(owner_text: str, name: str, input_path: str, check_path: str) -> bool:
    tokens = _rust_tokens(owner_text)
    if tokens is None:
        return False
    header = ["#", "[", "test", "]", "fn", name, "(", ")", "{"]
    locations = [i + len(header) for i in _top_level_indices(tokens) if tokens[i:i + len(header)] == header]
    if len(locations) != 1:
        return False
    start = locations[0]
    depth = 1
    end = start
    while end < len(tokens) and depth:
        depth += (tokens[end] == "{") - (tokens[end] == "}")
        end += 1
    if depth:
        return False
    body = tokens[start:end - 1]

    def has_include(path: str, macros: tuple[str, ...]) -> bool:
        return any(body[i:i + 5] == [macro, "!", "(", f'"{path}"', ")"]
                   or body[i:i + 6] == [macro, "!", "(", f'"{path}"', ",", ")"]
                   for i in range(len(body)) for macro in macros)

    return has_include(input_path, ("include_str", "include_bytes")) and has_include(check_path, ("include_str",))


def reviewed(root: Path, requested: frozenset[str]) -> dict[str, str]:
    """Return reviewed case-to-selector mappings; invalid ownership fails closed."""
    manifest_path = root / MANIFEST
    if not manifest_path.is_file():
        return {}
    data = json.loads(binding.regular(root, MANIFEST).read_text(encoding="utf-8"))
    if (not isinstance(data, dict) or set(data) != {"schema", "proofs"}
            or type(data["schema"]) is not int or data["schema"] != 1
            or not isinstance(data["proofs"], list)):
        raise ValueError("invalid private proof manifest")
    rows = {}
    for row in data["proofs"]:
        if not isinstance(row, dict) or set(row) != {"case", "owner", "input", "check", "selector"}:
            raise ValueError("invalid private proof mapping")
        if any(not isinstance(value, str) or not value for value in row.values()) or row["case"] in rows:
            raise ValueError("duplicate or malformed private proof mapping")
        rows[row["case"]] = row
    selected = requested & rows.keys()
    if not selected:
        return {}
    templates = _public_templates(root)
    packet_owners = {}
    with binding.regular(root, PACKETS).open(encoding="utf-8") as source:
        for packet in map(json.loads, source):
            for case, owner in packet.get("unit_tests", ()):
                packet_owners.setdefault(case, []).append(owner)
    @cache
    def module_chain(modules: tuple[str, ...]) -> tuple[Path, ...]:
        if not modules:
            return (CRATE / "lib.rs",)
        prefix = module_chain(modules[:-1])
        if not prefix:
            return ()
        parent = prefix[-1]
        try:
            tokens = _rust_tokens(binding.regular(root, str(parent)).read_text(encoding="utf-8"))
        except (OSError, UnicodeError, ValueError):
            return ()
        if tokens is None:
            return ()
        candidates = tuple(path for path in _module_source(tokens, parent, modules[-1])
                           if path.is_relative_to(CRATE) and (root / path).is_file())
        return (*prefix, candidates[0]) if len(candidates) == 1 else ()

    result = {}
    for case in sorted(selected):
        row = rows[case]
        if case in templates:
            continue
        owner, source, check = (Path(row[key]) for key in ("owner", "input", "check"))
        if (owner.parent != CRATE or owner.suffix != ".rs"
                or not source.is_relative_to(CRATE / "testdata") or source.suffix != ".mtg"
                or any(".." in path.parts for path in (owner, source, check))
                or check != source.with_suffix(".check")
                or SELECTOR.fullmatch(row["selector"]) is None
                or packet_owners.get(case) != [str(owner)]):
            continue
        *modules, test = row["selector"].split("::")
        chain = module_chain(tuple(modules))
        if not chain or chain[-1] != owner:
            continue
        names = {MANIFEST, PACKETS, POLICY, *(str(path) for path in (*chain, source, check))}
        if not _tracked(root, names):
            continue
        try:
            owner_text = binding.regular(root, str(owner)).read_text(encoding="utf-8")
            input_text = binding.regular(root, str(source)).read_text(encoding="utf-8")
            expected = binding.regular(root, str(check)).read_text(encoding="utf-8")
        except (OSError, UnicodeError, ValueError):
            continue
        relative_input = source.relative_to(owner.parent).as_posix()
        relative_check = check.relative_to(owner.parent).as_posix()
        identity = re.search(r'^id = "([^"]+)";', input_text, re.M)
        if (identity is None or identity.group(1) != case or not expected.strip()
                or not _direct_test_includes(owner_text, test, relative_input, relative_check)):
            continue
        result[case] = row["selector"]
    return result


def build_test_binary(root: Path) -> Path:
    command = ["cargo", "test", "--locked", "--profile", "fast", "-p", "vizier-compliance",
               "--lib", "--features", "oracle-grammar", "--no-run", "--message-format=json"]
    result = subprocess.run(command, cwd=root, check=True, stdout=subprocess.PIPE, text=True)
    messages = [json.loads(line) for line in result.stdout.splitlines() if line.strip()]
    binaries = [message["executable"] for message in messages
                if message.get("reason") == "compiler-artifact"
                and message.get("target", {}).get("name") == "vizier_compliance"
                and message.get("profile", {}).get("test") is True and message.get("executable")]
    if len(binaries) != 1 or not messages or messages[-1].get("reason") != "build-finished" or messages[-1].get("success") is not True:
        raise ValueError("private proof build did not identify one successful test binary")
    path = Path(binaries[0])
    return path if path.is_absolute() else root / path


def run_selector(root: Path, binary: Path, selector: str) -> bool:
    """Require discovery and exactly one successful execution, never a filtered zero."""
    try:
        listing = subprocess.run([str(binary), "--exact", selector, "--list"], cwd=root,
                                 capture_output=True, text=True, timeout=300)
    except (OSError, subprocess.TimeoutExpired):
        return False
    if listing.returncode != 0 or listing.stdout.splitlines() != [f"{selector}: test", "", "1 test, 0 benchmarks"]:
        return False
    try:
        result = subprocess.run([str(binary), "--exact", selector], cwd=root,
                                capture_output=True, text=True, timeout=300)
    except (OSError, subprocess.TimeoutExpired):
        return False
    lines = result.stdout.splitlines()
    return (result.returncode == 0 and lines.count("running 1 test") == 1
            and lines.count(f"test {selector} ... ok") == 1
            and sum(bool(re.fullmatch(r"test result: ok\. 1 passed; 0 failed; 0 ignored; .*", line))
                    for line in lines) == 1)
