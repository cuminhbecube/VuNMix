"""Attach read-only tests inside an ephemeral checkout, never in main."""
import os
import shutil
from pathlib import Path
root = Path(__file__).resolve().parents[2]
qa = Path(__file__).resolve().parent
assert os.environ.get("GITHUB_ACTIONS") == "true"
shutil.copy(qa / "core.rs", root / "desktop-rs/core/tests/qa060.rs")
for name in ("transport", "updates"):
    path = root / f"desktop-rs/app/src/{name}.rs"
    with path.open("a",encoding="utf-8") as f:
        f.write(f'\n#[cfg(test)]\n#[path = "../../../qa/desktop-060/{name}.rs"]\nmod qa060;\n')
