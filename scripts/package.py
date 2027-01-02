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
import zipfile

ROOT = Path(__file__).resolve().parents[1]
CORE = ROOT.parent / "helmr-core"
MACOS_MIN_VERSION = "13.0"
MACOS_BUNDLE_ID = "com.numscope.helmr"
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


def build_windows_desktop(flags, resources):
    # Velopack shortcuts use icon 0 of the main executable, even with vpk --icon.
    rc = shutil.which("rc.exe")
    if not rc:
        sdk = Path(os.environ["ProgramFiles(x86)"]) / "Windows Kits/10/bin"
        rc = max(sdk.glob("10.*/x64/rc.exe"), default=None)
    if not rc:
        sys.exit("Windows SDK resource compiler (rc.exe) not found")
    with tempfile.TemporaryDirectory() as tmp:
        work = Path(tmp)
        shutil.copy2(resources / "Helmr.ico", work)
        (work / "Helmr.rc").write_text('1 ICON "Helmr.ico"\n', encoding="ascii")
        subprocess.run([rc, "/nologo", "/fo", "Helmr.res", "Helmr.rc"], cwd=work, check=True)
        subprocess.run([
            "cargo", "rustc", *flags, "--bin", "helmr-desktop", "--",
            "-C", f"link-arg={work / 'Helmr.res'}",
        ], cwd=ROOT, check=True)


def verify_macos_app(app, out):
    subprocess.run(["codesign", "--verify", "--strict", "--deep", app], check=True)
    binaries = app / "Contents/MacOS"
    for path, identifier in [(app, MACOS_BUNDLE_ID),
                             (binaries / "helmr", MACOS_BUNDLE_ID + ".helmr"),
                             (binaries / "helmr-core", MACOS_BUNDLE_ID + ".helmr-core")]:
        rule = f'identifier "{identifier}"'
        subprocess.run(["codesign", "--verify", "--strict", f"-R={rule}", path], check=True)
    # Check that the in-app update preserves the signed app, including its metadata.
    with zipfile.ZipFile(next(out.glob("*-full.nupkg"))) as update:
        for file in app.rglob("*"):
            if file.is_symlink() or not file.is_file():
                continue
            name = file.relative_to(app).as_posix()
            if update.read(f"lib/app/{name}") != file.read_bytes():
                sys.exit(f"macOS update differs from packaged app at {name}")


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
    flags = ["--release", "--locked", "--target", target]
    subprocess.run(["cargo", "build", *flags], cwd=CORE, check=True)
    if sys.platform == "win32":
        build_windows_desktop(flags, resources)
    else:
        subprocess.run(["cargo", "build", *flags], cwd=ROOT, check=True)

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
                "CFBundleIdentifier": MACOS_BUNDLE_ID, "CFBundlePackageType": "APPL",
                "CFBundleIconFile": "Helmr.icns", "CFBundleShortVersionString": release,
                "CFBundleVersion": release, "NSHighResolutionCapable": True,
                "LSMinimumSystemVersion": MACOS_MIN_VERSION, "NSPrincipalClass": "NSApplication",
            }))
        for root, name in [(ROOT, "helmr-desktop"), (CORE, "helmr"), (CORE, "helmr-core")]:
            shutil.copy2(root / "target" / target / "release" / (name + suffix), binaries)
        shutil.copytree(resources / "cores", data / "cores")
        for triple in ("aarch64-apple-darwin", "x86_64-apple-darwin",
                       "aarch64-unknown-linux-musl", "x86_64-unknown-linux-musl"):
            if not (data / "cores" / triple / "helmr-core").is_file():
                sys.exit(f"Missing SSH payload for {triple}")
        shutil.copy2(ROOT / "assets/agents/NOTICE.txt", data / "Agent-Icons-NOTICE.txt")
        shutil.copy2(ROOT / "assets/Link-Icons-NOTICE.txt", data)
        shutil.copy2(ROOT / "assets/OFL-STIXTwoMath.txt", data)
        shutil.copy2(ROOT / "LICENSE", data / "LICENSE.txt")
        icon = {"darwin": "Helmr.icns", "linux": "Helmr.png", "win32": "Helmr.ico"}[sys.platform]
        cmd = [
            "vpk", "pack", "--packId", "Helmr", "--packTitle", "Helmr", "--packAuthors", "NumScope",
            "--packVersion", release, "--channel", channel, "--runtime", channel,
            "--mainExe", "helmr-desktop" + suffix, "--packDir", str(stage), "--outputDir", str(out),
            "--icon", str(resources / icon), "--delta", "None",
        ]
        env = os.environ.copy()
        if sys.platform == "darwin":
            identity = env.get("HELMR_MACOS_SIGN_IDENTITY") or "-"
            subprocess.run(["sh", ROOT / "scripts/macos/sign-helpers.sh", stage], check=True)
            # Velopack adds UpdateMac, then signs it and the outer bundle.
            cmd += ["--bundleId", MACOS_BUNDLE_ID, f"--signAppIdentity={identity}", "--signDisableDeep"]
            # Velopack 1.2.161 has no option for pkgbuild's payload compression.
            env["PATH"] = str(ROOT / "scripts/macos") + os.pathsep + env["PATH"]
            env["HELMR_MIN_MACOS"] = MACOS_MIN_VERSION
        elif sys.platform == "linux":
            tool = shutil.which("mksquashfs")
            if not tool:
                sys.exit("Install squashfs-tools to package the AppImage")
            env["HELMR_MKSQUASHFS"] = tool
            env["PATH"] = str(ROOT / "scripts/linux") + os.pathsep + env["PATH"]
        subprocess.run(cmd, check=True, env=env)
        check = Path(tmp) / "check"
        if sys.platform == "darwin":
            subprocess.run(["ditto", "-x", "-k", next(out.glob("*Portable.zip")), check], check=True)
            verify_macos_app(check / "Helmr.app", out)
            installer = Path(tmp) / "installer"
            subprocess.run(["pkgutil", "--expand-full", next(out.glob("*Setup.pkg")), installer], check=True)
            payload = next(installer.glob("*.pkg/Payload/Helmr.app"))
            subprocess.run(["diff", "-qr", check / "Helmr.app", payload], check=True)
            packaged = check / "Helmr.app/Contents/MacOS"
        elif sys.platform == "win32":
            import ctypes

            shutil.unpack_archive(next(out.glob("*Portable.zip")), check)
            packaged = check / "current"
            desktop = str(packaged / "helmr-desktop.exe")
            icon_handle = ctypes.c_void_p()
            if ctypes.windll.shell32.ExtractIconExW(desktop, 0, ctypes.byref(icon_handle), None, 1) != 1:
                sys.exit("Cannot extract the shortcut icon from helmr-desktop.exe")
            ctypes.windll.user32.DestroyIcon(icon_handle)
        else:
            check.mkdir()
            subprocess.run([next(out.glob("*.AppImage")), "--appimage-extract"],
                           cwd=check, stdout=subprocess.DEVNULL, check=True)
            packaged = check / "squashfs-root/usr/bin"
        if sys.platform != "darwin" or channel.endswith("arm64") == (platform.machine() == "arm64"):
            subprocess.run([sys.executable, CORE / "scripts/smoke.py", packaged], check=True)
            # Bind the actual bundled Core to the signed desktop feed.
            info = json.loads(subprocess.check_output([packaged / ("helmr-core" + suffix), "--release-info"]))
            manifest = out / f"releases.{channel}.json"
            feed = json.loads(manifest.read_bytes())
            feed["Core"] = {"version": info["version"], "protocol": info["protocol"]}
            manifest.write_text(json.dumps(feed, separators=(",", ":")), encoding="utf8")
    if not (out / f"releases.{channel}.json").is_file():
        sys.exit("No update manifest produced")


if __name__ == "__main__":
    main()
