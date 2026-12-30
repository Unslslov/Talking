"""Local deterministic ACP peer for smoke.cjs. No cloud requests."""
import json
import sys
import time

def generate(prompt):
    if prompt.startswith("ORCHESTRATE."):
        args=json.loads(prompt.split("Данные: ",1)[1])
        assert len(args["resources"])==3
        return dict(action="plan",steps=[
            dict(source=1,task="Read window",needs=[]),
            dict(source=2,task="Read tab",needs=[]),
            dict(source=3,task="Try existing report",needs=[1,2])])
    if prompt.startswith("REPLAN."):
        args=json.loads(prompt.split("Данные: ",1)[1])
        assert args["step"]==dict(source=3,task="Try existing report",needs=[1,2])
        assert args["reason"]=="File already exists"
        return dict(action="repair",text="Write joint report")
    if prompt.startswith("SUMMARIZE_PLAN."):
        data=json.loads(prompt.split("Данные: ",1)[1])
        assert [x["answer"] for x in data["results"]]==["Read window","Example","Report written"]
        return dict(action="done",text="Joint report complete")
    if prompt.startswith(("FILE_PLAN.","TAB_PLAN.")):
        data=json.loads(prompt.split("Данные: ",1)[1])
        i=len(data["history"])
        if data["task"]=="Read tab":
            assert data["inputs"]==[]
            time.sleep(1)
            return dict(action="done",text=data["view"]["body"])
        if data["task"]=="Try existing report":
            return dict(action="create",name="notes.txt",text="never replace")
        if data["task"] in ("Write joint report","Write edited joint report"):
            assert [v["step"] for v in data["inputs"]]==[1,2]
            if not i:
                return dict(action="create",name="joint.txt",text=" / ".join(v["result"] for v in data["inputs"]))
            assert data["view"]["verified"]
            return dict(action="done",text="Report written")
        if data["task"]=="Check blocked":
            return dict(action="create",name="blocked.txt",text="must not be written")
        if prompt.startswith("TAB_PLAN."):
            if not i:
                time.sleep(2)
                return dict(action="fill",id=0,text="parallel input")
            return dict(action="done",text="tab verified")
        if not i:
            return dict(action="find",text="notes")
        if i==1:
            return dict(action="read",name=data["view"]["files"][0][0])
        if i==2:
            return dict(action="create",name="result.txt",text=data["view"]["content"].upper())
        return dict(action="done",text="folder verified")
    if prompt.startswith("WINDOW_PLAN."):
        data=json.loads(prompt.split("Задача и наблюдения: ")[1])
        task=data["task"]
        if not data["verified"]:
            time.sleep(7 if task=="desktop cancel" else 2)
            if task=="parallel one":
                item=next(c for c in data["window"]["controls"] if c["name"]=="Query")
                return dict(action="fill",element=item["element"],text="verified planner value")
        return dict(action="done",text=task)
    if "Talking запоминает короткие подсказки" in prompt and "Open options → Apply options" in prompt:
        return dict(keep=[0])
    if prompt.startswith("Режим «По шагам»"):
        state=json.loads(prompt.split("\nЭлементы: ")[-1])
        buttons={row[2]:row[0] for row in state["controls"]}
        if "walk-check" in prompt:
            row=next(row for row in state["controls"] if row[2]=="Enabled")
            if len(row)>3 and row[3]=="On":
                return dict(action="answer",text="Toggle OK")
            return dict(action="show",id=row[0],text="Check Enabled "+str(row))
        if "Confirmed locally" in prompt:
            return dict(action="answer",text="Manual OK")
        if "Saved" in buttons:
            assert "Apply options" in prompt
            return dict(action="answer",text="Walk OK")
        name="Apply options" if "Apply options" in buttons else "Open options"
        return dict(action="show",id=buttons[name],text=name)
    if prompt.startswith("Режим «Только показать»"):
        state=json.loads(prompt.split("\nЭлементы: ")[-1])
        assert state["title"].startswith(("Talking Test Only","Talking Guide Only"))
        row=next(row for row in state["controls"] if row[2]=="Verify")
        if "guide-correction" in prompt:
            if "нажми сам" not in prompt:
                time.sleep(2)
                return dict(action="answer",text="stale")
            return dict(action="batch",steps=[dict(action="show",id=row[0]),dict(action="click",id=row[0])])
        if "guide-refuse" in prompt:
            return dict(action="click",id=row[0])
        return dict(action="show",id=row[0],text="Guide OK")
    if "собирается сделать шаги ниже" in prompt and "Apply" in prompt:
        return dict(steps=[dict(id=0,does="nothing")])
    if "собирается сделать шаги ниже" in prompt and "Talking Test Only" in prompt and "Verify" in prompt:
        return dict(steps=[dict(id=0, does="nothing")])
    if "Сказано: " in prompt and "другой вариант" in prompt:
        return dict(action="change", text="другой вариант", now=True)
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
    if "test-web-series" in prompt:
        if "Уточнение" in prompt:
            return dict(action="done",text="Series cancelled")
        return dict(action="batch",steps=[dict(action="fill",id=0,text="draft",effects=[]),
                                           dict(action="click",id=1,effects=[])])
    if "test-form-loop" in prompt or "test-form-delay" in prompt:
        if any(row[2]=="Preferences" for row in state["controls"]):
            return dict(action="done",text="Menu OK")
        name="Idle" if "test-form-loop" in prompt else "Menu"
        row=next(row for row in state["controls"] if row[2]==name)
        return dict(action="click",id=row[0],effects=[])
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
