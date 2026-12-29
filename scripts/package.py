"""Stage one native desktop + core + CLI and the four SSH payloads for Velopack."""
import argparse
import json
import os
from pathlib import Path
import platform
import plistlib
import shutil
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]
CORE = ROOT.parent / "helmr-core"
TARGETS = {
    "osx-arm64": "aarch64-apple-darwin",
    "osx-x64": "x86_64-apple-darwin",
    "linux-x64": "x86_64-unknown-linux-gnu",
    "win-x64": "x86_64-pc-windows-msvc",
}


def version(root, name):
    result = subprocess.check_output(
        ["cargo", "metadata", "--locked", "--format-version", "1", "--no-deps"], cwd=root
    )
    return next(p["version"] for p in json.loads(result)["packages"] if p["name"] == name)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("channel", choices=TARGETS)
    parser.add_argument("--resources", type=Path, default=ROOT / "target/distribution")
    args = parser.parse_args()
    channel, resources = args.channel, args.resources.resolve()
    target = TARGETS[channel]
    if not channel.startswith({"darwin": "osx", "linux": "linux", "win32": "win"}[sys.platform]):
        sys.exit("Use a native runner for each OS")
    release = version(ROOT, "helmr")
    if version(CORE, "helmr-daemon") != version(CORE, "helmr-cli"):
        sys.exit("Core and its CLI must match")
    if os.environ.get("GITHUB_REF_TYPE") == "tag" and os.environ["GITHUB_REF_NAME"] != f"v{release}":
        sys.exit("Release tag must match the Cargo version")
    for root in (CORE, ROOT):
        subprocess.run(["cargo", "build", "--release", "--locked", "--target", target], cwd=root, check=True)

    out = ROOT / "target/packages" / channel
    out.mkdir(parents=True, exist_ok=True)
    if any(out.iterdir()):
        sys.exit(f"Use an empty output directory: {out}")
    suffix = ".exe" if sys.platform == "win32" else ""
    with tempfile.TemporaryDirectory(dir=ROOT / "target") as tmp:
        stage = Path(tmp)
        binaries = data = stage
        if sys.platform == "darwin":
            stage = stage / "Helmr.app"
            binaries = stage / "Contents/MacOS"
            data = stage / "Contents/Resources"
            binaries.mkdir(parents=True)
            data.mkdir()
            shutil.copy2(resources / "Helmr.icns", data)
            (stage / "Contents/Info.plist").write_bytes(plistlib.dumps({
                "CFBundleExecutable": "helmr-desktop", "CFBundleName": "Helmr",
                "CFBundleIdentifier": "com.numscope.helmr", "CFBundlePackageType": "APPL",
                "CFBundleIconFile": "Helmr.icns", "CFBundleShortVersionString": release,
                "CFBundleVersion": release, "NSHighResolutionCapable": True,
                "LSMinimumSystemVersion": "13.0", "NSPrincipalClass": "NSApplication",
            }))
        for root, name in [(ROOT, "helmr-desktop"), (CORE, "helmr"), (CORE, "helmr-core")]:
            shutil.copy2(root / "target" / target / "release" / (name + suffix), binaries)
        shutil.copytree(resources / "cores", data / "cores")
        for triple in ("aarch64-apple-darwin", "x86_64-apple-darwin",
                       "aarch64-unknown-linux-musl", "x86_64-unknown-linux-musl"):
            if not (data / "cores" / triple / "helmr-core").is_file():
                sys.exit(f"Missing SSH payload for {triple}")
        shutil.copy2(ROOT / "assets/agents/NOTICE.txt", data / "Agent-Icons-NOTICE.txt")
        shutil.copy2(ROOT / "assets/OFL-STIXTwoMath.txt", data)
        shutil.copy2(ROOT / "LICENSE", data / "LICENSE.txt")
        icon = {"darwin": "Helmr.icns", "linux": "Helmr.png", "win32": "Helmr.ico"}[sys.platform]
        cmd = [
            "vpk", "pack", "--packId", "Helmr", "--packTitle", "Helmr", "--packAuthors", "NumScope",
            "--packVersion", release, "--channel", channel, "--runtime", channel,
            "--mainExe", "helmr-desktop" + suffix, "--packDir", str(stage), "--outputDir", str(out),
            "--icon", str(resources / icon), "--delta", "None",
        ]
        if sys.platform == "darwin":
            cmd += ["--bundleId", "com.numscope.helmr", "--signAppIdentity=-"]
        subprocess.run(cmd, check=True)
        check = Path(tmp) / "check"
        if sys.platform == "darwin":
            subprocess.run(["ditto", "-x", "-k", next(out.glob("*Portable.zip")), check], check=True)
            subprocess.run(["codesign", "--verify", "--strict", "--deep", check / "Helmr.app"], check=True)
            packaged = check / "Helmr.app/Contents/MacOS"
        elif sys.platform == "win32":
            shutil.unpack_archive(next(out.glob("*Portable.zip")), check)
            packaged = check / "current"
        else:
            check.mkdir()
            subprocess.run([next(out.glob("*.AppImage")), "--appimage-extract"],
                           cwd=check, stdout=subprocess.DEVNULL, check=True)
            packaged = check / "squashfs-root/usr/bin"
        if sys.platform != "darwin" or channel.endswith("arm64") == (platform.machine() == "arm64"):
            subprocess.run([sys.executable, CORE / "scripts/smoke.py", packaged], check=True)
    if not (out / f"releases.{channel}.json").is_file():
        sys.exit("No update manifest produced")


if __name__ == "__main__":
    main()
