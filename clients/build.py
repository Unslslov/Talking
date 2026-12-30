"""Run with the target platform's Python 3.12 and requirements installed."""
import os
import plistlib
import subprocess
import sys
import tarfile
from pathlib import Path

here = Path(__file__).resolve().parent
os.chdir(here)
mac = sys.platform == "darwin"
if not mac and not sys.platform.startswith("linux"):
    raise SystemExit("Build on macOS or Linux")
out = Path(os.environ.get("TALKING_BUILD_DIR", here / "dist")).resolve()
out.mkdir(parents=True, exist_ok=True)
args = [sys.executable, "-m", "PyInstaller", "--noconfirm", "--windowed",
        "--name", "Talking", "--distpath", str(out), "--specpath", str(out),
        "--workpath", str(out / "build")]
if mac:
    args.extend(["--osx-bundle-identifier", "local.talking.preview"])
subprocess.run(args + [str(here / "main.py")], check=True)
if mac:
    bundle = out / "Talking.app"
    plist = bundle / "Contents" / "Info.plist"
    info = plistlib.loads(plist.read_bytes())
    info["NSMicrophoneUsageDescription"] = "Record a voice message for transcription on the server you select."
    plist.write_bytes(plistlib.dumps(info))
    subprocess.run(["codesign", "--force", "--deep", "--sign", "-", str(bundle)], check=True)
    subprocess.run([str(bundle / "Contents/MacOS/Talking"), "--self-test"], check=True, timeout=30)
    subprocess.run(["ditto", "-c", "-k", "--keepParent", str(bundle), str(out / "Talking-macOS.zip")], check=True)
else:
    subprocess.run([str(out / "Talking/Talking"), "--self-test"], check=True, timeout=30)
    with tarfile.open(out / "Talking-Linux-x86_64.tar.gz", "w:gz") as archive:
        archive.add(out / "Talking", arcname="Talking")
