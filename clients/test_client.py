import json
import threading
from http.server import BaseHTTPRequestHandler, HTTPServer
from main import Talking, endpoint, QApplication, QPixmap
from PySide6.QtTest import QTest


class Fixture(BaseHTTPRequestHandler):
    def do_POST(self):
        self.server.data = json.loads(self.rfile.read(int(self.headers['Content-Length'])))
        self.send_response(200)
        self.end_headers()
        self.wfile.write(b'{"choices":[{"message":{"content":"visible <b>text</b>"}}]}')


app = QApplication([])
w = Talking()
w.show()
server = HTTPServer(("127.0.0.1", 0), Fixture)
threading.Thread(target=server.handle_request, daemon=True).start()
w.key.setText("test-token")
w.base.setText("http://127.0.0.1:%s/v1" % server.server_port)
assert not w.key.text(), "API token followed a server change"
w.model.setText("test")
w.prompt.setPlainText("Describe")
shot = QPixmap(64, 64)
shot.fill()
w.attach(shot)
w.ask()
for _ in range(250):
    QTest.qWait(20)
    if w.pending is None:
        break
assert "visible <b>text</b>" in w.transcript.toPlainText(), w.status.text()
assert server.data["messages"][0]["content"][1]["image_url"]["url"].startswith("data:image/png;base64,")
assert w.screen is None
w.clear()
assert not w.history
for url in ["http://example.org", "https://a:b@example.org", "file:///tmp"]:
    try:
        endpoint(url, "test")
        raise AssertionError("Unsafe server accepted")
    except ValueError:
        pass
server.server_close()
w.close()
print("Qt chat, screenshot payload, clear and URL validation passed.")
