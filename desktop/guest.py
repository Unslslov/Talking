"""Runs only inside the disposable Ubuntu guest, over the SSH stdio channel."""
import base64
import csv
import io
import json
import os
import shutil
from pathlib import Path
import subprocess as sp
import sys
import time

HOME = Path.home()
sys.path.extend([str(HOME/'noca'), str(HOME/'noca/computer_controller/legacy')])
out = sys.stdout
sys.stdout = sys.stderr  # third-party status messages must not enter the protocol
from computer_controller.platforms.linux.x11 import X11VisualNative
from services import input_controller as keys

APPS = {'editor':['mousepad',str(HOME/'Result.txt')], 'files':['thunar',str(HOME)],
        'calculator':['gnome-calculator'], 'terminal':['foot']}
env = dict(os.environ, GDK_BACKEND='wayland', QT_QPA_PLATFORM='wayland',
           GSETTINGS_BACKEND='memory', XDG_DATA_HOME=f'/tmp/desk-{os.getpid()}')
env.pop('DISPLAY',None)
screen = X11VisualNative()
log = open('/tmp/talking-desktop.log','a')

def spawn(argv):
    return sp.Popen(argv,stdin=sp.DEVNULL,stdout=log,stderr=log,env=env)

def launch():
    wm = sp.Popen(['./shoji','--dev'],stdin=sp.DEVNULL,stdout=log,stderr=log,
                  env=dict(os.environ,SHOJI_WINIT_SIZE='1280x800',LD_LIBRARY_PATH=str(HOME/'lib'),
                           LIBGL_ALWAYS_SOFTWARE='1',LP_NUM_THREADS='3'))
    for _ in range(160):
        if wm.poll() is not None:
            raise RuntimeError(Path(log.name).read_text()[-650:])
        sockets = [s for s in Path(env['XDG_RUNTIME_DIR']).glob('wayland-*') if s.is_socket()]
        if sockets:
            env['WAYLAND_DISPLAY']=sockets[0].name
            time.sleep(1)
            wid=sp.check_output(['xdotool','search','--onlyvisible','--pid',str(wm.pid)],timeout=6).splitlines()[-1]
            sp.run(['xdotool','windowfocus',wid],check=True)
            return wm
        time.sleep(.1)
    raise TimeoutError('ShojiWM did not create its Wayland socket')

def observe():
    frame=screen.capture(absolute_deadline_monotonic_ns=time.monotonic_ns()+5_000_000_000,
                         media_type='image/png').image_bytes
    result=sp.run(['tesseract','stdin','stdout','-l','eng+rus','--psm','11','tsv'],
                  input=frame,capture_output=True,check=True,timeout=12,
                  env=dict(os.environ,OMP_THREAD_LIMIT='2'))
    controls=[]
    for row in csv.DictReader(io.StringIO(result.stdout.decode()),delimiter='\t',quoting=csv.QUOTE_NONE):
        if row.get('text','').strip() and float(row['conf'])>22:
            controls.append([len(controls),row['text'][:90],int(row['left'])+int(row['width'])//2,
                             int(row['top'])+int(row['height'])//2])
            if len(controls)>=180: break
    return dict(title='Ubuntu · ShojiWM / NOCA',controls=controls,
                preview=base64.b64encode(frame).decode())

def execute(a,controls):
    op=a['action']
    value=a.get('text','')
    if op=='launch':
        app = spawn(APPS[value])
        time.sleep(1.7)
        return dict(processAlive=app.poll() is None)
    elif op=='click':
        idx=a['id']
        if type(idx)!=int or not 0<=idx<len(controls): raise ValueError('invalid id')
        if not keys.linux_click_xlib(*controls[idx][2:]): raise RuntimeError('NOCA click failed')
    elif op=='key':
        parts=value.lower().split('+')
        if not 1<=len(parts)<=4 or any(not k.isalnum() or len(k)>12 for k in parts):
            raise ValueError('invalid keys')
        if not (keys.enhanced_key_press(parts[0]) if len(parts)==1 else keys.enhanced_hotkey(parts)):
            raise RuntimeError('NOCA key failed')
    elif op=='type':
        if len(value)>12000: raise ValueError('text too long')
        sp.run(['wl-copy','--type','text/plain;charset=utf-8'],input=value.encode(),env=env,check=True,timeout=5)
        time.sleep(.2)
        if not keys.enhanced_hotkey(['ctrl','v']): raise RuntimeError('NOCA paste failed')
    elif op=='terminal':
        result=sp.run(['/bin/bash','-c',value],capture_output=True,timeout=25,env=env)
        return dict(code=result.returncode,output=(result.stdout+result.stderr)[:5000].decode(errors='replace'))
    elif op!='inspect': raise ValueError(op)
    time.sleep(.65)
    return {}

def saved():
    path=HOME/'Result.txt'
    if path.is_file() and not path.is_symlink() and path.stat().st_size<=256000:
        return path.read_text(errors='replace')

if __name__=='__main__':
    # NOCA's legacy input layer resolves ~/.Xauthority even under xvfb-run.
    shutil.copyfile(os.environ['XAUTHORITY'], HOME/'.Xauthority')
    (HOME/'.Xauthority').chmod(0o600)
    wm=launch()
    controls=[]
    pending_paste=None
    for line in sys.stdin:
        a=json.loads(line)
        if a['action']=='close': break
        if wm.poll() is not None: raise RuntimeError(Path(log.name).read_text()[-600:])
        before = saved() if a["action"] == "key" else None
        extra=execute(a,controls)
        state=observe()
        if a["action"] == "type":
            words = a["text"].split()
            def occurrences(rows):
                labels = [r[1] for r in rows]
                return sum(labels[i:i+len(words)] == words for i in range(len(labels)))
            extra["insertedTextVisible"] = bool(words and occurrences(controls) == 0
                                                and occurrences(state["controls"]) == 1)
        if a["action"] == "key" and a["text"].lower() == "ctrl+s":
            after = saved()
            extra["resultChanged"] = after is not None and after != before
            if pending_paste:
                extra["pasteSaved"] = (extra["resultChanged"] and pending_paste in after
                                       and pending_paste not in (before or ""))
        pending_paste = a.get("text") if a["action"] == "type" else None
        controls=state['controls']
        print(json.dumps(dict(state,**extra,saved=saved())),file=out,flush=True)
