#!/usr/bin/env bash
# Arranca la ISO en QEMU con VGA estándar (sin virgl) y comprueba por captura
# QMP que el instalador gráfico aparece (bienvenida, RAM y clic real).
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
import json, os, re, socket, subprocess, sys, time
from PIL import Image
iso, d, modo, seguro = os.environ["FORJA_ISO"], os.environ["DIR"], os.environ["MODO"], os.environ["SEGURO"] == "si"
puerto = 4400 + os.getpid() % 500
cmd = ["podman", "exec", "forja-qemu", "qemu-system-x86_64", "-m", "2048", "-smp", "2",
       "-machine", "q35,accel=kvm:tcg", "-vga", "std", "-display", "none", "-nic", "none",
       "-cdrom", iso, "-boot", "d", "-qmp", f"tcp:127.0.0.1:{puerto},server=on,wait=off",
       "-device", "qemu-xhci", "-device", "usb-tablet", "-serial", f"tcp:127.0.0.1:{puerto+1},server=on,wait=off"]
if modo == "uefi":
    cmd += ["-drive", "if=pflash,format=raw,readonly=on,file=/usr/share/edk2/x64/OVMF_CODE.4m.fd",
            "-drive", "if=pflash,format=raw,snapshot=on,file=/usr/share/edk2/x64/OVMF_VARS.4m.fd"]
p = subprocess.Popen(cmd)
for _ in range(100):
    try:
        s = socket.create_connection(("127.0.0.1", puerto)); break
    except OSError: time.sleep(0.2)
serie = socket.create_connection(("127.0.0.1", puerto + 1))
serie.settimeout(0.3)
f = s.makefile("rw")
def orden(c, **a):
    f.write(json.dumps({"execute": c, "arguments": a} if a else {"execute": c}) + "\n"); f.flush()
    while True:
        r = json.loads(f.readline())
        if "return" in r or "error" in r: return r
f.readline(); orden("qmp_capabilities")
def captura(n):
    ruta = f"{d}/{n}.ppm"; orden("screendump", filename=ruta); time.sleep(0.3)
    im = Image.open(ruta).convert("RGB"); px = list(im.convert("L").getdata())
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
def consola(cmd):
    serie.sendall((cmd + "\r").encode())
    time.sleep(0.5)
    salida = bytearray(); fin_lectura = time.time() + 6
    while time.time() < fin_lectura:
        try:
            datos = serie.recv(65536)
            if not datos: break
            salida.extend(datos)
        except socket.timeout: break
    return salida.decode(errors="replace")

def clic(x, y):
    mov = [{"type":"abs", "data":{"axis":axis,"value":int(32767 * punto / total)}}
           for axis, punto, total in zip("xy", (x, y), im.size)]
    orden("input-send-event", events=mov)
    time.sleep(0.4)
    for estado in (True, False):
        orden("input-send-event", events=[{"type":"btn", "data":{"down":estado,"button":"left"}}])
        time.sleep(0.2)

def apagar():
    subprocess.run(["podman","exec","forja-qemu","pkill","-f",f"tcp:127.0.0.1:{puerto},"]); p.kill()

sufijo = modo + ("-seguro" if seguro else "")
fin = time.time() + 150
while time.time() < fin:
    time.sleep(3)
    im, frac = captura("pantalla")
    # El botón naranja debe estar en la mitad inferior derecha, no en la barra.
    w,h = im.size
    puntos = [(x,y) for y in range(h//2,h,3) for x in range(w//2,w,3)
              if im.getpixel((x,y)) == (255,131,61)]
    if len(puntos) < 280: continue
    time.sleep(4)
    im,_ = captura("bienvenida")
    im.save(f"pruebas/live-{sufijo}.png")
    salida = consola("grep -E '^Mem(Total|Available):' /proc/meminfo; id forja; pgrep -x waybar && echo BAR''_OK")
    valores = re.findall(r"Mem(?:Total|Available):\s+(\d+)", salida)
    if len(valores) != 2 or "uid=" not in salida or 'BAR_OK' not in salida: raise RuntimeError(salida[-800:])
    print(f"RAM Live {sufijo}: {(int(valores[0])-int(valores[1]))/1024:.1f} MiB")
    clic(*(sum(eje)/len(eje) for eje in zip(*puntos)))
    for i in range(15):
        time.sleep(2)
        # Iced en software no repinta hasta recibir un evento de entrada.
        orden("input-send-event", events=[{"type":"abs","data":{"axis":"x","value":16000 + 300 * (i % 2)}},
                                          {"type":"abs","data":{"axis":"y","value":16000}}])
        gui, frac = captura("gui")
        if gui != im and "GUI_OK" in consola("pgrep -x forja-install-g >/dev/null && echo GUI''_OK"):
            gui.save(f"pruebas/gui-{sufijo}.png")
            print(f"OK bienvenida e instalador ({sufijo})")
            apagar(); sys.exit(0)
    im = gui
    break
im.save(f"pruebas/gui-fallo-{sufijo}.png")
print(consola("SYSTEMD_PAGER= systemctl status getty@tty1 --no-pager | tail -5; tail -40 /home/forja/forja-gui.log")[-2800:], file=sys.stderr)
apagar(); sys.exit(1)
PY
