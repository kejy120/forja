"""Escenarios en VM sin ISO: Arch cloud ejecuta binarios Forja contra discos sembrados.

Las imágenes base se descargan una vez a $JCODE_SCRATCH_DIR/forja-imagenes y nunca se
modifican: cada ejecución usa overlays qcow2 temporales que se borran al terminar.
"""

import contextlib
import functools
import http.server
import os
import shlex
import shutil
import signal
import socket
import subprocess
import sys
import tempfile
import threading
import time
import urllib.request
from pathlib import Path

from datos import generar
from ejecutar import ovmf, qemu_ruta

IMAGENES = {
    'arch.qcow2': 'https://geo.mirror.pkgbuild.com/images/latest/Arch-Linux-x86_64-cloudimg.qcow2',
    'ubuntu.img': 'https://cloud-images.ubuntu.com/noble/current/noble-server-cloudimg-amd64.img',
}
BINARIOS = ['herramientas/target/release/forja-migrar', 'herramientas/target/release/forja-red']
RAIZ = Path(__file__).resolve().parents[2]


def descargar(cache):
    cache.mkdir(exist_ok=True)
    for nombre, url in IMAGENES.items():
        destino = cache / nombre
        if not destino.exists():
            print(f'Descargando {url}', flush=True)
            parcial = destino.with_suffix('.parcial')
            urllib.request.urlretrieve(url, parcial)
            parcial.rename(destino)
    return {nombre: cache / nombre for nombre in IMAGENES}


def overlay(base, ruta, tam=None):
    orden = ['qemu-img', 'create', '-q', '-f', 'qcow2', '-F', 'qcow2', '-b', str(base), str(ruta)]
    subprocess.run(orden + ([tam] if tam else []), check=True)


def puerto_libre():
    with socket.socket() as s:
        s.bind(('127.0.0.1', 0))
        return s.getsockname()[1]


@contextlib.contextmanager
def semilla(directorio, publica):
    (directorio / 'meta-data').write_text('instance-id: forja-e2e\nlocal-hostname: forja-e2e\n')
    (directorio / 'vendor-data').write_text('')
    (directorio / 'user-data').write_text(f"""#cloud-config
users:
  - name: forja
    sudo: ALL=(ALL) NOPASSWD:ALL
    shell: /bin/bash
    ssh_authorized_keys: [{publica.strip()}]
ssh_pwauth: false
""")
    manejador = functools.partial(http.server.SimpleHTTPRequestHandler, directory=str(directorio))
    manejador.log_message = lambda *_: None
    servidor = http.server.ThreadingHTTPServer(('127.0.0.1', 0), manejador)
    hilo = threading.Thread(target=servidor.serve_forever, daemon=True)
    hilo.start()
    try:
        yield servidor.server_address[1]
    finally:
        servidor.shutdown()
        servidor.server_close()


class Vm:
    def __init__(self, raiz, imagenes, modo):
        self.raiz = raiz
        self.clave = raiz / 'clave'
        subprocess.run(['ssh-keygen', '-q', '-t', 'ed25519', '-N', '', '-f', str(self.clave)], check=True)
        self.puerto = puerto_libre()
        self.modo = modo
        overlay(imagenes['arch.qcow2'], raiz / 'arch.qcow2', '24G')
        subprocess.run(['qemu-img', 'convert', '-q', '-O', 'qcow2', str(imagenes['ubuntu.img']),
                        str(raiz / 'ubuntu-base.qcow2')], check=True)
        overlay(raiz / 'ubuntu-base.qcow2', raiz / 'ubuntu.qcow2', '8G')
        for nombre, tam in [('ntfs.qcow2', '6G'), ('rescate.qcow2', '12G')]:
            subprocess.run(['qemu-img', 'create', '-q', '-f', 'qcow2', str(raiz / nombre), tam], check=True)
        self.proc = None

    def arrancar(self, puerto_semilla):
        args = ['qemu-system-x86_64', '-machine', 'q35,accel=kvm', '-cpu', 'host', '-m', '3072',
                '-smp', '2', '-display', 'none', '-monitor', 'none', '-serial',
                f'file:{self.raiz / "serie.log"}',
                '-smbios', f'type=1,serial=ds=nocloud;s=http://10.0.2.2:{puerto_semilla}/']
        if self.modo == 'uefi':
            codigo, variables = ovmf()
            shutil.copyfile(variables, self.raiz / 'vars.fd')
            args += ['-drive', f'if=pflash,format=raw,readonly=on,file={qemu_ruta(codigo)}',
                     '-drive', f'if=pflash,format=raw,file={qemu_ruta(self.raiz / "vars.fd")}']
        for disco in ('arch', 'ubuntu', 'ntfs', 'rescate'):
            args += ['-drive', f'if=virtio,format=qcow2,file={qemu_ruta(self.raiz / f"{disco}.qcow2")}']
        redes = [f'user,id=n0,hostfwd=tcp:127.0.0.1:{self.puerto}-:22,net=10.0.2.0/24',
                 'user,id=n1,net=10.0.3.0/24', 'user,id=n2,net=10.0.4.0/24']
        for i, red in enumerate(redes):
            args += ['-netdev', red, '-device', f'virtio-net-pci,netdev=n{i},mac=52:54:00:00:42:0{i}']
        self.proc = subprocess.Popen(args, start_new_session=True)

    def detener(self):
        if self.proc and self.proc.poll() is None:
            os.killpg(self.proc.pid, signal.SIGTERM)
            try:
                self.proc.wait(15)
            except subprocess.TimeoutExpired:
                os.killpg(self.proc.pid, signal.SIGKILL)
                self.proc.wait()

    def ssh(self, orden, entrada=None, check=True):
        args = ['ssh', '-q', '-p', str(self.puerto), '-i', str(self.clave), '-o', 'BatchMode=yes',
                '-o', 'StrictHostKeyChecking=accept-new', '-o', f'UserKnownHostsFile={self.raiz / "hosts"}',
                '-o', 'ConnectTimeout=5', 'forja@127.0.0.1', orden]
        return subprocess.run(args, stdin=entrada, check=check, text=entrada is None,
                              capture_output=entrada is None)

    def esperar(self, segundos=600):
        limite = time.monotonic() + segundos
        while time.monotonic() < limite:
            if self.proc.poll() is not None:
                raise RuntimeError(f'QEMU terminó con {self.proc.returncode}')
            if self.ssh('cloud-init status --wait >/dev/null 2>&1; true', check=False).returncode == 0:
                return
            time.sleep(5)
        raise RuntimeError('La VM no aceptó SSH a tiempo')


ESCENARIOS = {
    'ubuntu': r'''
# forja-app real necesita Distrobox dentro de la VM: se simula y se registran las órdenes.
printf '#!/bin/sh\necho "$*" >> /var/tmp/forja-app.log\n[ "$1" = listar ] || exit 0\n' > /usr/local/bin/forja-app
chmod 755 /usr/local/bin/forja-app
echo ', +' | sfdisk -q --force -N 1 /dev/vdb && partx -u /dev/vdb && udevadm settle
e2fsck -fy /dev/vdb1 >/dev/null || [ $? -le 2 ]
resize2fs /dev/vdb1
mount /dev/vdb1 /mnt
grep -q '^ID=ubuntu' /mnt/etc/os-release
mkdir -p /mnt/home/forjaprueba
cp -a /var/tmp/ficticios/. /mnt/home/forjaprueba/
chown -R 1000:1000 /mnt/home/forjaprueba
umount /mnt
mkfs.ext4 -q -F /dev/vdd && mkdir -p /srv/rescate && mount /dev/vdd /srv/rescate
forja-migrar detectar --json | tee /tmp/detectar.json
grep -q '"/dev/vdb1"' /tmp/detectar.json
forja-migrar rescatar --origen /dev/vdb1 --destino /srv/rescate/ubuntu --json
forja-migrar verificar /srv/rescate/ubuntu
(cd /srv/rescate/ubuntu/home/forjaprueba && sha256sum --check --quiet /var/tmp/sumas)
mkdir -p /home/forjaprueba && mount --bind "$(mktemp -d /srv/rescate/hogar.XXXX)" /home/forjaprueba
HOME=/home/forjaprueba forja-migrar importar /srv/rescate/ubuntu
(cd /home/forjaprueba && sha256sum --check --quiet /var/tmp/sumas)
grep -c . /var/tmp/forja-app.log
umount /home/forjaprueba
echo x >> '/srv/rescate/ubuntu/home/forjaprueba/archivos pequeños/nota 0000.txt'
! forja-migrar verificar /srv/rescate/ubuntu
''',
    'ntfs': r'''
# forja-app real necesita Distrobox dentro de la VM: se simula y se registran las órdenes.
printf '#!/bin/sh\necho "$*" >> /var/tmp/forja-app.log\n[ "$1" = listar ] || exit 0\n' > /usr/local/bin/forja-app
chmod 755 /usr/local/bin/forja-app
if ! command -v mkntfs >/dev/null; then
  pacman-key --init >/dev/null && pacman-key --populate archlinux >/dev/null
  # Desde 2026.11 mkntfs vive en ntfsprogs, separado de ntfs-3g.
  # Sin actualizar el núcleo: si no, los módulos del núcleo en marcha (ntfs3) desaparecen.
  pacman -Syu --noconfirm --needed --ignore linux ntfsprogs >/dev/null
fi
printf 'label: gpt\n,\n' | sfdisk -q /dev/vdc && udevadm settle
hash -r; mkntfs -Q -F /dev/vdc1 >/dev/null
mount -t ntfs3 /dev/vdc1 /mnt
mkdir -p /mnt/Windows/System32 '/mnt/Users/José Ficticio/Documents'
cp -R /var/tmp/ficticios/vacío /var/tmp/ficticios/ligero /var/tmp/ficticios/grande \
   '/var/tmp/ficticios/archivos pequeños' '/mnt/Users/José Ficticio/Documents/'
umount /mnt
mountpoint -q /srv/rescate || { mkfs.ext4 -q -F /dev/vdd && mkdir -p /srv/rescate && mount /dev/vdd /srv/rescate; }
forja-migrar detectar --json | tee /tmp/detectar.json
grep -q '"/dev/vdc1"' /tmp/detectar.json
forja-migrar rescatar --origen /dev/vdc1 --destino /srv/rescate/ntfs --json
forja-migrar verificar /srv/rescate/ntfs
(cd '/srv/rescate/ntfs/windows/José Ficticio/Documentos' && sha256sum --check --quiet /var/tmp/sumas)
hogar=$(mktemp -d /srv/rescate/hogar-win.XXXX)
HOME=$hogar forja-migrar importar /srv/rescate/ntfs
(cd "$hogar/Documentos" && sha256sum --check --quiet /var/tmp/sumas)
''',
    'red': r'''
nic() { ip -o link | awk -v mac="$1" '$0 ~ mac {sub(":", "", $2); print $2}'; }
a=$(nic 52:54:00:00:42:01); b=$(nic 52:54:00:00:42:02)
for n in "$a" "$b"; do
  printf '[Match]\nName=%s\n[Network]\nDHCP=ipv4\n[DHCPv4]\nRouteMetric=%s\n' "$n" "${n#eth}00" > "/etc/systemd/network/20-$n.network"
done
networkctl reload
for i in $(seq 30); do [ "$(ip -4 route show default | wc -l)" -ge 3 ] && break; sleep 1; done
ip -4 route show default
ip -4 route show default dev "$a" | grep -q default
ip -4 route show default dev "$b" | grep -q default
forja-red configurar "$a" "$b" --modo respaldo
ip -4 rule; ip -4 route show table 30100
ip -4 route show table 30100 | grep -q "dev $a"
ip -4 route show table 30100 | grep -q "dev $b"
ip link set "$a" down
# forja-red.timer puede tener el cerrojo: se reintenta como haría el usuario.
for i in $(seq 20); do forja-red sondear && break; sleep 1; done
ip -4 route show table 30100
ip -4 route show table 30100 | grep -q "dev $b"
! ip -4 route show table 30100 | grep -q "dev $a"
ip link set "$a" up
forja-red quitar
''',
}


def ejecutar(modo, casos, raiz_scratch):
    cache = raiz_scratch / 'forja-imagenes'
    imagenes = descargar(cache)
    faltan = [b for b in BINARIOS if not (RAIZ / b).is_file()]
    if faltan:
        raise RuntimeError(f'Faltan binarios release: {faltan}. Ejecuta ./construir.sh --solo-preparar')
    resultados = {}
    with tempfile.TemporaryDirectory(prefix='forja-e2e-sin-iso-', dir=raiz_scratch) as d:
        raiz = Path(d)
        print(f'Directorio temporal: {raiz}', flush=True)
        maquina = Vm(raiz, imagenes, modo)
        try:
            semilla_dir = raiz / 'semilla'
            semilla_dir.mkdir()
            with semilla(semilla_dir, (raiz / 'clave.pub').read_text()) as puerto:
                inicio = time.monotonic()
                maquina.arrancar(puerto)
                maquina.esperar()
                print(f'VM {modo} lista por SSH en {time.monotonic() - inicio:.1f} s', flush=True)
            datos = raiz / 'ficticios'
            generar(datos)
            subprocess.run(['bash', '-ec', ('find ligero grande "archivos pequeños" -type f -print0 | sort -z '
                                            '| xargs -0 sha256sum > ../sumas')], cwd=datos, check=True)
            maquina.ssh('sudo install -d -m755 /var/tmp/ficticios /usr/local/bin')
            for binario in BINARIOS:
                with (RAIZ / binario).open('rb') as f:
                    maquina.ssh(f'sudo install -m755 /dev/stdin /usr/local/bin/{Path(binario).name}', entrada=f)
            with (raiz / 'sumas').open('rb') as f:
                maquina.ssh('sudo tee /var/tmp/sumas >/dev/null', entrada=f)
            tar = subprocess.Popen(['tar', '-C', str(datos), '-cf', '-', '.'], stdout=subprocess.PIPE)
            maquina.ssh('sudo tar -C /var/tmp/ficticios -xpf -', entrada=tar.stdout)
            if tar.wait():
                raise RuntimeError('Falló el empaquetado de los datos ficticios')
            for caso in casos:
                guion = 'set -euxo pipefail\nexport PATH=/usr/local/bin:$PATH\n' + ESCENARIOS[caso]
                res = maquina.ssh('sudo bash -c ' + shlex.quote(guion) + ' 2>&1', check=False)
                registro = (res.stdout + res.stderr)[-6000:]
                print(f'--- {modo}/{caso} (salida {res.returncode}) ---\n{registro}', flush=True)
                resultados[caso] = res.returncode
                print(f'RESULTADO sin-iso {modo}/{caso}: {"OK" if res.returncode == 0 else "FALLO"}', flush=True)
        finally:
            maquina.detener()
    print(f'Limpieza confirmada: {not raiz.exists()}', flush=True)
    return resultados


def main(argv):
    import argparse

    p = argparse.ArgumentParser()
    p.add_argument('--modo', choices=('uefi', 'bios', 'ambos'), default='ambos')
    p.add_argument('--caso', action='append', choices=tuple(ESCENARIOS))
    o = p.parse_args(argv)
    scratch = Path(os.environ['JCODE_SCRATCH_DIR'])
    casos = tuple(dict.fromkeys(o.caso or ESCENARIOS))
    fallos = 0
    for modo in (('uefi', 'bios') if o.modo == 'ambos' else (o.modo,)):
        try:
            fallos += sum(1 for r in ejecutar(modo, casos, scratch).values() if r)
        except (RuntimeError, OSError, subprocess.SubprocessError) as e:
            print(f'BLOQUEADO {modo}: {e}', file=sys.stderr)
            fallos += 1
    return int(bool(fallos))


if __name__ == '__main__':
    signal.signal(signal.SIGTERM, lambda *_: sys.exit(143))
    sys.exit(main(sys.argv[1:]))
