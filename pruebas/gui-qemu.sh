#!/usr/bin/env bash
# Arranca la ISO en QEMU con VGA estándar (sin virgl) y comprueba por captura
# QMP que el instalador gráfico aparece (pantalla mayoritariamente no negra).
# Uso: ./pruebas/gui-qemu.sh [--uefi|--bios] [--seguro]
set -euo pipefail
cd -- "$(dirname -- "$0")/.."
modo=uefi seguro=no
for o in "$@"; do
    case $o in --uefi|--bios) modo=${o#--} ;; --seguro) seguro=si ;; *) echo "Opción desconocida: $o" >&2; exit 2 ;; esac
done
shopt -s nullglob
isos=(${FORJA_ISO:-out-rootless/*.iso})
(( ${#isos[@]} == 1 )) || { echo 'Se necesita exactamente una ISO (FORJA_ISO).' >&2; exit 1; }
dir=$(mktemp -d "$PWD/pruebas/.gui-XXXX")
trap 'podman exec forja-qemu pkill -f "$dir" 2>/dev/null || true; rm -rf "$dir"' EXIT
podman start forja-qemu >/dev/null
FORJA_ISO="$PWD/${isos[0]#$PWD/}" DIR=$dir MODO=$modo SEGURO=$seguro python3 - <<'PY'
import json, os, socket, subprocess, sys, time
from PIL import Image
iso, d, modo, seguro = os.environ["FORJA_ISO"], os.environ["DIR"], os.environ["MODO"], os.environ["SEGURO"] == "si"
puerto = 4400 + os.getpid() % 500
cmd = ["podman", "exec", "forja-qemu", "qemu-system-x86_64", "-m", "2048", "-smp", "2",
       "-machine", "q35,accel=kvm:tcg", "-vga", "std", "-display", "none", "-nic", "none",
       "-cdrom", iso, "-boot", "d", "-qmp", f"tcp:127.0.0.1:{puerto},server=on,wait=off",
       "-serial", f"file:{d}/serie.log"]
if modo == "uefi":
    cmd += ["-drive", "if=pflash,format=raw,readonly=on,file=/usr/share/edk2/x64/OVMF_CODE.4m.fd",
            "-drive", "if=pflash,format=raw,snapshot=on,file=/usr/share/edk2/x64/OVMF_VARS.4m.fd"]
p = subprocess.Popen(cmd)
for _ in range(100):
    try:
        s = socket.create_connection(("127.0.0.1", puerto)); break
    except OSError: time.sleep(0.2)
f = s.makefile("rw")
def orden(c, **a):
    f.write(json.dumps({"execute": c, "arguments": a} if a else {"execute": c}) + "\n"); f.flush()
    while True:
        r = json.loads(f.readline())
        if "return" in r or "error" in r: return r
f.readline(); orden("qmp_capabilities")
def captura(n):
    ruta = f"{d}/{n}.ppm"; orden("screendump", filename=ruta); time.sleep(0.3)
    im = Image.open(ruta).convert("L"); px = list(im.getdata())
    return im, sum(v > 24 for v in px) / len(px)
def tecla(*ks):
    for k in ks: orden("send-key", keys=[{"type": "qcode", "data": k}]); time.sleep(0.2)
if seguro:
    # Esperar al menú y elegir la segunda entrada (modo seguro gráfico).
    for i in range(60):
        _, frac = captura("menu")
        if frac > 0.005: break
        time.sleep(0.25)
    tecla("up" if modo == "uefi" else "down"); tecla("ret")
fin, mejor = time.time() + 300, 0.0
while time.time() < fin:
    time.sleep(5)
    im, frac = captura("pantalla"); mejor = max(mejor, frac)
    if frac > 0.30:
        im.save(f"{os.getcwd()}/pruebas/gui-{modo}{'-seguro' if seguro else ''}.png")
        print(f"OK GUI visible ({modo}, seguro={seguro}): {frac:.0%} píxeles no negros")
        orden("quit") if False else None; subprocess.run(["podman","exec","forja-qemu","pkill","-f",f"tcp:127.0.0.1:{puerto}"]); p.kill(); sys.exit(0)
im.save(f"{os.getcwd()}/pruebas/gui-fallo.png"); orden("quit") if False else None; subprocess.run(["podman","exec","forja-qemu","pkill","-f",f"tcp:127.0.0.1:{puerto}"]); p.kill()
print(f"FALLO: sin GUI ({modo}, seguro={seguro}); máximo {mejor:.0%} no negro", file=sys.stderr)
print(open(f"{d}/serie.log", errors="replace").read()[-3000:], file=sys.stderr)
sys.exit(1)
PY
