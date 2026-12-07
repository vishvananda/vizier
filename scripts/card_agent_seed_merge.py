"""Resolve what is mechanical when a candidate is carried across a newer main.

A review runs on current main, so a candidate built days earlier is merged
across every commit since. Most of what conflicts is not a disagreement:

- A file publication generates (a cardpack, a census). Nobody merges those
  by hand; main's copy is taken and `check` regenerates the packet's part.
- A set's aggregate evidence, which publication regenerates only for cards the
  supported catalog already holds: its rows are merged by key, so every
  packet's rows for its own cards survive.
- Two insertions at one point: main added a module, an arm or a test where the
  packet also added one, and neither touched what was there. Both are kept,
  main's first.
- An unordered name list both sides changed: the names of a `use path::{...}`
  or the alternatives of an or-pattern. rustfmt reflows the block when one
  name is added, so the two edits clash as text and not as meaning. The list
  is merged as a set and rustfmt must accept the file before it is kept.

Everything else keeps its conflict markers for the reviewer, now with the
common ancestor's text between them. ice-cap-e5ea6c06 crossed 241 commits and
arrived with ten conflicted files; its module list and its cardpack evidence
were two of them.
"""
from pathlib import Path
import re
import subprocess
import tempfile

import card_agent_validation_publication as publication

OURS, BASE, SPLIT, THEIRS = "<<<<<<<", "|||||||", "=======", ">>>>>>>"
MAX_FILE_BYTES = 4_000_000


AGGREGATE_EVIDENCE = re.compile(r"fixtures/cardpacks/(?:sets/[A-Z0-9]{3}|unlimited)-playtest\.evidence")


def generated(path: str) -> bool:
    return any(re.fullmatch(pattern, path) for pattern in publication.GENERATED_PATHS)


def union_evidence(target: Path, versions: list[bytes], path: str) -> int:
    """Merge a set's aggregate evidence by row key and return how many rows the packet alone added.

    The file is generated, but not whole: publication regenerates a card's rows
    only once the supported catalog holds the card, and each packet's rows for
    its own cards enter the tree only through its candidate. Taking main's copy
    dropped them (card_evidence.merge_rows says which batches restored them by
    hand), so every row either side holds is kept, in the generator's order,
    and the result must parse as the aggregate it replaces.
    """
    import card_evidence
    ours, base, theirs = (value.decode("utf-8") for value in versions)
    records, from_packet = card_evidence.merge_rows(ours, base, theirs, path)
    data = card_evidence.assemble_bytes(records)
    target.write_bytes(data)
    card_evidence.parse_aggregate(target)
    return from_packet


def blob(repo: Path, commit: str, path: str) -> bytes | None:
    done = subprocess.run(("git", "show", f"{commit}:{path}"), cwd=repo, stdout=subprocess.PIPE,
                          stderr=subprocess.DEVNULL)
    return done.stdout if done.returncode == 0 else None


ITEM = re.compile(r"[A-Za-z_][\w:]*(?:\s*\{\s*\.\.\s*\}|\s*\(\s*(?:\.\.|_)\s*\))?(?:\s+as\s+\w+)?")
LIST_OPEN = re.compile(r"^\s*(?:pub(?:\([a-z]+\))?\s+)?use\s+[\w:]+::\{\s*")
LIST_CLOSE = re.compile(r"\s*\}\s*;\s*$")


def name_list(lines: list[str]) -> tuple[str, str, list[str], str] | None:
    """Read a run of lines as one unordered list of names: (opening, separator, items, closing).

    Two shapes qualify, both sets whose order means nothing: the names of a
    `use path::{...}` list and the alternatives of an or-pattern. rustfmt packs
    them several to a line and reflows the block when one is added, so two
    one-word additions arrive as a whole-block clash.
    """
    text = "".join(lines)
    opening = LIST_OPEN.match(text)
    body = text[opening.end():] if opening else text
    closing = LIST_CLOSE.search(body) if opening else None
    if closing:
        body = body[:closing.start()]
    separator = "|" if "|" in body else ","
    items = [part.strip() for part in body.split(separator)]
    if items and not items[0]:
        items = items[1:]      # a continuation line that starts with the separator
    if items and not items[-1]:
        items = items[:-1]     # a trailing separator
    if not items or any(ITEM.fullmatch(item) is None for item in items) or len(set(items)) != len(items):
        return None
    return (opening.group(0) if opening else "", separator, items, closing.group(0) if closing else "")


def union_names(ours: list[str], base: list[str], theirs: list[str]) -> list[str] | None:
    """Three-way merge of a name list as a set, written one name per line for rustfmt to lay out."""
    lists = [name_list(side) for side in (ours, base, theirs)]
    if any(value is None for value in lists):
        return None
    frames = {(tuple(value[0].split()), value[1], tuple(value[3].split())) for value in lists}
    if len(frames) != 1:
        return None  # another path, another separator, or a list that closes on one side only
    (opening, separator, mine, closing), (_, _, old, _), (_, _, yours, _) = lists
    kept = [item for item in mine if item in yours or item not in old]      # theirs removed what it lacks from old
    kept += [item for item in yours if item not in mine and item not in old]
    if not kept:
        return None
    indent = re.match(r"\s*", ours[0] if ours else theirs[0]).group(0)
    leading = (ours[0] if ours else theirs[0]).lstrip().startswith(separator)
    trailing = "".join(ours).rstrip().endswith(separator) or "".join(theirs).rstrip().endswith(separator)
    if separator == "|":
        rows = [f"{indent}{'| ' if leading or index else ''}{item}" for index, item in enumerate(kept)]
        if trailing:
            rows[-1] += " |"
    else:
        rows = [f"{indent}{item}," for item in kept]
        if not trailing and not closing:
            rows[-1] = rows[-1][:-1]
    rows[0] = opening + rows[0].lstrip() if opening else rows[0]
    return [row + "\n" for row in rows[:-1]] + [rows[-1] + closing.rstrip("\n") + "\n"]


def union_insertions(merged: str, *, lists: bool = False) -> tuple[str, int, int]:
    """Settle every mechanical region of a zdiff3 merge; return the text, how many settled and how many are left.

    A region whose ancestor text is empty keeps both sides. With `lists`, a
    region that is one unordered name list on all three sides is merged as a set.
    """
    output: list[str] = []
    region: dict[str, list[str]] | None = None
    side = ""
    kept = left = 0
    for line in merged.splitlines(keepends=True):
        marker = line[:7]
        if region is None:
            if marker == OURS and line[7:8] in (" ", "\n"):
                region, side = {"ours": [], "base": [], "theirs": [], "open": [line]}, "ours"
            else:
                output.append(line)
        elif marker == BASE and side == "ours":
            region["open"].append(line)
            side = "base"
        elif marker == SPLIT and side == "base" and line.strip() == SPLIT:
            region["open"].append(line)
            side = "theirs"
        elif marker == THEIRS and side == "theirs":
            names = union_names(region["ours"], region["base"], region["theirs"]) if lists and region["base"] else None
            if not region["base"]:
                kept += 1
                ours = region["ours"]
                if ours and not ours[-1].endswith("\n"):
                    ours = ours[:-1] + [ours[-1] + "\n"]
                output += ours + region["theirs"]
            elif names is not None:
                kept += 1
                output += names
            else:
                left += 1
                output += ([region["open"][0]] + region["ours"] + [region["open"][1]] + region["base"]
                           + [region["open"][2]] + region["theirs"] + [line])
            region, side = None, ""
        else:
            region[side].append(line)
    if region is not None:
        raise ValueError("merge output ended inside a conflict region")
    return "".join(output), kept, left


def formatted(text: str) -> str | None:
    """rustfmt's layout of `text`, or None when it does not parse or rustfmt is absent."""
    try:
        done = subprocess.run(("rustfmt", "--edition", "2024", "--emit", "stdout"), input=text, text=True,
                              stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, timeout=60)
    except (OSError, subprocess.SubprocessError):
        return None
    return done.stdout if done.returncode == 0 and done.stdout.strip() else None


def ours_only(text: str) -> str:
    """The text with every remaining conflict region replaced by main's side, to ask rustfmt whether it parses."""
    output, side = [], None
    for line in text.splitlines(keepends=True):
        marker = line[:7]
        if side is None and marker == OURS and line[7:8] in (" ", "\n"):
            side = "ours"
        elif side == "ours" and marker == BASE:
            side = "skip"
        elif side == "skip" and marker == THEIRS:
            side = None
        elif side in (None, "ours"):
            output.append(line)
    return "".join(output)


def resolve(worktree: Path, repo: Path, ancestor: str, theirs: str, conflicts: list[str]) -> dict:
    """Settle the mechanical conflicts in `worktree` (whose HEAD is main) and report the rest."""
    result = {"generated": [], "unioned": {}, "evidence": {}, "left": []}
    for path in conflicts:
        target = worktree / path
        if AGGREGATE_EVIDENCE.fullmatch(path):
            versions = [blob(worktree, "HEAD", path), blob(repo, ancestor, path), blob(repo, theirs, path)]
            try:
                if versions[1] is None and None not in versions[::2]:
                    import card_evidence
                    versions[1] = card_evidence.empty_like(versions[0].decode("utf-8"))  # a set both sides began
                if None in versions:
                    raise ValueError("deleted on one side")
                result["evidence"][path] = union_evidence(target, versions, path)
            except (ValueError, UnicodeDecodeError):
                result["left"].append(path)
            continue
        if generated(path):
            # Main's copy; an unmerged file that main does not have cannot be generated output here.
            if subprocess.run(("git", "checkout", "HEAD", "--", path), cwd=worktree,
                              stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL).returncode == 0:
                result["generated"].append(path)
                continue
        versions = [blob(worktree, "HEAD", path), blob(repo, ancestor, path), blob(repo, theirs, path)]
        if (None in versions or target.is_symlink() or any(len(value) > MAX_FILE_BYTES or b"\0" in value
                                                          for value in versions)):
            result["left"].append(path)  # added on both sides, deleted on one, or not text
            continue
        with tempfile.TemporaryDirectory() as directory:
            names = []
            for label, value in zip(("main", "ancestor", "packet"), versions):
                names.append(str(Path(directory) / label))
                Path(names[-1]).write_bytes(value)
            merged = subprocess.run(("git", "merge-file", "-p", "--zdiff3", "-L", "main", "-L", "ancestor",
                                     "-L", "packet", *names), stdout=subprocess.PIPE)
        if merged.returncode < 0 or merged.returncode > 127:
            result["left"].append(path)
            continue
        try:
            source = merged.stdout.decode("utf-8")
            text, kept, left = union_insertions(source)
            if path.endswith(".rs") and left:
                # Name lists are merged as sets only when rustfmt confirms the result still parses.
                wider, wider_kept, wider_left = union_insertions(source, lists=True)
                laid_out = formatted(ours_only(wider)) if wider_left < left else None
                if laid_out is not None:
                    text, kept, left = (laid_out if not wider_left else wider), wider_kept, wider_left
        except (UnicodeDecodeError, ValueError):
            result["left"].append(path)
            continue
        target.write_text(text, encoding="utf-8")
        if kept:
            result["unioned"][path] = kept
        if left:
            result["left"].append(path)
    return result


def describe(result: dict) -> str:
    """What the reviewer is told."""
    lines = []
    if result["generated"]:
        lines.append("These generated files conflicted; main's copy was taken and `check` regenerates your part:\n"
                     + "".join(f"  {path}\n" for path in result["generated"][:40]))
    if result["evidence"]:
        lines.append("A set's aggregate evidence conflicted; the rows of both sides were kept by row key, in the "
                     "generator's order (rows only the packet held):\n"
                     + "".join(f"  {path} ({count})\n" for path, count in list(result["evidence"].items())[:40]))
    if result["unioned"]:
        lines.append("Where main and the packet had both only inserted lines at one point, both were kept, main's "
                     "first, and a `use` list or or-pattern both sides changed was merged as a set. Nothing checked "
                     "that they belong together, so look for a duplicate definition, arm or tag:\n" + "".join(f"  {path} ({count})\n" for path, count in list(result["unioned"].items())[:40]))
    if result["left"]:
        lines.append("These files still have conflict markers (main, the common ancestor, the packet); resolve "
                     "them first:\n" + "".join(f"  {path}\n" for path in result["left"][:60]))
    return "".join(lines)
