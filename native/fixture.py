"""Local deterministic ACP peer for smoke.cjs. No cloud requests."""
import json
import sys
import time

def generate(prompt):
    if "Определи тип" in prompt:
        if "slow-task" in prompt:
            time.sleep(3)
        if "test-form" in prompt or "test-ubuntu" in prompt or "test-steer" in prompt or "test-ask" in prompt:
            return dict(action="task")
        if "test-web" in prompt:
            return dict(action="web")
        return dict(action="answer", text="Local OK")
    if "test-ask" in prompt:
        if "Ответ пользователя: синий" in prompt:
            return dict(action="done", text="Ask OK")
        return dict(action="ask", text="Какой цвет?", choices=["красный"])
    if "test-steer" in prompt:
        if "Уточнение" not in prompt:
            time.sleep(2)
            return dict(action="inspect")
        return dict(action="done", text="Steer OK")
    state=json.loads(prompt.split("\nСостояние: ")[-1])
    if "test-form" in prompt:
        if state["title"]=="Talking Test Only":
            row=next(row for row in state["controls"] if row[2]=="Verify")
            return dict(action="click",id=row[0],effects=[])
        assert state["title"]=="Success",state["title"]
        return dict(action="done",text="Windows OK")
    if "test-ubuntu" in prompt:
        assert "Ubuntu" in state["title"]
        return dict(action="done",text="Ubuntu OK")
    return dict(action="done",text="Chrome OK")

print("/tmp",flush=True)
for line in sys.stdin:
    msg=json.loads(line)
    if "method" not in msg or "id" not in msg:
        continue
    if msg["method"]=="session/prompt":
        answer=generate(msg["params"]["prompt"][0]["text"])
        for update in [dict(sessionUpdate="usage_update",size=200,used=30),
                       dict(sessionUpdate="agent_message_chunk",content=dict(text=json.dumps(answer)))]:
            print(json.dumps(dict(method="session/update",params=dict(update=update))),flush=True)
    print(json.dumps(dict(id=msg["id"],result=dict(sessionId="local-testing"))),flush=True)
