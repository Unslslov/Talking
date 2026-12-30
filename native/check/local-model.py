"""Local-only benchmark endpoint. WSL serves both clients, Windows runs CUDA."""
import json
import subprocess
import sys
import time
from http.server import BaseHTTPRequestHandler, HTTPServer
from pathlib import Path

MODEL = "Qwen2.5-1.5B-Instruct"


def generate(folder):
    import torch
    from transformers import AutoModelForCausalLM, AutoTokenizer, TextIteratorStreamer
    from threading import Thread

    tokenizer = AutoTokenizer.from_pretrained(folder, local_files_only=True)
    model = AutoModelForCausalLM.from_pretrained(
        folder, local_files_only=True, use_safetensors=True, dtype=torch.float16
    ).to("cuda").eval()

    def reply(messages, tools=None):
        for message in messages:
            value = message.get("content")
            if isinstance(value, list):
                if not all(item.get("type") == "text" for item in value):
                    raise ValueError("Text-only benchmark")
                message["content"] = "".join(item["text"] for item in value)
            elif value is None:
                message["content"] = ""
        data = tokenizer.apply_chat_template(
            messages, tools=tools or None, tokenize=True, add_generation_prompt=True,
            return_tensors="pt", return_dict=True
        ).to(model.device)
        stream = TextIteratorStreamer(tokenizer, skip_prompt=True,
                                      skip_special_tokens=True, timeout=30)
        result = []

        def run():
            with torch.inference_mode():
                result.append(model.generate(**data, do_sample=False, max_new_tokens=256,
                                             streamer=stream))

        thread = Thread(target=run)
        thread.start()
        for text in stream:
            if text:
                yield {"content": text}
        thread.join()
        prompt = data.input_ids.shape[1]
        total = result[0].shape[1]
        yield {"usage": {"prompt_tokens": prompt, "completion_tokens": total-prompt,
                         "total_tokens": total}}

    list(reply([{"role": "user", "content": "Answer OK."}]))
    print("ready", flush=True)
    for line in sys.stdin.buffer:
        body = json.loads(line)
        for packet in reply(body["messages"], body.get("tools")):
            print(json.dumps(packet), flush=True)


class Handler(BaseHTTPRequestHandler):
    def do_GET(self):
        self.send_response(200)
        self.end_headers()
        self.wfile.write(MODEL.encode())

    def do_POST(self):
        length = int(self.headers.get("Content-Length", 0))
        if self.path != "/v1/chat/completions" or not 0 < length < 500000:
            return self.send_error(400)
        body = json.loads(self.rfile.read(length))
        if body.get("model") != MODEL or body.get("stream") is not True:
            return self.send_error(400)
        started = time.monotonic()
        # Do not log prompts or answers. Only record per-request usage.
        child.stdin.write(json.dumps(body).encode() + b"\n")
        child.stdin.flush()
        self.send_response(200)
        self.send_header("Content-Type", "text/event-stream")
        self.end_headers()
        base = dict(id="chatcmpl-local", model=MODEL, object="chat.completion.chunk",
                    created=int(time.time()))

        def send(**fields):
            event = json.dumps(dict(base, **fields))
            # Direct may stop reading after its first complete JSON object.
            # Always drain this generation before serving the next request.
            try:
                self.wfile.write(f"data: {event}\n\n".encode())
            except (BrokenPipeError, ConnectionResetError):
                pass

        send(choices=[dict(index=0, delta={"role": "assistant"}, finish_reason=None)])
        for line in child.stdout:
            item = json.loads(line)
            if "usage" in item:
                print(json.dumps(dict(item, ms=round((time.monotonic()-started)*1000))),
                      flush=True)
                send(choices=[dict(index=0, delta={}, finish_reason="stop")])
                send(choices=[], usage=item["usage"])
                try:
                    self.wfile.write(b"data: [DONE]\n\n")
                except (BrokenPipeError, ConnectionResetError):
                    pass
                return
            send(choices=[dict(index=0, delta=item, finish_reason=None)])
        raise RuntimeError("model process ended")


if __name__ == "__main__":
    if sys.platform == "win32":
        generate(sys.argv[1])
    else:
        script = subprocess.check_output(["wslpath", "-w", str(Path(__file__).resolve())],
                                         text=True).strip()
        with HTTPServer(("127.0.0.1", 18766), Handler) as server:
            server.timeout = 90
            child = subprocess.Popen(["python.exe", "-I", script, sys.argv[1]],
                                     stdin=subprocess.PIPE, stdout=subprocess.PIPE)
            try:
                if child.stdout.readline().strip() != b"ready":
                    raise RuntimeError("GPU startup failed")
                print("READY", flush=True)
                while child.poll() is None:
                    start = time.monotonic()
                    server.handle_request()
                    if time.monotonic() - start >= server.timeout:
                        break
            finally:
                child.stdin.close()
                child.wait(timeout=20)
