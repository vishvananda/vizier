#!/usr/bin/env python3
"""Serve a read-only card queue dashboard on your LAN (local SQLite or SSH)."""

from __future__ import annotations

import argparse
import hashlib
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
import ipaddress
from pathlib import Path
import re
import shlex
import sqlite3
import socket
import shutil
import subprocess
import threading
import time
from urllib.parse import urlsplit

from card_agent_dashboard import summarize
from card_agent_dashboard_read import read
from card_agent_dashboard_sets import SetCoverage
from card_agent_dashboard_discovery import Discovery
from card_agent_dashboard_repair import read as repair_status
from card_agent_dashboard_reviewer import read as reviewer_status
from card_agent_dashboard_optimistic import read as optimistic_status
from card_agent_dashboard_integrator import (read as integrator_status, with_reviewers, with_remote,
                                             RemoteIntegrator, probe_failed)
from card_agent_dashboard_staging import (overlay, with_generated_packets, with_local_packet_reviews,
                                          with_local_usage)
from card_agent_dashboard_unlocks import with_unlocks
from card_agent_dashboard_art import Printings, with_printings
import card_agent_dashboard_publish as publisher
from card_agent_dashboard_payload import Payload, accepts_gzip, load as load_snapshot, save as save_snapshot, served
from card_agent_dashboard_usage import LocalIntegrationUsage, RemoteIntegrationUsage, combined_usage


ASSETS = Path(__file__).with_name("card-dashboard")
READER = Path(__file__).with_name("card_agent_dashboard_read.py")
STAGING_READER = Path(__file__).with_name("card_agent_dashboard_optimistic.py")


def ui_revision():
    return hashlib.sha256(b"".join(p.read_bytes() for p in sorted(ASSETS.iterdir()) if p.is_file())).hexdigest()[:16]


def local_addresses() -> set[str]:
    addresses = {"127.0.0.1", "::1"}
    try:
        addresses.update(entry[4][0] for entry in socket.getaddrinfo(socket.gethostname(), None))
    except OSError:
        pass
    try:
        # UDP connect selects the default interface without sending any packets.
        with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as probe:
            probe.connect(("1.1.1.1", 80))
            addresses.add(probe.getsockname()[0])
    except OSError:
        pass
    if shutil.which("ifconfig"):
        try:
            interfaces = subprocess.run(["ifconfig"], capture_output=True, text=True, timeout=3, check=True)
            addresses.update(re.findall(r"(?m)^\s+inet6? ([0-9a-fA-F:.]+)(?:%\S+)?\s", interfaces.stdout))
        except (OSError, subprocess.SubprocessError) as error:
            probe_failed("interface addresses (ifconfig)", error)
    return addresses


def host_allowed(value: str, allowed: set[str]) -> bool:
    try:
        parsed = urlsplit("//" + value)
        port = parsed.port
        return bool(value and parsed.hostname in allowed and not parsed.username and not parsed.password
                    and not parsed.path and not parsed.query and not parsed.fragment
                    and (port is None or 0 < port <= 65535))
    except ValueError:
        return False


class DualStackServer(ThreadingHTTPServer):
    address_family = socket.AF_INET6

    def server_bind(self):
        self.socket.setsockopt(socket.IPPROTO_IPV6, socket.IPV6_V6ONLY, 0)
        super().server_bind()


def url(address: str, port: int) -> str:
    return f"http://{'[' + address + ']' if ':' in address else address}:{port}/"


class SnapshotCache:
    def __init__(self, database: Path, ssh: str | None, interval: int, *, staging=False):
        self.database, self.ssh, self.interval = database, ssh, interval
        self.staging = staging
        self.lock = threading.Lock()
        self.value = None
        self.error = None
        self.checked = 0.0

    def get(self) -> dict:
        with self.lock:
            if time.monotonic() - self.checked >= self.interval:
                try:
                    if self.ssh:
                        # The legacy read sends about 8 MB of JSON; under a loaded host it has taken more
                        # than the old 15 s and the page showed "Refresh failed (TimeoutExpired)". Give it a
                        # minute and yield to the pipeline's own work on the host.
                        command = shlex.join(["nice", "-n", "10", "python3", "-", str(self.database)])
                        result = subprocess.run(
                            [
                                "ssh",
                                "-o",
                                "BatchMode=yes",
                                "-o",
                                "ConnectTimeout=5",
                                self.ssh,
                                command,
                            ],
                            input=(STAGING_READER if self.staging else READER).read_text(),
                            text=True,
                            capture_output=True,
                            timeout=60,
                            check=True,
                        )
                        raw = json.loads(result.stdout)
                    else:
                        raw = optimistic_status(self.database) if self.staging else read(self.database)
                    self.value = raw if self.staging else summarize(raw)
                    self.error = None
                except (
                    OSError,
                    ValueError,
                    KeyError,
                    TypeError,
                    sqlite3.Error,
                    subprocess.SubprocessError,
                ) as error:
                    self.error = f"Refresh failed ({type(error).__name__}); showing the last successful snapshot, if any."
                self.checked = time.monotonic()
            return {
                "data": self.value,
                "error": self.error,
                "source": self.ssh or "local",
                "refresh_seconds": self.interval,
            }


class Prefetched:
    """A slow source refreshed on its own thread, so no request waits on SSH.

    Each remote read takes seconds, and a request that found its cache stale
    used to pay for every stale source in turn, long enough for the page's
    requests to time out. The wrapped source keeps its own refresh interval;
    this only moves the waiting off the request path.
    """

    def __init__(self, source, period: float):
        self.source, self.period = source, period
        self.value, self.ready = None, threading.Event()
        threading.Thread(target=self._run, daemon=True, name=f"prefetch-{type(source).__name__}").start()

    def _run(self):
        while True:
            try:
                self.value = self.source.get()
            except Exception as error:  # the source reports its own failures; never let the thread die
                print(f"prefetch {type(self.source).__name__} failed: {type(error).__name__}: {error}", flush=True)
            self.ready.set()
            time.sleep(self.period)

    def get(self):
        self.ready.wait(timeout=120)
        return self.value


def handler(cache: SnapshotCache, allowed_hosts: set[str] | None = None, repair_state=None,
            staging_cache=None, integrator_state=None, reviewer_state=None,
            packet_review_states=(), remote_integrator=(), remote_usage=(), prebuild_seconds=None,
            snapshot_cache: Path | None = None, set_coverage=None, discovery=None, deck_catalog=None):
    allowed = {"localhost", "127.0.0.1"} if allowed_hosts is None else allowed_hosts
    local_usage = LocalIntegrationUsage(integrator_state)
    # One reader per host an integrator worker may run on (ralph, alpha); a single reader is accepted as is.
    remote_integrators = list(remote_integrator) if isinstance(remote_integrator, (list, tuple)) else [remote_integrator]
    remote_usages = list(remote_usage) if isinstance(remote_usage, (list, tuple)) else [remote_usage]
    printings = Printings(deck_catalog)
    def envelope() -> dict:
        """The whole snapshot, as the page reads it and as the site publisher sends it."""
        legacy, staged = cache.get(), staging_cache.get() if staging_cache else None
        if staged is not None:
            local_reviews = with_local_packet_reviews(staged['data'], packet_review_states)
            staged = {**staged, 'data': with_unlocks(with_generated_packets(with_local_usage(
                local_reviews, local_usage.get(),
                combined_usage([usage.get() for usage in remote_usages if usage is not None]))))}
        data = with_printings(overlay(legacy["data"], staged["data"] if staged else None), printings.get())
        integration = integrator_status(integrator_state)
        for remote in remote_integrators:
            if remote is not None:
                integration = with_remote(integration, remote.get())
        if reviewer_state is not None:
            integration = with_reviewers(integration, reviewer_status(reviewer_state))
        return served({**legacy, "data": data, "repair": repair_status(repair_state),
                       "staging": staged, "integrator": integration,
                       "set_coverage": set_coverage.get() if set_coverage else None,
                       "discovery": discovery.get() if discovery else None, "ui_revision": ui_revision()})

    # Until the first build lands, a request would wait on every remote read. The snapshot saved
    # before a restart answers instead, marked as such, so a restart never stalls the page.
    built = {"payload": load_snapshot(snapshot_cache, ui_revision()) if snapshot_cache else None}
    if prebuild_seconds:
        # Build and compress the snapshot off the request path; a request serves the latest build.
        def build():
            while True:
                try:
                    value = envelope()
                    built["payload"] = Payload.of(value)
                    if snapshot_cache and value.get("data") is not None:
                        save_snapshot(snapshot_cache, built["payload"])
                except Exception as error:
                    print(f"snapshot build failed: {type(error).__name__}: {error}", flush=True)
                time.sleep(prebuild_seconds)
        threading.Thread(target=build, daemon=True, name="snapshot-builder").start()

    class Handler(BaseHTTPRequestHandler):
        snapshot = staticmethod(envelope)

        def do_GET(self):
            if not host_allowed(self.headers.get("Host", ""), allowed):
                self.send_error(403)
                return
            encoding = None
            if self.path == "/api/snapshot":
                snapshot, mime = built["payload"] or Payload.of(envelope()), "application/json"
                encoding = "gzip" if accepts_gzip(self.headers.get("Accept-Encoding")) else None
                payload = snapshot.gzip if encoding else snapshot.identity
            elif self.path in {"/", "/dashboard.js", "/dashboard.css", "/status.mjs"}:
                filename = "index.html" if self.path == "/" else self.path[1:]
                payload = (ASSETS / filename).read_bytes()
                if filename == "dashboard.js":
                    payload = payload.replace(b"__DASHBOARD_REVISION__", ui_revision().encode())
                mime = {
                    "index.html": "text/html",
                    "dashboard.js": "text/javascript",
                    "dashboard.css": "text/css",
                    "status.mjs": "text/javascript",
                }[filename]
            else:
                self.send_error(404)
                return
            self.send_response(200)
            self.send_header("Content-Type", mime + "; charset=utf-8")
            self.send_header("Content-Length", str(len(payload)))
            if self.path == "/api/snapshot":
                self.send_header("Vary", "Accept-Encoding")
            if encoding:
                self.send_header("Content-Encoding", encoding)
            self.send_header("Cache-Control", "no-store")
            self.send_header("X-Content-Type-Options", "nosniff")
            self.send_header(
                "Content-Security-Policy",
                "default-src 'self'; script-src 'self' https://cdn.jsdelivr.net; style-src 'self' https://cdn.jsdelivr.net; font-src https://cdn.jsdelivr.net; img-src 'self' data: https://cards.scryfall.io; connect-src 'self'; frame-ancestors 'none'",
            )
            self.end_headers()
            self.wfile.write(payload)

        def log_message(self, *args):
            pass

    return Handler


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--database",
        type=Path,
        required=True,
        help="Absolute SQLite path on the selected host; opened read-only",
    )
    parser.add_argument(
        "--ssh",
        help="SSH alias for the coordinator host (for example ralph); no remote install needed",
    )
    parser.add_argument("--port", type=int, default=8840)
    parser.add_argument('--staging-database', type=Path, help='Optional staging SQLite path on the same selected host; read-only. Its driver, integrator and integrator-worker status beside it are read too')
    parser.add_argument("--discovery", nargs=2, metavar=("INTAKE", "LEDGER"),
                        help="Discovery intake SQLite and the sweep ledger on the --ssh host (needs --staging-database): "
                             "the sweeps' issue families and the fix packets made from them, without paths")
    parser.add_argument("--repair-state", type=Path, help="Private local supervisor state; expose only status")
    parser.add_argument("--integrator-state", type=Path, help="Private local integration state; expose only live execution status")
    parser.add_argument("--remote-integrator-state", type=Path, help="Integrator worker state on the --ssh host; its live execution status and its Codex turns' usage are read there. Needs --remote-executor")
    parser.add_argument("--remote-executor", type=Path, help="Pinned pipeline checkout on the --ssh host that reads --remote-integrator-state")
    parser.add_argument("--remote-integrator", nargs=3, action="append", default=[], metavar=("HOST", "STATE", "EXECUTOR"),
                        help="Another host an integrator worker runs on: its SSH alias, worker state and pinned checkout; "
                        "read like --remote-integrator-state. Repeatable")
    parser.add_argument("--reviewer-state", type=Path, help="Private local staging review state; expose only live execution status")
    parser.add_argument("--packet-review-state", type=Path, action="append", default=[],
                        help="Private local packet reviewer state; expose only bounded live execution identity")
    parser.add_argument("--bind", default="::" if socket.has_dualstack_ipv6() else "0.0.0.0", help="IP interface; default dual-stack all interfaces where available. Use 127.0.0.1 for local-only access")
    parser.add_argument("--allow-host", action="append", default=[], help="Additional LAN hostname accepted in the HTTP Host header")
    parser.add_argument("--refresh-seconds", type=int, default=15)
    parser.add_argument("--publish-url", help="Site endpoint that stores the snapshot for the hosted workshop page, "
                        "for example https://vizier.fyi/api/workshop/snapshot. Needs --publish-token-file")
    parser.add_argument("--publish-token-file", type=Path, help="Private file holding the site's publish token")
    parser.add_argument("--publish-seconds", type=int, default=60)
    parser.add_argument("--deck-catalog", type=Path, help="The hosted app's deck catalog directory "
                        "(catalog.json and presentation.json); cards show its default printing's art")
    parser.add_argument("--snapshot-cache", type=Path, help="Private local file that keeps the latest snapshot "
                        "(gzip JSON), served while the first read after a restart runs")
    args = parser.parse_args()
    if (
        not args.database.is_absolute()
        or (args.staging_database is not None and not args.staging_database.is_absolute())
        or (args.integrator_state is not None and not args.integrator_state.is_absolute())
        or (args.reviewer_state is not None and not args.reviewer_state.is_absolute())
        or (args.remote_integrator_state is None) != (args.remote_executor is None)
        or (args.remote_integrator_state is not None and not (
            args.ssh and args.remote_integrator_state.is_absolute() and args.remote_executor.is_absolute()))
        or any(not path.is_absolute() for path in args.packet_review_state)
        or any(not re.fullmatch(r"[A-Za-z0-9][A-Za-z0-9.-]*", host) or not Path(state).is_absolute()
               or not Path(executor).is_absolute() for host, state, executor in args.remote_integrator)
        or not 5 <= args.refresh_seconds <= 300
        or not 1024 <= args.port <= 65535
        or (args.snapshot_cache is not None and not args.snapshot_cache.is_absolute())
        or (args.deck_catalog is not None and not args.deck_catalog.is_absolute())
        or (args.publish_url is None) != (args.publish_token_file is None)
        or (args.publish_url is not None and not (
            re.fullmatch(r"https://[A-Za-z0-9.-]+/[A-Za-z0-9/_-]+", args.publish_url)
            and args.publish_token_file.is_absolute() and 30 <= args.publish_seconds <= 3600))
    ):
        parser.error(
            "use an absolute database path, refresh 5–300 seconds, and port 1024–65535"
        )
    if args.ssh and not re.fullmatch(r"[A-Za-z0-9][A-Za-z0-9@._-]*", args.ssh):
        parser.error("invalid SSH alias")
    try:
        ipaddress.ip_address(args.bind)
    except ValueError:
        parser.error("--bind must be an IP address")
    if any(not re.fullmatch(r"[A-Za-z0-9][A-Za-z0-9.-]*", name) for name in args.allow_host):
        parser.error("--allow-host must be a hostname without a scheme or port")
    addresses = local_addresses() if args.bind in {"0.0.0.0", "::"} else {args.bind}
    allowed = addresses | {"localhost", "127.0.0.1", "::1"} | {name.lower() for name in args.allow_host}
    server_type = DualStackServer if ":" in args.bind else ThreadingHTTPServer
    # Every remote source refreshes on its own thread and the snapshot is built in the background,
    # so a page request never waits on SSH.
    period = max(5, args.refresh_seconds // 2)
    remotes = ([(args.ssh, args.remote_integrator_state, args.remote_executor)] if args.remote_integrator_state else []) + [
        (host, Path(state), Path(executor)) for host, state, executor in args.remote_integrator]
    served = handler(Prefetched(SnapshotCache(args.database, args.ssh, args.refresh_seconds), period), allowed,
                args.repair_state.resolve() if args.repair_state else None,
                Prefetched(SnapshotCache(args.staging_database,args.ssh,args.refresh_seconds,staging=True), period)
                if args.staging_database else None,
                args.integrator_state, args.reviewer_state, args.packet_review_state,
                [Prefetched(RemoteIntegrator(host, executor, state, args.refresh_seconds), period)
                 for host, state, executor in remotes],
                [Prefetched(RemoteIntegrationUsage(host, state), period) for host, state, _ in remotes],
                prebuild_seconds=5, snapshot_cache=args.snapshot_cache,
                set_coverage=Prefetched(SetCoverage(args.ssh, args.staging_database), 60)
                if args.staging_database else None,
                discovery=Prefetched(Discovery(args.ssh, *args.discovery, args.staging_database), 60)
                if args.discovery and args.staging_database else None,
                deck_catalog=args.deck_catalog)
    server = server_type((args.bind, args.port), served)
    if args.publish_url:
        publisher.token(args.publish_token_file)  # refuse a bad token file at start, not an hour later
        threading.Thread(target=publisher.run, daemon=True, name="workshop-publisher",
                         args=(served.snapshot, args.publish_url, args.publish_token_file, args.publish_seconds)).start()
        print(f"Publishing the snapshot to {args.publish_url} every {args.publish_seconds}s", flush=True)
    for address in sorted(addresses):
        ip = ipaddress.ip_address(address)
        if not (ip.is_loopback or ip.is_link_local or ip.is_unspecified):
            print(f"LAN: {url(address, args.port)}", flush=True)
    print(f"Listening on {args.bind}; read-only, no login. Use only on a trusted network.", flush=True)
    print(
        f"Card queue: http://localhost:{args.port}/ (read-only; Ctrl-C to stop)",
        flush=True,
    )
    try:
        server.serve_forever()
    except KeyboardInterrupt:
        pass
    finally:
        server.server_close()


if __name__ == "__main__":
    main()
