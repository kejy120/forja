"""Ensayo real del motor de particiones (reducir, reemplazar y manual) en QEMU.

Arch cloud arranca con discos qcow2 desechables sembrados dentro de la VM: Windows
ficticio en NTFS, Ubuntu ficticio en ext4, datos en btrfs, una partición a
reemplazar y un disco para la tabla manual. Los guiones se generan en el host con
`forja-install --simular` y solo se ejecuta su tramo de particionado. Tras cada
operación se comprueban las sumas SHA-256 de los datos ficticios. Todo vive en un
directorio temporal de $JCODE_SCRATCH_DIR que se borra al terminar.
"""

import os
import re
import shlex
import shutil
import subprocess
import sys
import tempfile
import tomllib
from pathlib import Path

from datos import generar
from sin_iso import RAIZ, Vm, descargar, overlay, semilla
from ejecutar import ovmf, qemu_ruta

INSTALADOR = RAIZ / 'instalador/target/debug/forja-install'
MIGRAR = RAIZ / 'herramientas/target/release/forja-migrar'
DISCOS = [('win', '40G'), ('ubu', '40G'), ('btr', '40G'), ('rem', '40G'), ('man', '40G'),
          ('usb', '20G')]
GIB = 1 << 30

PREPARAR = r'''
pacman-key --init >/dev/null && pacman-key --populate archlinux >/dev/null
pacman -Syu --noconfirm --needed --ignore linux ntfsprogs ntfs-3g btrfs-progs gptfdisk dosfstools parted >/dev/null
d=/var/tmp/ficticios
sembrar() { mkdir -p "$1"; cp -a "$d/ligero" "$d/grande" "$d/archivos pequeños" "$1/"; }
# vdb: Windows ficticio. ESP + NTFS.
printf 'label: gpt\nsize=300MiB,type=U\ntype=EBD0A0A2-B9E5-4433-87C0-68B6B72699C7\n' | sfdisk -q /dev/vdb
udevadm settle; mkfs.fat -F 32 /dev/vdb1 >/dev/null; mkntfs -Q -F -L Windows /dev/vdb2 >/dev/null
mount -t ntfs3 /dev/vdb2 /mnt; mkdir -p /mnt/Windows/System32; sembrar '/mnt/Users/José Ficticio/Documents'; umount /mnt
# vdc: Ubuntu ficticio en ext4.
printf 'label: gpt\ntype=L\n' | sfdisk -q /dev/vdc; udevadm settle; mkfs.ext4 -q -F /dev/vdc1
mount /dev/vdc1 /mnt; mkdir -p /mnt/etc; printf 'ID=ubuntu\nNAME=Ubuntu\n' > /mnt/etc/os-release; sembrar /mnt/home/forjaprueba; umount /mnt
# vdd: btrfs de un dispositivo.
printf 'label: gpt\ntype=L\n' | sfdisk -q /dev/vdd; udevadm settle; mkfs.btrfs -q -f /dev/vdd1
mount /dev/vdd1 /mnt; sembrar /mnt/datos; umount /mnt
# vde: dos ext4. Se reemplaza la primera y la segunda debe quedar intacta.
printf 'label: gpt\nsize=15GiB,type=L\nsize=15GiB,type=L\n' | sfdisk -q /dev/vde; udevadm settle
mkfs.ext4 -q -F /dev/vde1; mkfs.ext4 -q -F /dev/vde2
mount /dev/vde1 /mnt; mkdir -p /mnt/etc; printf 'ID=debian\n' > /mnt/etc/os-release; sembrar /mnt/home/viejo; umount /mnt
mount /dev/vde2 /mnt; sembrar /mnt/conservar; umount /mnt
# vdf: ESP existente, ext4 a eliminar y espacio libre.
printf 'label: gpt\nsize=512MiB,type=U\nsize=10GiB,type=L\n' | sfdisk -q /dev/vdf; udevadm settle
mkfs.fat -F 32 /dev/vdf1 >/dev/null; mkfs.ext4 -q -F /dev/vdf2
mount /dev/vdf1 /mnt; mkdir -p /mnt/EFI/Otro; echo arranque > /mnt/EFI/Otro/marca; umount /mnt
mkfs.ext4 -q -F /dev/vdg; mkdir -p /srv/rescate; mount /dev/vdg /srv/rescate
for p in vdb1 vdb2 vdc1 vdd1 vde1 vde2 vdf1 vdf2; do printf '%s %s\n' "$p" "$(blkid -p -s UUID -o value /dev/$p)"; done
'''

COMPROBAR = r'''
comprobar() {  # dispositivo tipo subcarpeta
    m=$(mktemp -d)
    case $2 in
        ntfs) ntfsfix --no-action "$1" >/dev/null; mount -t ntfs3 -o ro "$1" "$m" ;;
        ext4) e2fsck -fn "$1" >/dev/null; mount -o ro "$1" "$m" ;;
        btrfs) btrfs check --readonly "$1" >/dev/null 2>&1; mount -o ro "$1" "$m" ;;
    esac
    (cd "$m/$3" && sha256sum --check --quiet /var/tmp/sumas)
    umount "$m"; rmdir "$m"
    echo "DATOS_OK $1"
}
'''


class Banco(Vm):
    def __init__(self, raiz, imagenes):  # pylint: disable=super-init-not-called
        self.raiz = raiz
        self.clave = raiz / 'clave'
        subprocess.run(['ssh-keygen', '-q', '-t', 'ed25519', '-N', '', '-f', str(self.clave)], check=True)
        from sin_iso import puerto_libre
        self.puerto = puerto_libre()
        self.modo = 'uefi'
        overlay(imagenes['arch.qcow2'], raiz / 'arch.qcow2', '24G')
        for nombre, tam in DISCOS:
            subprocess.run(['qemu-img', 'create', '-q', '-f', 'qcow2', str(raiz / f'{nombre}.qcow2'), tam],
                           check=True)
        self.proc = None

    def arrancar(self, puerto_semilla):
        codigo, variables = ovmf()
        shutil.copyfile(variables, self.raiz / 'vars.fd')
        args = ['qemu-system-x86_64', '-machine', 'q35,accel=kvm', '-cpu', 'host', '-m', '3072', '-smp', '2',
                '-display', 'none', '-monitor', 'none', '-serial', f'file:{self.raiz / "serie.log"}',
                '-smbios', f'type=1,serial=ds=nocloud;s=http://10.0.2.2:{puerto_semilla}/',
                '-drive', f'if=pflash,format=raw,readonly=on,file={qemu_ruta(codigo)}',
                '-drive', f'if=pflash,format=raw,file={qemu_ruta(self.raiz / "vars.fd")}']
        for disco in ['arch'] + [n for n, _ in DISCOS]:
            args += ['-drive', f'if=virtio,format=qcow2,file={qemu_ruta(self.raiz / f"{disco}.qcow2")}']
        args += ['-netdev', f'user,id=n0,hostfwd=tcp:127.0.0.1:{self.puerto}-:22',
                 '-device', 'virtio-net-pci,netdev=n0']
        self.proc = subprocess.Popen(args, start_new_session=True)


def toml_valor(v):
    if isinstance(v, bool):
        return 'true' if v else 'false'
    if isinstance(v, int):
        return str(v)
    if isinstance(v, str):
        return '"' + v.replace('\\', '\\\\').replace('"', '\\"') + '"'
    return '[' + ', '.join(toml_valor(x) for x in v) + ']'


def guion(base, raiz, **cambios):
    c = dict(base, perfiles=[], **cambios)
    manual = c.pop('manual', [])
    texto = ''.join(f'{k} = {toml_valor(v)}\n' for k, v in c.items())
    for parte in manual:
        texto += '[[manual]]\n' + ''.join(f'{k} = {toml_valor(v)}\n' for k, v in parte.items())
    ruta = raiz / 'forja.toml'
    ruta.write_text(texto)
    res = subprocess.run([str(INSTALADOR), '--respuestas', str(ruta), '--simular'], capture_output=True,
                         text=True, check=False)
    if res.returncode:
        raise RuntimeError(f'Plan rechazado: {res.stdout[-400:]} {res.stderr[-800:]}')
    inicio = res.stdout.index('export LC_ALL=C\nforja_falla')
    fin = res.stdout.index('forja_boot=', inicio)
    fin = res.stdout.index('\n', fin)
    return res.stdout[inicio:fin] + '\n'


def principal():
    scratch = Path(os.environ['JCODE_SCRATCH_DIR'])
    imagenes = descargar(scratch / 'forja-imagenes')
    for binario in (INSTALADOR, MIGRAR):
        if not binario.is_file():
            raise RuntimeError(f'Falta {binario}')
    base = tomllib.loads((RAIZ / 'instalador/forja.ejemplo.toml').read_text())
    fallos = []
    with tempfile.TemporaryDirectory(prefix='forja-particiones-', dir=scratch) as d:
        raiz = Path(d)
        vm = Banco(raiz, imagenes)
        try:
            (raiz / 'semilla').mkdir()
            with semilla(raiz / 'semilla', (raiz / 'clave.pub').read_text()) as puerto:
                vm.arrancar(puerto)
                vm.esperar()
            datos = raiz / 'ficticios'
            generar(datos, grande=False)
            subprocess.run(['bash', '-ec', 'find ligero grande "archivos pequeños" -type f -print0 | sort -z '
                            '| xargs -0 sha256sum > ../sumas'], cwd=datos, check=True)
            vm.ssh('sudo install -d -m755 /var/tmp/ficticios /usr/local/bin')
            with MIGRAR.open('rb') as f:
                vm.ssh('sudo install -m755 /dev/stdin /usr/local/bin/forja-migrar', entrada=f)
            with (raiz / 'sumas').open('rb') as f:
                vm.ssh('sudo tee /var/tmp/sumas >/dev/null', entrada=f)
            tar = subprocess.Popen(['tar', '-C', str(datos), '-cf', '-', '.'], stdout=subprocess.PIPE)
            vm.ssh('sudo tar -C /var/tmp/ficticios -xpf -', entrada=tar.stdout)
            tar.wait()

            def raiz_vm(texto, check=False):
                r = vm.ssh('sudo bash -c ' + shlex.quote('set -euo pipefail\nexport PATH=/usr/local/bin:$PATH\n'
                                                       + COMPROBAR + texto) + ' 2>&1', check=False)
                salida = r.stdout + r.stderr
                if check and r.returncode:
                    raise RuntimeError(salida[-3000:])
                return r.returncode, salida

            _, salida = raiz_vm(PREPARAR, check=True)
            uuid = dict(re.findall(r'^(vd[a-z]\d) (\S+)$', salida, re.M))
            print('UUID sembrados:', uuid, flush=True)
            _, salida = raiz_vm('comprobar /dev/vdb2 ntfs "Users/José Ficticio/Documents"\n'
                                'comprobar /dev/vdc1 ext4 home/forjaprueba\ncomprobar /dev/vdd1 btrfs datos\n'
                                'comprobar /dev/vde2 ext4 conservar', check=True)
            print(salida, flush=True)

            def caso(nombre, script, despues, espera_fallo=False, disco=None):
                antes = f'sfdisk -d {disco} | sha256sum > /tmp/tabla\n' if disco else ''
                igual = (f'\nsfdisk -d {disco} | sha256sum --check --quiet /tmp/tabla && echo TABLA_INTACTA'
                         if disco else '')
                ejecutar = (f"cat > /tmp/g.sh <<'FORJA_FIN_GUION'\n{script}\nFORJA_FIN_GUION\n"
                            'r=0; bash -euo pipefail /tmp/g.sh || r=$?\necho "SALIDA_GUION=$r"\n')
                codigo, salida = raiz_vm(antes + ejecutar + despues + igual)
                salida = re.sub(r'^.*percent completed\n', '', salida, flags=re.M)
                fallo = 'SALIDA_GUION=0' not in salida
                ok = codigo == 0 and fallo == espera_fallo and (
                    not espera_fallo or 'No se modificó el disco' in salida)
                print(f'--- {nombre}: {"OK" if ok else "FALLO"} ---\n{salida[-2500:]}', flush=True)
                if not ok:
                    fallos.append(nombre)

            rescate = 'forja-migrar rescatar --origen {o} --destino /srv/rescate/{n} >/dev/null && forja-migrar verificar /srv/rescate/{n}\n'
            for nombre, dev, tipo, sub, disco in [
                ('ntfs', 'vdb2', 'ntfs', 'Users/José Ficticio/Documents', '/dev/vdb'),
                ('ext4', 'vdc1', 'ext4', 'home/forjaprueba', '/dev/vdc'),
                ('btrfs', 'vdd1', 'btrfs', 'datos', '/dev/vdd'),
            ]:
                comun = dict(disco=disco, estrategia='al_lado', sistema_previo=f'/dev/{dev}',
                             sistema_uuid=uuid[dev], encoger=f'/dev/{dev}', rescatar_origen=f'/dev/{dev}',
                             rescatar_destino=f'/srv/rescate/{nombre}')
                # Más de lo que cabe: debe abortar sin cambiar nada.
                g = guion(base, raiz, encoger_gib=39, **comun)
                caso(f'{nombre} sin espacio', g, f'comprobar /dev/{dev} {tipo} "{sub}"', True, disco)
                g = guion(base, raiz, encoger_gib=20, **dict(comun, sistema_uuid='0000-0000'))
                caso(f'{nombre} UUID cambiado', g, f'comprobar /dev/{dev} {tipo} "{sub}"', True, disco)
                g = guion(base, raiz, encoger_gib=20, **comun)
                pre = '' if tipo == 'btrfs' else rescate.format(o=f'/dev/{dev}', n=nombre)
                caso(f'{nombre} reducir 20 GiB', pre + g + 'echo "$forja_boot $forja_raiz" > /tmp/nuevas',
                     f'comprobar /dev/{dev} {tipo} "{sub}"\nread b r < /tmp/nuevas\n'
                     f'(( $(blockdev --getsize64 /dev/{dev}) <= 20 * {GIB} ))\n'
                     '[[ $(lsblk -no PARTTYPE "$b") == c12a7328-f81f-11d2-ba4b-00a0c93ec93b ]]\n'
                     f'(( $(blockdev --getsize64 "$r") >= 18 * {GIB} ))\nsgdisk -v {disco} | grep -q "No problems found"\n'
                     'echo NUEVAS_OK')

            g = guion(base, raiz, disco='/dev/vde', estrategia='reemplazar', sistema_previo='/dev/vde1',
                      sistema_uuid=uuid['vde1'], rescatar_origen='/dev/vde1', rescatar_destino='/srv/rescate/rem')
            caso('reemplazar', rescate.format(o='/dev/vde1', n='rem') + g,
                 '[[ ! -e /dev/vde1 || $(blkid -p -s UUID -o value /dev/vde1) != ' + uuid['vde1'] + ' ]]\n'
                 'comprobar /dev/vde2 ext4 conservar\n[[ $(blkid -p -s UUID -o value /dev/vde2) == '
                 + uuid['vde2'] + ' ]] && echo VECINA_OK')

            manual = [
                dict(ruta='/dev/vdf1', uuid=uuid['vdf1'], montaje='/boot', fs='vfat'),
                dict(ruta='/dev/vdf2', uuid=uuid['vdf2'], quitar=True),
                dict(gib=12, montaje='/', formato=True, fs='ext4'),
                dict(gib=6, montaje='/home', formato=True, fs='btrfs'),
            ]
            g = guion(base, raiz, disco='/dev/vdf', estrategia='manual', manual=manual,
                      rescatar_origen='/dev/vdf2', rescatar_destino='/srv/rescate/man')
            caso('manual', g + 'echo "$forja_boot $forja_raiz" > /tmp/nuevas',
                 'read b r < /tmp/nuevas\n[[ $b == /dev/vdf1 ]]\nm=$(mktemp -d); mount -o ro /dev/vdf1 $m; '
                 'grep -q arranque $m/EFI/Otro/marca; umount $m\n'
                 f'(( $(blockdev --getsize64 "$r") == 12 * {GIB} ))\n'
                 'lsblk -nro FSTYPE /dev/vdf | grep -qx btrfs\n'
                 '[[ $(blkid -p -s UUID -o value /dev/vdf2 2>/dev/null) != ' + uuid['vdf2'] + ' ]] && echo MANUAL_OK')
        finally:
            vm.detener()
    print(f'Limpieza confirmada: {not Path(d).exists()}', flush=True)
    print('RESULTADO particiones:', 'OK' if not fallos else f'FALLOS {fallos}', flush=True)
    return int(bool(fallos))


if __name__ == '__main__':
    sys.exit(principal())
