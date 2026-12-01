#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
# Additional permission for Microsoft CRT: see LICENSE-EXCEPTION.md.
# Copyright (C) 2026 bratietokone
# Original project: https://github.com/bratietokone/JPatch2
"""Fail-closed license inventory and corresponding-source package for a release."""
import hashlib
import json
from pathlib import Path
import re
import subprocess
import tempfile
import tomllib
import zipfile

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "dist"
ALLOWED = {
    "0BSD", "Apache-2.0", "Apache-2.0 WITH LLVM-exception",
    "BSD-2-Clause", "BSD-3-Clause", "BSL-1.0", "CC0-1.0",
    "ISC", "MIT", "MIT-0", "Unicode-3.0", "Unicode-DFS-2016",
    "Unlicense", "Zlib",
}
NOTICE = re.compile(r"^(licen[cs]e|copying|copyright|notice|unlicense|authors)(?:[._-]|$)", re.I)


def accepted(expression):
    """Return one allowed SPDX alternative or None; unknown syntax fails closed."""
    expression = expression.replace("/", " OR ")  # legacy Cargo dual-license syntax
    tokens = re.findall(r"[A-Za-z0-9.+-]+|[()]", expression)
    if "".join(tokens) != re.sub(r"\s+", "", expression):
        raise ValueError(f"Unknown SPDX syntax: {expression}")
    pos = 0

    def take(value=None):
        nonlocal pos
        if pos >= len(tokens) or (value is not None and tokens[pos] != value):
            raise ValueError(f"Invalid SPDX expression: {expression}")
        result = tokens[pos]
        pos += 1
        return result

    def atom():
        if pos < len(tokens) and tokens[pos] == "(":
            take("(")
            value = disjunction()
            take(")")
            return value
        name = take()
        if name in {"AND", "OR", "WITH", "(", ")"}:
            raise ValueError(f"Invalid SPDX atom: {name}")
        if pos < len(tokens) and tokens[pos] == "WITH":
            take("WITH")
            name += " WITH " + take()
        return [name] if name in ALLOWED else None

    def conjunction():
        value = atom()
        while pos < len(tokens) and tokens[pos] == "AND":
            take("AND")
            right = atom()
            value = value + right if value is not None and right is not None else None
        return value

    def disjunction():
        value = conjunction()
        while pos < len(tokens) and tokens[pos] == "OR":
            take("OR")
            right = conjunction()
            if value is None:
                value = right
        return value

    selected = disjunction()
    if pos != len(tokens):
        raise ValueError(f"Unparsed SPDX expression: {expression}")
    return selected


def self_test():
    assert accepted("(MIT OR Apache-2.0) AND Unicode-3.0") == ["MIT", "Unicode-3.0"]
    assert accepted("GPL-2.0-only OR MIT") == ["MIT"]
    assert accepted("MIT AND GPL-2.0-only") is None
    assert accepted("MIT/Apache-2.0") == ["MIT"]
    assert accepted("Apache-2.0 WITH LLVM-exception") is not None
    assert accepted("LicenseRef-Unknown") is None


def main():
    self_test()
    OUT.mkdir(exist_ok=True)
    commit = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip()
    subprocess.run(["git", "diff", "--quiet", "HEAD", "--"], cwd=ROOT, check=True)
    with tempfile.TemporaryDirectory(prefix="jp2-source-") as work:
        work = Path(work)
        source = work / "JPatch2"
        source.mkdir()
        tracked = work / "tracked.zip"
        subprocess.run(["git", "archive", "--format=zip", "-o", str(tracked), commit], cwd=ROOT, check=True)
        with zipfile.ZipFile(tracked) as archive:
            archive.extractall(source)
        # Do not silently include legacy Jupiter artwork or a compiled executable.
        for path in ("site/download/JPatch2.exe", "site/assets/single.webp", "site/assets/bulk.webp"):
            if (source / path).exists():
                raise RuntimeError(f"Legacy asset must be removed from release tree: {path}")
        lock = tomllib.loads((source / "Cargo.lock").read_text(encoding="utf-8"))
        expected = {}
        for package in lock["package"]:
            if "source" not in package:
                if package["name"] != "jpatch2":
                    raise RuntimeError(f"Unaudited local dependency: {package}")
                continue
            if package["source"] != "registry+https://github.com/rust-lang/crates.io-index":
                raise RuntimeError(f"Unaudited source: {package['source']}")
            expected[(package["name"], package["version"])] = package["checksum"]

        subprocess.run(["cargo", "+stable", "vendor", "--locked", "--versioned-dirs", "vendor"],
                       cwd=source, check=True)
        with (source / ".cargo/config.toml").open("a", encoding="utf-8") as config:
            config.write('\n[source.crates-io]\nreplace-with = "vendored-sources"\n'
                         '\n[source.vendored-sources]\ndirectory = "vendor"\n')
        seen = set()
        report = [
            "JPatch2 third-party license notices",
            f"Source commit: {commit}",
            "All registry packages locked by Cargo.lock, including non-Windows and build dependencies.",
            "Original package license and attribution files are preserved below and in vendor/.",
            "The SPDX selection is a conservative automated policy, not a legal opinion.",
            "",
        ]
        for crate in sorted((source / "vendor").iterdir()):
            if not crate.is_dir():
                continue
            pkg = tomllib.loads((crate / "Cargo.toml").read_text(encoding="utf-8"))["package"]
            key = (pkg["name"], pkg["version"])
            checksum = json.loads((crate / ".cargo-checksum.json").read_text(encoding="utf-8"))
            if key not in expected or key in seen or checksum["package"] != expected[key]:
                raise RuntimeError(f"Unexpected or mismatched vendored package: {key}")
            seen.add(key)
            expression = pkg.get("license")
            selection = accepted(expression) if expression else None
            if not selection:
                raise RuntimeError(f"Unapproved license: {key}: {expression!r}")
            notices = {p for p in crate.rglob("*") if p.is_file() and NOTICE.match(p.name)}
            if pkg.get("license-file"):
                p = (crate / pkg["license-file"]).resolve()
                if not p.is_relative_to(crate.resolve()) or not p.is_file():
                    raise RuntimeError(f"Missing package license file: {key}")
                notices.add(p)
            # The two winapi GNU import-library crates v0.4.0 predate inclusion
            # of standalone license files in the registry archive. Upstream
            # winapi-rs tag 0.3.9 contains manifests for precisely these two
            # versions and byte-identical license files in i686/ and x86_64/.
            # Preserve the reviewed upstream files outside vendor/ so Cargo
            # checksums stay valid. Do not waive this check for other versions.
            upstream = []
            if not notices and key in {
                ("winapi-i686-pc-windows-gnu", "0.4.0"),
                ("winapi-x86_64-pc-windows-gnu", "0.4.0"),
            } and expression == "MIT/Apache-2.0":
                upstream_dir = source / "licenses/winapi-gnu-0.4.0"
                upstream = [upstream_dir / "LICENSE-MIT", upstream_dir / "LICENSE-APACHE"]
                if not all(p.is_file() for p in upstream):
                    raise RuntimeError(f"Missing reviewed upstream winapi licenses: {key}")
            if not notices and not upstream:
                raise RuntimeError(f"No original license/notice file found: {key}")
            heading = f"{key[0]} {key[1]} | {expression} | accepted: {' AND '.join(selection)}"
            print(heading, flush=True)
            report.extend(["=" * 72, heading, f"https://crates.io/crates/{key[0]}/{key[1]}", ""])
            for p in sorted(notices):
                report.extend([f"--- {p.relative_to(crate).as_posix()} ---",
                               p.read_text(encoding="utf-8", errors="replace"), ""])
            if upstream:
                architecture = "i686" if key[0].startswith("winapi-i686") else "x86_64"
                report.append(f"Reviewed upstream license source: https://github.com/retep998/winapi-rs/tree/0.3.9/{architecture}")
                for p in upstream:
                    report.extend([f"--- {p.relative_to(source).as_posix()} ---",
                                   p.read_text(encoding="utf-8"), ""])
        if seen != set(expected):
            raise RuntimeError(f"Missing locked packages: {sorted(set(expected) - seen)}")

        report.extend(["=" * 72, "Rust 1.76.0 toolchain notices",
                       "https://github.com/rust-lang/rust/tree/1.76.0", ""])
        for name in ("LICENSE-MIT", "LICENSE-APACHE", "COPYRIGHT"):
            p = source / "licenses/rust-1.76.0" / name
            report.extend([f"--- {name} ---", p.read_text(encoding="utf-8"), ""])
        report.extend(["=" * 72, "Microsoft CRT (not a Cargo registry dependency)",
                       "Microsoft retains its rights in the CRT, VCRuntime and UCRT.",
                       "The JPatch2 additional permission is in LICENSE-EXCEPTION.md.",
                       "Redistribution remains subject to applicable Microsoft terms.",
                       "https://visualstudio.microsoft.com/license-terms/",
                       "https://learn.microsoft.com/en-us/cpp/c-runtime-library/crt-library-features",
                       "https://learn.microsoft.com/en-us/visualstudio/releases/2022/redistribution",
                       "https://learn.microsoft.com/en-us/visualstudio/releases/2026/redistribution", ""])
        report.append(f"Audited registry packages: {len(seen)}")
        print(f"License audit passed: {len(seen)} locked registry packages", flush=True)
        report_text = "\n".join(report) + "\n"
        (source / "THIRD_PARTY_LICENSES.txt").write_text(report_text, encoding="utf-8")
        (OUT / "THIRD_PARTY_LICENSES.txt").write_text(report_text, encoding="utf-8")
        (source / "SOURCE-COMMIT.txt").write_text(commit + "\n", encoding="ascii")

        # Verify the archive can build from its vendored sources with the actual release compiler.
        subprocess.run(["cargo", "+1.76.0", "build", "--release", "--locked", "--offline",
                        "--target", "x86_64-pc-windows-msvc", "--target-dir", str(work / "verify")],
                       cwd=source, check=True)
        archive_path = OUT / "JPatch2-source.zip"
        # Some registry archives preserve Unix-epoch mtimes; ZIP dates start in 1980.
        with zipfile.ZipFile(archive_path, "w", zipfile.ZIP_DEFLATED, compresslevel=6, strict_timestamps=False) as archive:
            for p in sorted(source.rglob("*")):
                if p.is_file():
                    archive.write(p, Path("JPatch2") / p.relative_to(source))
        digest = hashlib.file_digest(archive_path.open("rb"), "sha256").hexdigest()
        (OUT / "SOURCE_SHA256.txt").write_text(f"{digest}  JPatch2-source.zip\n", encoding="ascii")
        print(f"Corresponding source archive verified: {archive_path.name} SHA256={digest}", flush=True)


if __name__ == "__main__":
    main()
