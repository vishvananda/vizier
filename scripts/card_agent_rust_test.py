"""One exact Rust proof identity, shared by admission, execution and inventory."""

from dataclasses import dataclass
import re


@dataclass(frozen=True)
class RustTest:
    package: str
    target: str | None
    name: str

    @property
    def selection_name(self):
        return (self.target or self.package.replace("-", "_")) + "::" + self.name

    @property
    def cargo_target(self):
        return ("--test", self.target) if self.target else ("--lib",)


def parse(value):
    match = re.fullmatch(
        r"([a-z0-9-]+)(?:@([a-z][a-z0-9_]*))?::"
        r"([A-Za-z_][A-Za-z0-9_]*(?:::[A-Za-z_][A-Za-z0-9_]*)*)", value
    ) if isinstance(value, str) else None
    if match is None:
        raise ValueError(f"invalid declared Rust test filter: {value}")
    return RustTest(*match.groups())
