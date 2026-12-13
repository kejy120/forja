#!/usr/bin/env bash
# Arranca la imagen ARM en qemu-system-aarch64 + EDK2, entra por consola serie
# y ejecuta forja-install --help. Requiere la contraseña de root de la imagen.
set -euo pipefail
cd -- "$(dirname -- "$0")/.."
img=${FORJA_ARM_OUT:-$PWD/out-arm}/forja-uefi.img
[[ -s $img ]] || { echo "Falta $img" >&2; exit 1; }
: "${FORJA_ROOT_PASS:?Contraseña de root de la imagen de prueba}"
log=${img%/*}/qemu.log
FORJA_IMG=$img FORJA_LOG=$log python3 - <<'PY'
import os, subprocess, sys, time, select
img, log = os.environ["FORJA_IMG"], os.environ["FORJA_LOG"]
cmd = ["podman", "exec", "-i", "forja-qemu", "qemu-system-aarch64", "-M", "virt", "-cpu", "cortex-a72",
       "-m", "2048", "-smp", "2", "-bios", "/usr/share/edk2/aarch64/QEMU_EFI.fd", "-nographic",
       "-nic", "none", "-drive", f"file={img},format=raw,if=virtio,snapshot=on"]
p = subprocess.Popen(cmd, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
buf = b""
out = open(log, "wb")
def esperar(texto, limite):
    global buf
    fin = time.time() + limite
    while time.time() < fin:
        if select.select([p.stdout], [], [], 1)[0]:
            d = os.read(p.stdout.fileno(), 65536)
            if not d:
                break
            buf += d; out.write(d); out.flush()
            if texto.encode() in buf:
                buf = buf[buf.index(texto.encode()) + len(texto):]
                return
    p.kill(); sys.exit(f"No apareció {texto!r}; ver {log}")
def enviar(t):
    p.stdin.write(t.encode() + b"\r"); p.stdin.flush()
try:
    esperar("forja-arm login:", 1500)
    enviar("root"); esperar("Password:", 60)
    enviar(os.environ["FORJA_ROOT_PASS"]); esperar("#", 120)
    enviar("uname -m; forja-install --help && echo FORJA_OK; poweroff")
    esperar("aarch64", 120); esperar("FORJA_OK", 120)
    print("Login y forja-install --help correctos en aarch64")
finally:
    try: p.wait(120)
    except subprocess.TimeoutExpired: p.kill()
PY
