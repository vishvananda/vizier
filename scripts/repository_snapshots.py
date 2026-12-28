from pathlib import Path
import shutil
import subprocess
import sys


def clone_or_copy(source: Path, target: Path) -> None:
    command = (
        ("cp", "-c", str(source), str(target))
        if sys.platform == "darwin"
        else ("cp", "--reflink=auto", "--", str(source), str(target))
    )
    result = subprocess.run(command, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    if result.returncode != 0:
        shutil.copyfile(source, target)
        shutil.copymode(source, target)
