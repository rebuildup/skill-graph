#!/usr/bin/env python3
"""Compare user-facing docs/version fields inside exact freeze artifacts."""
from __future__ import annotations

import json
import os
import re
import sys
import tarfile
from pathlib import Path


def fail(message: str) -> None:
    raise SystemExit(f"packaged-docs: {message}")


def unique_artifact(name: str, roots: list[Path], index: dict[str, list[Path]]) -> Path:
    hits = index.get(name, [])
    if len(hits) != 1:
        fail(f"{name}: expected one exact artifact, found {len(hits)} under {roots}")
    return hits[0]


def member_bytes(archive: tarfile.TarFile, name: str) -> bytes:
    try:
        member = archive.extractfile(name)
    except KeyError:
        member = None
    if member is None:
        fail(f"archive missing {name}")
    return member.read()


def main() -> None:
    if len(sys.argv) < 3:
        fail("usage: verify/packaged-docs.py MANIFEST ARTIFACT_DIR [ARTIFACT_DIR ...]")
    manifest_path = Path(sys.argv[1])
    roots = [Path(p) for p in sys.argv[2:]]
    repo = Path(__file__).resolve().parents[2]
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    artifacts = manifest.get("artifacts")
    if not isinstance(artifacts, dict):
        fail("manifest has no artifacts map")
    index: dict[str, list[Path]] = {}
    for root in roots:
        if not root.is_dir():
            fail(f"artifact directory not found: {root}")
        for base, _dirs, files in os.walk(root):
            for filename in files:
                index.setdefault(filename, []).append(Path(base) / filename)

    version_match = re.search(r'^version\s*=\s*"([^"]+)"', (repo / "Cargo.toml").read_text(encoding="utf-8"), re.M)
    if version_match is None:
        fail("Cargo.toml version missing")
    version = version_match.group(1)
    # The candidate's version is read from the source, not pinned: a
    # release candidate carries the version it is cut for.

    expected_packages: dict[str, tuple[str, Path]] = {}
    for target in ("linux-x64", "linux-arm64", "darwin-x64", "darwin-arm64"):
        expected_packages[f"npm:{target}"] = (
            f"@rebuildup/skill-graph-{target}",
            repo / "npm" / f"skill-graph-{target}" / "README.md",
        )
    expected_packages["npm-meta"] = (
        "@rebuildup/skill-graph", repo / "npm/skill-graph/README.md"
    )
    expected_packages["npm-opencode"] = (
        "@rebuildup/skill-graph-opencode", repo / "npm/skill-graph-opencode/README.md"
    )

    checked = 0
    for channel, (package_name, readme_path) in expected_packages.items():
        if channel.startswith("npm:"):
            target = channel.split(":", 1)[1]
            names = [name for name, meta in artifacts.items() if meta.get("channel") == "npm" and meta.get("target") == target]
        else:
            names = [name for name, meta in artifacts.items() if meta.get("channel") == channel]
        if len(names) != 1:
            fail(f"{channel}: expected one manifest artifact, found {names}")
        path = unique_artifact(names[0], roots, index)
        try:
            with tarfile.open(path, "r:gz") as archive:
                pkg = json.loads(member_bytes(archive, "package/package.json"))
                if pkg.get("name") != package_name:
                    fail(f"{path.name}: package name {pkg.get('name')!r} != {package_name!r}")
                if pkg.get("version") != version:
                    fail(f"{path.name}: package version {pkg.get('version')!r} != {version}")
                packed_readme = member_bytes(archive, "package/README.md")
                source_readme = readme_path.read_bytes()
                if packed_readme != source_readme:
                    fail(f"{path.name}: README.md differs from {readme_path.relative_to(repo)}")
                names_in_archive = set(archive.getnames())
                if any(name.startswith("package/docs/") for name in names_in_archive):
                    fail(f"{path.name}: detailed repository docs were unexpectedly repackaged")
                if channel == "npm-meta":
                    deps = pkg.get("optionalDependencies", {})
                    expected = {f"@rebuildup/skill-graph-{target}": version for target in ("linux-x64", "linux-arm64", "darwin-x64", "darwin-arm64")}
                    if deps != expected:
                        fail(f"{path.name}: optional platform versions {deps!r} != {expected!r}")
                if channel == "npm-opencode" and pkg.get("dependencies", {}).get("@rebuildup/skill-graph") != version:
                    fail(f"{path.name}: OpenCode CLI dependency is not pinned to {version}")
        except (tarfile.TarError, OSError, json.JSONDecodeError) as exc:
            fail(f"cannot read {path.name}: {exc}")
        print(f"PASS {package_name}@{version}: exact README.md")
        checked += 1

    crate_names = [name for name, meta in artifacts.items() if meta.get("channel") == "crates"]
    if len(crate_names) != 1:
        fail(f"expected one crate in manifest, found {crate_names}")
    crate = unique_artifact(crate_names[0], roots, index)
    crate_root = f"skill-graph-{version}/"
    with tarfile.open(crate, "r:gz") as archive:
        cargo_toml = member_bytes(archive, crate_root + "Cargo.toml").decode("utf-8")
        if not re.search(r'^version\s*=\s*"' + re.escape(version) + r'"', cargo_toml, re.M):
            fail(f"{crate.name}: Cargo.toml does not declare {version}")
        for readme in ("README.md", "README.ja.md"):
            if member_bytes(archive, crate_root + readme) != (repo / readme).read_bytes():
                fail(f"{crate.name}: {readme} differs from repository source")
        # README illustration assets must be present and byte-identical in the crate.
        images = sorted((repo / "assets/explain").rglob("*.svg"))
        if not images:
            fail("README explanatory SVGs missing")
        for image in [*images, repo / "assets/herdr/current.webp", repo / "assets/herdr/excerpt.webp"]:
            relative = image.relative_to(repo).as_posix()
            if member_bytes(archive, crate_root + relative) != image.read_bytes():
                fail(f"{crate.name}: {relative} differs from repository source")
        if any(name.startswith(crate_root + "docs/") for name in archive.getnames()):
            fail(f"{crate.name}: detailed repository docs were unexpectedly packaged")
    print(f"PASS crates.io skill-graph@{version}: exact English/Japanese README and version")
    print(f"packaged-docs: verified {checked} npm archives and one crate against freeze-manifest")


if __name__ == "__main__":
    main()
