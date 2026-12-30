"""Package only runtime assets. Keep listing materials and private keys out."""
import json
from pathlib import Path
from zipfile import ZipFile, ZIP_DEFLATED

here = Path(__file__).resolve().parent
src = here.parent / "chrome_extension"
manifest = json.loads((src / "manifest.json").read_text(encoding="utf-8"))
manifest.pop("key", None)
target = here / ("Talking-Chrome-" + manifest["version"] + ".zip")
with ZipFile(target, "w", ZIP_DEFLATED) as z:
    z.writestr("manifest.json", json.dumps(manifest, indent=2))
    for name in ["worker.js", "popup.html", "popup.js", *manifest["icons"].values(),
                 "_locales/ru/messages.json", "_locales/en/messages.json"]:
        z.write(src / name, name)
with ZipFile(target) as z:
    assert z.testzip() is None and "manifest.json" in z.namelist()
with ZipFile(here / "Talking-Store-Kit.zip", "w", ZIP_DEFLATED) as kit:
    for name in ["LISTING.md", "PRIVACY.md", "README.md", "access-en.png",
                 "access-ru.png", "promo.png", target.name]:
        kit.write(here / name, name)
print(target)
