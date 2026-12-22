"""Build a portable archive for the host desktop using Python 3.11+ and Cargo."""
import hashlib
from pathlib import Path
import platform
import plistlib
import shutil
import subprocess
import tempfile
import tomllib
import zipfile

root = Path(__file__).resolve().parents[1]
version = tomllib.loads((root / "Cargo.toml").read_text())["package"]["version"]
system = platform.system()
if system not in ("Linux", "Windows", "Darwin"):
    raise SystemExit(f"Unsupported desktop: {system}")
target = root / "target"
dest = target / "packages"
dest.mkdir(parents=True, exist_ok=True)
subprocess.run(["cargo", "build", "--release", "--locked", "--target-dir", target],
               cwd=root, check=True)
binary = target / "release" / ("rensance.exe" if system == "Windows" else "rensance")
name = f"Rensance-{version}-{'macOS' if system == 'Darwin' else system}-{platform.machine()}"
with tempfile.TemporaryDirectory(dir=target) as staging:
    folder = Path(staging) / name
    folder.mkdir()
    for item in ("LICENSE", "README.md", "ARCHITECTURE.md", "ROADMAP.md"):
        shutil.copy2(root / item, folder)
    shutil.copytree(root / "docs", folder / "docs")
    if system == "Darwin":
        contents = folder / "Rensance.app" / "Contents"
        (contents / "MacOS").mkdir(parents=True)
        (contents / "Resources").mkdir()
        shutil.copy2(root / "assets/generated/Rensance.icns", contents / "Resources")
        shutil.copy2(binary, contents / "MacOS" / "Rensance")
        (contents / "Info.plist").write_bytes(plistlib.dumps({
            "CFBundleIconFile": "Rensance.icns",
            "CFBundleExecutable": "Rensance",
            "CFBundleName": "Rensance",
            "CFBundleIdentifier": "org.rensance.editor",
            "CFBundlePackageType": "APPL",
            "CFBundleShortVersionString": version,
            "CFBundleVersion": version,
            "NSHighResolutionCapable": True,
        }))
        subprocess.run(["codesign", "--force", "--sign", "-", contents.parent], check=True)
    else:
        shutil.copy2(binary, folder)
        if system == "Linux":
            (folder / "scripts").mkdir()
            shutil.copy2(root / "scripts/install-linux.py", folder / "scripts")
            icons = folder / "assets/generated"
            icons.mkdir(parents=True)
            for icon in (root / "assets/generated").glob("*.png"):
                shutil.copy2(icon, icons)
    archive = Path(shutil.make_archive(str(dest / name), "gztar" if system == "Linux" else "zip",
                                       root_dir=staging, base_dir=name))
    if archive.suffix == ".zip":
        with zipfile.ZipFile(archive) as package:
            if package.testzip() is not None:
                raise SystemExit("Archive verification failed")
with archive.open("rb") as stream:
    digest = hashlib.file_digest(stream, "sha256").hexdigest()
Path(str(archive) + ".sha256").write_text(f"{digest}  {archive.name}\n", encoding="ascii")
print(archive)
