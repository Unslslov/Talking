"""WSL lifetime owner for one QEMU snapshot and one pinned SSH transport."""
from pathlib import Path
import fcntl
import os
import select
import subprocess as sp
import sys
import time

guest_code=Path(__file__).resolve().with_name('guest.py').read_bytes()
root=Path.home()/'talking-runtime'
os.chdir(root)
lock=open('desktop.lock','w')
try:
    fcntl.flock(lock,fcntl.LOCK_EX|fcntl.LOCK_NB)
except BlockingIOError:
    sys.exit('Another Talking desktop is running')

ssh=['ssh','-i','guestkey','-p','22475','-o','UserKnownHostsFile=./known',
     '-o','StrictHostKeyChecking=yes','-o','BatchMode=yes','-o','ConnectTimeout=3',
     '-o','ServerAliveInterval=5','-o','ServerAliveCountMax=2','desk@127.0.0.1']
qemu=['qemu-system-x86_64','-accel','kvm','-cpu','host','-m','3584','-smp','4',
      '-display','none','-serial','file:serial.log','-nodefaults','-device','virtio-rng-pci',
      '-drive','file=desk.img,if=virtio,format=qcow2,snapshot=on',
      '-drive','file=seed.iso,if=virtio,format=raw,readonly=on',
      '-netdev','user,id=n,restrict=on,hostfwd=tcp:127.0.0.1:22475-:22',
      '-device','virtio-net-pci,netdev=n','-no-reboot']

def terminate(p):
    if p and p.poll() is None:
        p.terminate()
        try: p.wait(4)
        except sp.TimeoutExpired: p.kill(); p.wait()

def main():
    vm=sp.Popen(qemu,stdin=sp.DEVNULL,stdout=sp.DEVNULL)
    pipe=None
    try:
        deadline=time.monotonic()+105
        while time.monotonic()<deadline:
            if vm.poll() is not None: sys.exit('QEMU startup failed')
            poller=select.poll()
            poller.register(0,select.POLLHUP|select.POLLERR)
            if poller.poll(650): return
            test=sp.run(ssh+['true'],stdin=sp.DEVNULL,capture_output=True,timeout=8)
            if test.returncode==0: break
            time.sleep(.6)
        else: sys.exit('VM startup timeout: '+test.stderr.decode(errors='replace'))
        sp.run(ssh+['cat > guest.py'],input=guest_code,check=True,timeout=10)
        pipe=sp.Popen(ssh+['exec dbus-run-session -- xvfb-run -a -s "-screen 0 1280x800x24 -nolisten tcp" env/bin/python guest.py'],
                      stdin=sp.PIPE)
        while pipe.poll() is None:
            if select.select([0],[],[],.3)[0]:
                line=os.read(0,65536)
                if not line: return
                pipe.stdin.write(line)
                pipe.stdin.flush()
        if pipe.returncode: sys.exit(pipe.returncode)
    finally:
        terminate(pipe)
        terminate(vm)

if __name__=='__main__': main()
