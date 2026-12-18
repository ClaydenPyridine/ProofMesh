"""Rollback guard for the nine-kit toolkit snapshot refresh script (#725 1A/1D)."""

from __future__ import annotations

import json
import os
import shutil
import stat
import subprocess

import pytest

from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
SCRIPT = ROOT / "scripts" / "refresh_toolkit_snapshot.sh"


def _fake_cargo(tmp_path: Path) -> Path:
    bin_dir = tmp_path / "fake-bin"
    bin_dir.mkdir()
    cargo = bin_dir / "cargo"
    cargo.write_text(
        """#!/usr/bin/env bash
set -euo pipefail
out=""
snap=""
while [[ $# -gt 0 ]]; do
  case "$1" in
    --out) out="$2"; shift 2 ;;
    --snapshot) snap="$2"; shift 2 ;;
    *) shift ;;
  esac
done
if [[ -z "$snap" || ! -f "$snap" ]]; then
  echo "fake cargo: missing snapshot" >&2
  exit 1
fi
if ! grep -q '"revision":"[0-9a-f]\\{40\\}"' "$snap"; then
  echo "fake cargo: invalid snapshot" >&2
  exit 1
fi
printf '{"ok":true}\\n' > "$out"
""",
        encoding="utf-8",
    )
    cargo.chmod(cargo.stat().st_mode | stat.S_IXUSR | stat.S_IXGRP | stat.S_IXOTH)
    return bin_dir


@pytest.mark.skipif(not SCRIPT.is_file(), reason="refresh script not present")
def test_refresh_rollback_restores_healthy_previous_and_rejects_corrupt(tmp_path):
    bash = shutil.which("bash")
    if bash is None:
        pytest.skip("bash is required for the shell refresh drill")
    fake_bin = _fake_cargo(tmp_path)
    out = tmp_path / "toolkit-catalog.json"
    previous = Path(str(out) + ".prev")
    revision = "a" * 40
    healthy = json.dumps(
        {"schema_version": 2, "revision": revision, "entries": []},
        separators=(",", ":"),
    )
    out.write_text(
        json.dumps(
            {"schema_version": 2, "revision": "b" * 40, "entries": []},
            separators=(",", ":"),
        ),
        encoding="utf-8",
    )
    previous.write_text(healthy, encoding="utf-8")
    env = os.environ.copy()
    env["PATH"] = str(fake_bin) + os.pathsep + env.get("PATH", "")

    result = subprocess.run(
        [bash, str(SCRIPT), "--rollback", str(out)],
        env=env,
        capture_output=True,
        text=True,
        timeout=60,
    )
    assert result.returncode == 0, result.stderr
    assert out.read_text(encoding="utf-8") == healthy

    # A corrupt previous snapshot must fail health validation and leave the
    # currently healthy published snapshot untouched.
    current = out.read_text(encoding="utf-8")
    previous.write_text("{broken", encoding="utf-8")
    result = subprocess.run(
        [bash, str(SCRIPT), "--rollback", str(out)],
        env=env,
        capture_output=True,
        text=True,
        timeout=60,
    )
    assert result.returncode != 0
    assert out.read_text(encoding="utf-8") == current
