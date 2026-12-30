"""Talking desktop preview for Linux and macOS. No browser or Windows runtime."""
import base64
import html
import io
import json
import os
import sys
import wave
from pathlib import Path

from PySide6.QtCore import (QBuffer, QByteArray, QIODevice, QMicrophonePermission,
                            QProcess, QTemporaryDir, QTimer, Qt, QUrl)
from PySide6.QtGui import QGuiApplication, QPixmap
from PySide6.QtNetwork import QNetworkAccessManager, QNetworkRequest, QNetworkReply
from PySide6.QtWidgets import (QApplication, QCheckBox, QFileDialog, QFormLayout,
    QHBoxLayout, QLabel, QLineEdit, QMainWindow, QPushButton, QTextEdit,
    QVBoxLayout, QWidget)


def endpoint(base, method):
    url = QUrl(base.strip().rstrip("/") + "/" + method)
    local = url.host() in ("localhost", "127.0.0.1", "::1")
    if (not url.isValid() or not url.host() or url.userInfo() or url.hasQuery()
            or url.hasFragment() or (url.scheme() != "https" and not (local and url.scheme() == "http"))):
        raise ValueError("Нужен адрес HTTPS или локальный HTTP-сервер.")
    return url


def button(text, fn):
    b = QPushButton(text)
    b.clicked.connect(fn)
    return b


class Talking(QMainWindow):
    def __init__(self):
        super().__init__()
        self.setWindowTitle("Talking · Preview")
        self.resize(820, 700)
        self.network = QNetworkAccessManager(self)
        self.history = []
        self.pending = self.recording = self.screen = self.speaker = None
        self.temp = QTemporaryDir()
        self.process = QProcess(self)
        self.process.finished.connect(self.captured)
        self.process.errorOccurred.connect(lambda _: self.show())
        root = QWidget()
        self.setCentralWidget(root)
        layout = QVBoxLayout(root)
        layout.setContentsMargins(26, 22, 26, 22)
        title = QLabel("Talking   /   " + ("macOS" if sys.platform == "darwin" else "Linux"))
        title.setStyleSheet("font-size:23px;font-weight:600")
        layout.addWidget(title)
        fields = QFormLayout()
        self.base = QLineEdit(os.getenv("TALKING_API_BASE", "http://127.0.0.1:11434/v1"))
        self.model = QLineEdit(os.getenv("TALKING_MODEL", ""))
        self.model.setPlaceholderText("Имя модели с поддержкой Chat Completions")
        self.key = QLineEdit(os.getenv("TALKING_API_KEY", ""))
        self.key.setEchoMode(QLineEdit.Password)
        self.key.setPlaceholderText("Для локального сервера можно оставить пустым")
        fields.addRow("Сервер", self.base)
        fields.addRow("Модель", self.model)
        fields.addRow("Ключ", self.key)
        layout.addLayout(fields)
        self.transcript = QTextEdit()
        self.transcript.setReadOnly(True)
        self.transcript.setPlaceholderText("Задай вопрос или прикрепи снимок. Перед отправкой проверь, что на нём нет личных данных.")
        layout.addWidget(self.transcript, 1)
        self.preview = QLabel()
        self.preview.hide()
        layout.addWidget(self.preview)
        self.prompt = QTextEdit()
        self.prompt.setMaximumHeight(96)
        self.prompt.setPlaceholderText("Вопрос для Talking")
        layout.addWidget(self.prompt)
        row = QHBoxLayout()
        self.record = button("Записать", self.microphone)
        self.send = button("Отправить", self.ask)
        self.discard = button("Убрать кадр", self.clear_frame)
        self.discard.setDisabled(True)
        self.sound = QCheckBox("Озвучить")
        self.buttons = [button("Снимок", self.capture), self.discard, self.record, self.sound,
                        button("Очистить", self.clear), button("Стоп", self.stop), self.send]
        for b in self.buttons:
            row.addWidget(b)
        layout.addLayout(row)
        self.status = QLabel("Запись отправляется выбранному серверу только по кнопке «Расшифровать».")
        self.status.setWordWrap(True)
        layout.addWidget(self.status)
        self.setStyleSheet("""
            QWidget { background:#151620; color:#f1f0fa; font-size:14px; }
            QTextEdit,QLineEdit { background:#222431; border:1px solid #494b61;
                border-radius:8px; padding:8px; selection-background-color:#755ac0; }
            QPushButton { background:#38394c; border-radius:7px; padding:10px; }
            QPushButton:hover { background:#514475; }
            QPushButton:disabled { color:#8e8eab; }
        """)
        self.send.setStyleSheet("background:#bfa5ff;color:#151620;font-weight:bold")
        # A token supplied for one API must never follow an edited server URL.
        self.base.textChanged.connect(self.key.clear)
        for field in (self.base, self.key, self.model):
            field.textEdited.connect(self.clear)

    def clear_frame(self):
        self.screen = None
        self.preview.clear()
        self.preview.hide()
        self.discard.setDisabled(True)

    def clear(self):
        self.stop()
        self.history.clear()
        self.clear_frame()
        self.prompt.clear()
        self.transcript.clear()

    def stop(self):
        if self.pending is not None:
            reply, self.pending = self.pending, None
            reply.abort()
        if self.speaker:
            self.speaker.stop()
        if self.recording is not None:
            self.recording.stop()
            self.recording.deleteLater()
            self.recording = None
            self.record.setText("Записать")
            self.timer.stop()
            self.audio.close()
            self.audio.setData(QByteArray())
        self.status.setText("Остановлено")

    def capture(self):
        self.clear_frame()
        if QGuiApplication.platformName().startswith("wayland"):
            path, _ = QFileDialog.getOpenFileName(self, "Выбери снимок", "", "PNG (*.png);;JPEG (*.jpg *.jpeg)")
            if path:
                self.attach(QPixmap(path))
            return
        self.hide()
        if sys.platform == "darwin":
            if not self.temp.isValid():
                self.show()
                return
            self.filename = str(Path(self.temp.path()) / "selection.png")
            Path(self.filename).unlink(missing_ok=True)
            self.process.start("/usr/sbin/screencapture", ["-i", "-x", self.filename])
        else:
            QTimer.singleShot(350, self.captured)

    def captured(self, *_):
        if sys.platform == "darwin":
            shot = QPixmap(self.filename)
            Path(self.filename).unlink(missing_ok=True)
        else:
            shot = self.windowHandle().screen().grabWindow(0)
        self.show()
        self.attach(shot)

    def attach(self, shot):
        if shot.isNull():
            self.status.setText("Снимок отменён или запрещён системой.")
            return
        self.screen = shot.scaled(1440, 900, Qt.KeepAspectRatio, Qt.SmoothTransformation)
        self.preview.setPixmap(self.screen.scaledToHeight(100, Qt.SmoothTransformation))
        self.preview.show()
        self.discard.setEnabled(True)
        self.status.setText("Снимок будет отправлен со следующим вопросом. Проверь содержимое.")

    def microphone(self):
        if self.pending is not None:
            return
        if self.recording is not None:
            self.transcribe()
            return
        try:
            from PySide6.QtMultimedia import QAudioSource, QMediaDevices, QAudioFormat
            if sys.platform == "darwin":
                permission = QMicrophonePermission()
                state = QApplication.instance().checkPermission(permission)
                if state == Qt.PermissionStatus.Undetermined:
                    QApplication.instance().requestPermission(permission, lambda _: self.microphone())
                    return
                if state != Qt.PermissionStatus.Granted:
                    raise ValueError("Доступ к микрофону запрещён.")
            device = QMediaDevices.defaultAudioInput()
            if device.isNull():
                raise ValueError("Микрофон недоступен.")
            fmt = QAudioFormat()
            fmt.setSampleRate(16000)
            fmt.setChannelCount(1)
            fmt.setSampleFormat(QAudioFormat.Int16)
            if not device.isFormatSupported(fmt):
                fmt = device.preferredFormat()
                fmt.setSampleFormat(QAudioFormat.Int16)
                if not device.isFormatSupported(fmt):
                    raise ValueError("Нет поддержки PCM 16 бит.")
            self.audio = QBuffer()
            self.audio.open(QIODevice.WriteOnly)
            self.timer = QTimer(self)
            self.timer.setSingleShot(True)
            self.timer.timeout.connect(self.stop)
            self.timer.start(60000)
            self.recording = QAudioSource(device, fmt, self)
            self.recording.start(self.audio)
            self.record.setText("Расшифровать")
            self.status.setText("Идёт запись. «Стоп» удалит её. Через минуту запись сбросится.")
        except (ImportError, ValueError, RuntimeError) as err:
            self.stop()
            self.status.setText(str(err))

    def transcribe(self):
        fmt = self.recording.format()
        data = bytes(self.audio.data())
        self.stop()
        if not data:
            self.status.setText("Микрофон не передал данные.")
            return
        file = io.BytesIO()
        with wave.open(file, "wb") as w:
            w.setparams((fmt.channelCount(), 2, fmt.sampleRate(), 0, "NONE", "NONE"))
            w.writeframes(data)
        boundary = os.urandom(18).hex()
        speech = os.getenv("TALKING_TRANSCRIBE_MODEL", "whisper-1")
        payload = (f'--{boundary}\r\nContent-Disposition: form-data; name="model"\r\n\r\n{speech}\r\n'
                   f'--{boundary}\r\nContent-Disposition: form-data; name="file"; filename="voice.wav"\r\n'
                   'Content-Type: audio/wav\r\n\r\n').encode() + file.getvalue() + f'\r\n--{boundary}--\r\n'.encode()
        self.request("audio/transcriptions", payload, "multipart/form-data; boundary=" + boundary, "")

    def ask(self):
        text = self.prompt.toPlainText().strip()
        if self.pending is not None or self.recording is not None:
            return
        if not text or not self.model.text().strip():
            self.status.setText("Введи вопрос и имя модели.")
            return
        content = [{"type": "text", "text": text}]
        if self.screen:
            buf = QBuffer()
            buf.open(QIODevice.WriteOnly)
            if not self.screen.save(buf, "PNG"):
                self.status.setText("Ошибка изображения.")
                return
            uri = "data:image/png;base64," + base64.b64encode(buf.data()).decode()
            content.append({"type": "image_url", "image_url": {"url": uri}})
        body = {"model": self.model.text().strip(), "messages": self.history[-12:] + [{"role": "user", "content": content}]}
        self.request("chat/completions", json.dumps(body).encode(), "application/json", text)

    def request(self, method, body, mime, text):
        try:
            req = QNetworkRequest(endpoint(self.base.text(), method))
        except ValueError as err:
            self.status.setText(str(err))
            return
        req.setAttribute(QNetworkRequest.RedirectPolicyAttribute, QNetworkRequest.ManualRedirectPolicy)
        req.setTransferTimeout(90000)
        req.setRawHeader(b"Content-Type", mime.encode())
        if self.key.text():
            req.setRawHeader(b"Authorization", b"Bearer " + self.key.text().encode())
        reply = self.network.post(req, body)
        self.pending = reply
        self.status.setText("Жду ответа от " + req.url().host())
        reply.finished.connect(lambda: self.received(reply, text))
        if text:
            self.clear_frame()

    def received(self, reply, text):
        reply.deleteLater()
        if self.pending is not reply:
            return
        self.pending = None
        try:
            if reply.error() != QNetworkReply.NoError or reply.attribute(QNetworkRequest.HttpStatusCodeAttribute) != 200:
                raise ValueError(reply.errorString())
            data = json.loads(bytes(reply.readAll()))
            if not text:
                self.prompt.setPlainText(data["text"])
                self.status.setText("Проверь расшифровку перед отправкой.")
                return
            answer = data["choices"][0]["message"]["content"]
            if not isinstance(answer, str) or not answer:
                raise ValueError("Пустой ответ")
            self.history.extend([{"role": "user", "content": text}, {"role": "assistant", "content": answer}])
            self.transcript.append("<b>Вы</b> · " + html.escape(text))
            self.transcript.append("<b>Talking</b> · " + html.escape(answer).replace("\n", "<br>"))
            if self.prompt.toPlainText().strip() == text:
                self.prompt.clear()
            self.status.setText("Готово")
            if self.sound.isChecked():
                from PySide6.QtTextToSpeech import QTextToSpeech
                if not self.speaker:
                    self.speaker = QTextToSpeech(self)
                self.speaker.say(answer)
        except (ValueError, KeyError, TypeError, IndexError, ImportError) as err:
            self.status.setText("Проверь сервер и формат ответа. " + str(err))

    def closeEvent(self, event):
        self.stop()
        super().closeEvent(event)


if __name__ == "__main__":
    app = QApplication(sys.argv)
    app.setApplicationName("Talking")
    window = Talking()
    window.show()
    if "--self-test" in sys.argv:
        window.attach(QPixmap(100, 100))
        window.clear()
        QTimer.singleShot(200, app.quit)
    sys.exit(app.exec())
