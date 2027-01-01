#!/usr/bin/env python3
"""Genera il manifest `latest.json` per tauri-plugin-updater v2 a partire dagli artefatti firmati."""

import argparse
from datetime import datetime, timezone
import json
from pathlib import Path
from urllib.parse import quote


def find_signed(release_dir: Path, predicate) -> tuple[Path, str] | None:
    for sig_path in sorted(release_dir.glob("*.sig")):
        artifact_name = sig_path.name[:-4]
        artifact = release_dir / artifact_name
        if artifact.is_file() and predicate(artifact_name.lower()):
            sig = sig_path.read_text(encoding="utf-8").strip()
            if sig:
                return artifact, sig
    return None


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--dir", required=True, help="Cartella con gli artefatti di release")
    parser.add_argument("--version", required=True, help="Tag versione (es. v1.2.0)")
    parser.add_argument("--repo", default="dddanydv/KeyPlate", help="owner/repo GitHub")
    parser.add_argument("--out", required=True, help="Percorso di output per latest.json")
    args = parser.parse_args()

    rel_dir = Path(args.dir)
    tag = args.version.strip()
    clean_ver = tag.lstrip("vV")
    base_url = f"https://github.com/{args.repo}/releases/download/{tag}"

    matchers = {
        "windows-x86_64": lambda n: "x64" in n and (n.endswith("-setup.exe") or n.endswith(".nsis.zip")),
        "windows-aarch64": lambda n: "arm64" in n and (n.endswith("-setup.exe") or n.endswith(".nsis.zip")),
        "darwin-aarch64": lambda n: n.endswith(".app.tar.gz"),
        "linux-x86_64": lambda n: n.endswith(".appimage"),
    }

    platforms: dict[str, dict[str, str]] = {}
    for plat, pred in matchers.items():
        hit = find_signed(rel_dir, pred)
        if hit:
            artifact, sig = hit
            platforms[plat] = {
                "signature": sig,
                "url": f"{base_url}/{quote(artifact.name)}",
            }

    manifest = {
        "version": clean_ver,
        "notes": f"KeyPlate {tag} signed release",
        "pub_date": datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
        "platforms": platforms,
    }
    Path(args.out).write_text(json.dumps(manifest, indent=2) + "\n", encoding="utf-8")
    print(f"[updater-manifest] Scritto {args.out} ({len(platforms)} piattaforme: {', '.join(platforms.keys())})")


if __name__ == "__main__":
    main()