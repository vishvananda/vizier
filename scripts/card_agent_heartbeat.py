"""Keep one owned card-agent lease alive during a bounded operation."""

from __future__ import annotations

import os
import threading
from pathlib import Path

import card_agent_store as store


class LeaseHeartbeat:
    def __init__(
        self,
        database: Path,
        lease_kind: str,
        entity_id: str,
        worker: str,
        lease_seconds: int,
        *,
        interval_seconds: float | None = None,
        validation_id: str | None = None,
    ) -> None:
        self.database = database
        self.lease_kind = lease_kind
        self.entity_id = entity_id
        self.worker = worker
        self.lease_seconds = lease_seconds
        self.validation_id = validation_id
        self.interval_seconds = interval_seconds or max(30.0, lease_seconds / 4)
        if not 0 < self.interval_seconds < lease_seconds:
            raise ValueError("heartbeat interval must be shorter than its lease")
        self._stop = threading.Event()
        self._failure: BaseException | None = None
        self._thread: threading.Thread | None = None

    def start(self) -> None:
        if self._thread is not None:
            raise ValueError("lease heartbeat already started")
        store.renew_lease(
            self.database,
            self.lease_kind,
            self.entity_id,
            self.worker,
            self.lease_seconds,
            authority=os.environ.get("VIZIER_CARD_QUEUE_AUTHORITY"),
            validation_id=self.validation_id,
        )
        self._thread = threading.Thread(
            target=self._run,
            name=f"card-agent-{self.lease_kind}-heartbeat",
            daemon=True,
        )
        self._thread.start()

    def stop(self) -> None:
        if self._thread is None:
            return
        self._stop.set()
        self._thread.join(timeout=30)
        if self._thread.is_alive():
            raise RuntimeError("lease heartbeat did not stop")
        self.raise_if_failed()
        self._thread = None

    def raise_if_failed(self) -> None:
        if self._failure is not None:
            raise RuntimeError("lease heartbeat failed") from self._failure

    def __enter__(self) -> LeaseHeartbeat:
        self.start()
        return self

    def __exit__(self, exc_type, _exc, _traceback) -> bool:
        try:
            self.stop()
        except RuntimeError:
            if exc_type is None:
                raise
        return False

    def _run(self) -> None:
        while not self._stop.wait(self.interval_seconds):
            try:
                store.renew_lease(
                    self.database,
                    self.lease_kind,
                    self.entity_id,
                    self.worker,
                    self.lease_seconds,
                    authority=os.environ.get("VIZIER_CARD_QUEUE_AUTHORITY"),
                    validation_id=self.validation_id,
                )
            except BaseException as error:
                self._failure = error
                return
