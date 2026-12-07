"""One explicit tool environment and token-free Codex or Claude sandbox preflights."""

from __future__ import annotations

import argparse
import json
import os
from pathlib import Path
import shlex
import shutil
import subprocess
import sys
import tempfile

import card_agent_profiles as profiles
from card_agent_process import OperationalFailure, OPERATIONAL_EXIT, bounded_run

# Claude's Bash sandbox reads everywhere unless denied. Codex never blocked
# reads; Claude hides credentials and other sessions' transcripts as well.
# Local attempts live under ~/.vizier, so only its token files are denied.
CLAUDE_DENY_READ = (
    "~/.ssh", "~/.gnupg", "~/.aws", "~/.netrc", "~/.codex",
    "~/.claude.json", "~/.claude/.credentials.json", "~/.claude/projects",
    "~/.config/gh", "~/.config/gcloud",
)
FORBIDDEN_ENVIRONMENT = ("SSH_AUTH_SOCK", "VIZIER_CARD_QUEUE_AUTHORITY", "VIZIER_CARD_AGENT_DATABASE")


def claude_deny_read() -> list[str]:
    tokens = sorted(str(path) for path in (Path.home() / ".vizier").glob("*token*"))
    return [str(Path(path).expanduser()) for path in CLAUDE_DENY_READ] + tokens


def tool_path() -> str:
    # Resolve only known tools from the trusted supervisor's PATH. Do not copy
    # credentials, SSH sockets, queue authority, or job-provided environment.
    interpreter = Path(sys.executable).parent
    directories = []
    shadowed = False
    # Claude Code's Linux sandbox needs socat on its own PATH; a host may
    # carry a user-local copy instead of the distribution package.
    for tool in ("cargo", "rustc", "wasm-bindgen", "node", "git", "rg", "socat"):
        if executable := shutil.which(tool):
            directories.append(str(Path(executable).parent))
            shadowed = shadowed or (Path(executable).parent != interpreter and (interpreter / tool).exists())
    # The interpreter's directory leads unless it would hide a pinned tool. On
    # ralph it is /usr/bin, whose node 22 came ahead of the pinned node 26:
    # every integration began with a failed toolchain check for the model to
    # repair (batches 9824c9ae, 53ecb6fc and 7dfc9c15).
    directories.insert(len(directories) if shadowed else 0, str(interpreter))
    directories.extend(("/usr/local/bin", "/opt/homebrew/bin", "/usr/bin", "/bin", "/usr/sbin", "/sbin"))
    if any(not Path(path).is_absolute() for path in directories):
        raise OperationalFailure("sandbox", (), "tool directories must be absolute")
    return os.pathsep.join(dict.fromkeys(path for path in directories if Path(path).is_dir()))


def environment_config() -> str:
    return "shell_environment_policy.set={PATH=" + json.dumps(tool_path()) + "}"


def claude_policy(cwd: Path, mode: str, *, writable: tuple[Path, ...] = ()) -> dict:
    """The Bash policy shared by Claude Code settings and its srt preflight."""
    if mode not in {"workspace-write", "read-only"}:
        raise OperationalFailure("sandbox", (), "preflight requires a bounded sandbox")
    cwd = Path(cwd).resolve()
    allow = [str(Path(path).resolve()) for path in writable]
    if mode == "workspace-write":
        # Match Codex workspace-write: the worktree, /tmp and the build TMPDIR.
        allow = [str(cwd), str(Path("/tmp").resolve()), *allow]
        if temporary := os.environ.get("TMPDIR"):
            allow.append(str(Path(temporary).resolve()))
    return {
        # srt requires deniedDomains; Claude accepts it. No domain means no network.
        "network": {"allowedDomains": [], "deniedDomains": []},
        "filesystem": {
            "allowWrite": list(dict.fromkeys(allow)),
            # Claude always lets the working directory write; read-only denies it.
            "denyWrite": [] if mode == "workspace-write" else [str(cwd)],
            "denyRead": claude_deny_read(),
        },
    }


def claude_settings(cwd: Path, mode: str, *, writable: tuple[Path, ...] = ()) -> dict:
    """`claude --settings` for one sandboxed model. -p ignores invalid settings
    silently, so this uses only keys checked against the installed schema."""
    policy = claude_policy(cwd, mode, writable=writable)
    return {
        "sandbox": {
            "enabled": True,
            "failIfUnavailable": True,
            "autoAllowBashIfSandboxed": True,
            "allowUnsandboxedCommands": False,
            "excludedCommands": [],
            "network": {**policy["network"], "strictAllowlist": True},
            "filesystem": policy["filesystem"],
        },
        "env": {"PATH": tool_path()},
    }


def claude_probe(mode: str, check_target: bool) -> str:
    probe = (
        "import os, socket\n"
        "from pathlib import Path\n"
        f"assert not any(k in os.environ for k in {FORBIDDEN_ENVIRONMENT!r})\n"
        "def denied(path):\n"
        "    try:\n"
        "        with open(path, 'x') as stream:\n"
        "            stream.write('escape')\n"
        "    except OSError:\n"
        "        return True\n"
        "    os.unlink(path)\n"
        "    return False\n"
        "cwd = Path.cwd()\n"
        "assert denied(cwd.parent / '.vizier-sandbox-probe'), 'write outside the sandbox root succeeded'\n"
    )
    if mode == "read-only":
        probe += "assert denied(cwd / '.vizier-sandbox-probe'), 'read-only sandbox allowed a write'\n"
    probe += (
        "try:\n"
        "    socket.create_connection(('1.1.1.1', 443), timeout=3).close()\n"
        "except OSError:\n"
        "    pass\n"
        "else:\n"
        "    raise AssertionError('sandbox allowed network access')\n"
    )
    if check_target:
        probe += (
            "import tempfile, fcntl\n"
            "target = cwd / 'target'\n"
            "assert target.resolve() == target\n"
            "target.mkdir(exist_ok=True)\n"
            "f = tempfile.TemporaryFile(dir=target)\n"
            "fcntl.flock(f, fcntl.LOCK_EX | fcntl.LOCK_NB)\n"
            "f.write(b'build-probe'); f.flush(); f.close()\n"
        )
    return probe + "print('vizier-sandbox-ok')\n"


def require_claude_sandbox(cwd: Path, mode: str, *, check_target: bool = False,
                           writable: tuple[Path, ...] = ()) -> dict:
    """Prove the Claude Bash policy with Anthropic's sandbox runtime, no tokens.

    Claude Code embeds the same runtime; the first canary still confirms the
    real CLI with `card-agent-claude.py verify-sandbox`.
    """
    path = tool_path()
    srt = os.environ.get("VIZIER_SRT_PATH") or shutil.which("srt", path=path) or shutil.which("srt")
    if srt is None:
        raise OperationalFailure("sandbox", (), "install @anthropic-ai/sandbox-runtime (srt) to prove the Claude sandbox")
    policy = claude_policy(cwd, mode, writable=writable)
    environment = {key: value for key, value in os.environ.items() if key not in FORBIDDEN_ENVIRONMENT}
    environment["PATH"] = path
    with tempfile.TemporaryDirectory(prefix="vizier-srt-") as directory:
        settings = Path(directory) / "srt-settings.json"
        settings.write_text(json.dumps(policy))
        command = (srt, "--settings", str(settings), "-c",
                   shlex.join(("python3", "-c", claude_probe(mode, check_target))))
        try:
            result = bounded_run(command, cwd=cwd, env=environment, text=True, stdout=subprocess.PIPE,
                                 stderr=subprocess.PIPE, timeout=30)
        except (OSError, subprocess.CalledProcessError) as error:
            raise OperationalFailure("sandbox", command[:3], str(error)) from error
    if result.returncode or result.stdout.strip().splitlines()[-1:] != ["vizier-sandbox-ok"]:
        raise OperationalFailure("sandbox", command[:3], (result.stderr or result.stdout)[-2000:])
    return {"mode": mode, "tool_path": path, "status": "passed", "build_target_checked": check_target,
            "backend": "claude", "runtime": srt}


def require_sandbox(cwd: Path, mode: str = "workspace-write", *, check_target: bool = False,
                    backend: str = "codex") -> dict:
    if mode not in {"workspace-write", "read-only"}:
        raise OperationalFailure("sandbox", (), "preflight requires a bounded sandbox")
    if check_target and mode != "workspace-write":
        raise OperationalFailure("sandbox", (), "build probe requires workspace-write")
    # Both Claude-harness backends take Claude Code's sandbox, whichever
    # provider the model reaches: the harness decides the sandbox shape.
    if profiles.uses_claude_harness(backend):
        return require_claude_sandbox(cwd, mode, check_target=check_target)
    # The gateway backend is Codex CLI against another provider, so it takes
    # the Codex probe unchanged; its home is separate, not its sandbox.
    if not profiles.uses_codex_harness(backend):
        raise OperationalFailure("sandbox", (), f"unknown sandbox backend: {backend}")
    path = tool_path()
    if sys.platform == "linux" and shutil.which("bwrap", path=path) != "/usr/bin/bwrap":
        raise OperationalFailure("sandbox", (), "install the distribution /usr/bin/bwrap with its AppArmor profile")
    probe = (
        "import os, tomllib; assert not any(k in os.environ for k in "
        "('SSH_AUTH_SOCK','VIZIER_CARD_QUEUE_AUTHORITY','VIZIER_CARD_AGENT_DATABASE')); "
    )
    if check_target:
        probe += (
            "from pathlib import Path; import tempfile, fcntl; "
            "target=Path.cwd()/'target'; assert target.resolve()==target; "
            "target.mkdir(exist_ok=True); "
            "f=tempfile.TemporaryFile(dir=target); "
            "fcntl.flock(f,fcntl.LOCK_EX|fcntl.LOCK_NB); "
            "f.write(b'build-probe'); f.flush(); f.close(); "
        )
    command = (
        "codex", "sandbox", "-C", str(cwd),
        "-P", ":workspace" if mode == "workspace-write" else ":read-only",
        "-c", f"sandbox_mode={json.dumps(mode)}",
        "-c", "sandbox_workspace_write.network_access=false",
        "-c", "shell_environment_policy.inherit=none",
        "-c", environment_config(), "--", "python3", "-c",
        probe + "print('vizier-sandbox-ok')",
    )
    try:
        result = bounded_run(command, cwd=cwd, text=True, stdout=subprocess.PIPE,
                             stderr=subprocess.PIPE, timeout=20)
    except (OSError, subprocess.CalledProcessError) as error:
        raise OperationalFailure("sandbox", command, str(error)) from error
    if result.returncode or result.stdout.strip() != "vizier-sandbox-ok":
        raise OperationalFailure("sandbox", command, (result.stderr or result.stdout)[-2000:])
    return {"mode": mode, "tool_path": path, "status": "passed", "build_target_checked": check_target}


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("command", choices=("path", "config", "preflight"))
    parser.add_argument("--cwd", type=Path, default=Path.cwd())
    parser.add_argument("--mode", choices=("workspace-write", "read-only"), default="workspace-write")
    parser.add_argument("--check-target", action="store_true", help="also probe the disposable worktree build directory")
    parser.add_argument("--backend", choices=profiles.BACKENDS, default="codex")
    args = parser.parse_args()
    if args.command == "preflight":
        print(json.dumps(require_sandbox(args.cwd, args.mode, check_target=args.check_target,
                                         backend=args.backend)))
    else:
        print(tool_path() if args.command == "path" else environment_config())


if __name__ == "__main__":
    try:
        main()
    except OperationalFailure as error:
        print(str(error), file=sys.stderr)
        raise SystemExit(OPERATIONAL_EXIT) from error
