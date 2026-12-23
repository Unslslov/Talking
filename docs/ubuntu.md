[← Talking](../README.md)

# Ubuntu virtual desktop

Try the command "Open the editor, write a three-item plan for tomorrow, save it with Ctrl+S and check Result.txt" and wait for Ubuntu to load. Then open the journal in the top right corner and press Ubuntu screen («Экран Ubuntu»). The last frame is updated after every step. Keys you press in that window are not sent to the guest system.

The Mousepad editor, Thunar, a calculator and a terminal are available. The editor opens `~/Result.txt` by default. Save Result.txt («Сохранить Result.txt») exports the last received version to a location you choose in Windows (UTF-8, up to 256,000 bytes). Save the result before the next Ubuntu run. The VM shuts down after every task, and changes to its disk are discarded. It has no shared folder, no access to Windows drives and no outbound internet. Use My Computer for websites.

Interface actions inside the VM run automatically. Starting a terminal through `launch` and the direct `terminal` command have a separate confirmation. Do not rely on this to prevent code from running inside the guest system. Tesseract may misread words in icons and small text. At every step the model receives the recognized words, their coordinates, the command output and the first 2,500 characters of Result.txt. The frame itself stays on your computer.

## Integration details

The repository does not include VM images or an automated guest setup.

Ubuntu on WSL2 uses `~/talking-runtime`, which holds the `desk.img` image with its `base.img` base, `seed.iso`, the local SSH key `guestkey`, the pinned machine key `known` and the sources. Do not copy the private key into the repository. Starting through `desktop/vm.py` creates a temporary QEMU/KVM snapshot with 4 virtual processors and 3584 MiB of RAM. The WSL user must belong to the `kvm` group. SSH is available at 127.0.0.1:22475 while the VM runs. Only one VM is supported at a time. The loader sends `desktop/guest.py` at every start.

The Ubuntu 24.04 guest runs ShojiWM from howdeploy/ShojiWM (75d86ae, Rust `default_config`, nested `--dev` mode), with Wayland 1.24 built separately for it. Xvfb provides a 1280×800 screen. From NVIDIA/NOCA (532a0fc), Talking uses X11VisualNative for frames and `legacy/services/input_controller` for the keyboard and mouse. The controllers are called locally in the VM. The selected model does the planning. NOCA CLI, the NVIDIA agent and OpenShell are not started.
