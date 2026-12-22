"""Install the native release and launcher for the current Linux user."""
import os
from pathlib import Path
import shutil
import sys
import tempfile

if sys.platform != "linux":
    raise SystemExit("This launcher installer is for Linux desktops.")

root = Path(__file__).resolve().parents[1]
source = root / "target/release/rensance" if (root / "Cargo.toml").exists() else root / "rensance"
if not source.is_file():
    raise SystemExit("Build Rensance first with cargo build --release --locked.")

app_id = "org.rensance.editor"
data = Path(os.environ.get("XDG_DATA_HOME") or Path.home() / ".local/share")
binary = Path.home() / ".local/bin/rensance"
launcher = data / "applications" / f"{app_id}.desktop"


def install(path, content, mode):
    path.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=path.parent) as tmp:
        staged = Path(tmp) / path.name
        if isinstance(content, Path):
            shutil.copyfile(content, staged)
        else:
            staged.write_text(content, encoding="utf-8")
        staged.chmod(mode)
        staged.replace(path)


install(binary, source, 0o755)
for size in (16, 24, 32, 48, 64, 128, 256, 512):
    directory = data / "icons/hicolor" / f"{size}x{size}" / "apps"
    install(directory / f"{app_id}.png", root / f"assets/generated/{size}.png", 0o644)

# The Exec field is parsed by the desktop, without shell expansion.
executable = str(binary).replace("%", "%%")
for char in ('\\', '"', '$', '`'):
    executable = executable.replace(char, '\\' + char)
executable = executable.replace('\\', '\\\\')
install(launcher, f"""[Desktop Entry]
Type=Application
Name=Rensance
Comment=Draw, annotate and edit images
Exec="{executable}"
Icon={app_id}
Terminal=false
Categories=Graphics;2DGraphics;RasterGraphics;
StartupWMClass={app_id}
""", 0o644)
print(f"Installed {binary} and {launcher}")
