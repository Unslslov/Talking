"""Exercise real commands, OCR and saving inside one disposable QEMU snapshot."""
import json
from pathlib import Path
import subprocess as sp


def step(action, text=""):
    vm.stdin.write(json.dumps(dict(action=action, text=text)) + "\n")
    vm.stdin.flush()
    while line := vm.stdout.readline():
        if line.startswith("{"):
            reply = json.loads(line)
            print(action, {k: v for k, v in reply.items()
                           if k in {"processAlive", "insertedTextVisible", "resultChanged", "pasteSaved", "code"}},
                  flush=True)
            return reply
    raise RuntimeError("VM stopped")


if __name__ == "__main__":
    vm = sp.Popen(["wsl.exe", "-d", "Ubuntu", "--exec", "bash", "runner.sh", "desktop"],
                  cwd=Path(__file__).resolve().parents[2], stdin=sp.PIPE, stdout=sp.PIPE,
                  text=True, encoding="utf-8")
    try:
        assert step("terminal", "exit 7")["code"] == 7
        assert step("terminal", "printf hello")["code"] == 0
        assert step("launch", "editor")["processAlive"]
        text = "Talking verification"
        typed = step("type", text)
        saved = step("key", "ctrl+s")
        assert saved["saved"].strip() == text and saved["resultChanged"]
        assert not step("key", "ctrl+s")["resultChanged"]
        assert saved["pasteSaved"] and isinstance(typed["insertedTextVisible"], bool)
        print("Exact readback confirmed", flush=True)
    finally:
        vm.stdin.close()
        vm.wait(timeout=30)
