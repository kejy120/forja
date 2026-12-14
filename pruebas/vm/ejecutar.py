"""Orquesta consolas serie y discos desechables. Nunca pasa discos del host."""

import argparse
import contextlib
import os
import re
import secrets
import selectors
import shutil
import signal
import subprocess
import sys
import tempfile
import time
from pathlib import Path

from datos import generar, guardar

CASOS = ('arranque', 'instalacion', 'ubuntu', 'ntfs', 'archivo', 'envio', 'red', 'tweaks', 'apps', 'motor')
AQUI = Path(__file__).resolve().parent


def ovmf():
    opciones = [('/usr/share/edk2/x64', 'OVMF_CODE.4m.fd', 'OVMF_VARS.4m.fd'),
                ('/usr/share/OVMF', 'OVMF_CODE_4M.fd', 'OVMF_VARS_4M.fd'),
                ('/usr/share/edk2/ovmf', 'OVMF_CODE.fd', 'OVMF_VARS.fd'),
                ('/usr/share/OVMF', 'OVMF_CODE.fd', 'OVMF_VARS.fd')]
    for directorio, codigo, variables in opciones:
        par = Path(directorio) / codigo, Path(directorio) / variables
        if all(p.is_file() for p in par):
            return par
    raise RuntimeError('Falta un par OVMF CODE/VARS compatible')


def qemu_ruta(ruta):
    return str(ruta).replace(',', ',,')


def muestras_sway(registro):
    muestras = [int(x) for x in re.findall(rb'FORJA-SWAY (\d+) KiB', registro)]
    if len(muestras) != 3 or min(muestras) <= 0:
        raise RuntimeError('Serie de RAM de Sway incompleta o inválida')
    return muestras


def validar_cache(ruta):
    paquetes = list(ruta.glob('*.pkg.tar.zst'))
    if not paquetes:
        raise RuntimeError('No hay paquetes en la caché de pacman')
    for paquete in paquetes:
        firma = paquete.with_suffix('.zst.sig')
        if not firma.is_file() or not firma.stat().st_size:
            raise RuntimeError(f'Falta la firma de caché: {firma.name}')


@contextlib.contextmanager
def vm(args, consola):
    with consola.open('wb', buffering=0) as registro:
        proc = subprocess.Popen(args, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                stderr=subprocess.STDOUT, start_new_session=True, bufsize=0)
        try:
            yield proc, registro
        finally:
            if proc.poll() is None:
                with contextlib.suppress(ProcessLookupError):
                    os.killpg(proc.pid, signal.SIGTERM)
                try:
                    proc.wait(8)
                except subprocess.TimeoutExpired:
                    with contextlib.suppress(ProcessLookupError):
                        os.killpg(proc.pid, signal.SIGKILL)
                    proc.wait()
            proc.stdin.close()
            proc.stdout.close()


def esperar(proc, registro, patron, segundos, comando=None, respuestas=()):
    limite = time.monotonic() + segundos
    siguiente = time.monotonic() + 3
    cola = b''
    with selectors.DefaultSelector() as lector:
        lector.register(proc.stdout, selectors.EVENT_READ)
        while time.monotonic() < limite:
            if comando and time.monotonic() >= siguiente:
                proc.stdin.write(comando)
                siguiente = time.monotonic() + 6
            if not lector.select(0.25):
                continue
            datos = os.read(proc.stdout.fileno(), 65536)
            if not datos:
                raise RuntimeError(f'QEMU cerró la consola (código {proc.poll()})')
            registro.write(datos)
            cola = (cola + datos)[-131072:]
            if hallado := patron.search(cola):
                return hallado
            for pregunta, respuesta in respuestas:
                if hallado := pregunta.search(cola):
                    proc.stdin.write(respuesta)
                    cola = cola[hallado.end():]
                    break
        raise RuntimeError(f'Tiempo agotado tras {segundos} s esperando la consola')


def esperar_login(proc, registro, omitir_firstboot, plazo=180):
    login = rb'login: root \(automatic login\)|root@forja[^\r\n]*# '
    firstboot = rb'Please configure the system!'
    if not omitir_firstboot:
        res = esperar(proc, registro, re.compile(login + rb'|(' + firstboot + rb')'), plazo)
        if res[1]:
            raise RuntimeError('systemd-firstboot bloquea el arranque live sin intervención')
        return
    respuestas = ((re.compile(rb'Please enter the new (?:timezone|keymap).*?empty to skip[^\r\n]*:'), b'\r'),
                  (re.compile(rb'Please enter the new root password[^\r\n]*:'), b'\r'))
    esperar(proc, registro, re.compile(login), plazo, respuestas=respuestas)


def unidad(ruta):
    return ['-drive', f'if=virtio,format=qcow2,file={qemu_ruta(ruta)}']


def disco(ruta, tam):
    subprocess.run(['qemu-img', 'create', '-q', '-f', 'qcow2', str(ruta), tam], check=True)
    return unidad(ruta)


def caso(iso, raiz, modo, nombre, comun, memoria, plazo, intercambio=None, enlace=None,
         al_terminar=None, omitir_firstboot=False, cache=None, sesiones=False):
    carpeta = raiz / f'{modo}-{nombre}'
    carpeta.mkdir()
    args = ['qemu-system-x86_64', '-machine', 'q35,accel=kvm', '-cpu', 'host',
            '-m', str(memoria), '-smp', '2', '-display', 'none', '-monitor', 'none',
            '-serial', 'stdio', '-no-reboot', '-nic', 'none']
    if modo == 'uefi':
        codigo, variables = ovmf()
        copia = carpeta / 'vars.fd'
        shutil.copyfile(variables, copia)
        for ruta, solo in [(codigo, ',readonly=on'), (copia, '')]:
            args += ['-drive', f'if=pflash,format=raw,file={qemu_ruta(ruta)}{solo}']
    instalado = args.copy()
    args += ['-boot', 'order=d',
             '-drive', f'if=ide,media=cdrom,readonly=on,format=raw,file={qemu_ruta(iso)}',
             '-virtfs', f'local,path={qemu_ruta(comun)},mount_tag=forja_pruebas,security_model=none,readonly=on',
             # Hardware tipo portátil: fuerza la carga de módulos reales desde el initramfs.
             '-vga', 'std', '-device', 'intel-hda', '-device', 'hda-duplex',
             '-device', 'qemu-xhci,id=portatil', '-device', 'usb-tablet,bus=portatil.0', '-device', 'e1000e']
    if nombre in ('instalacion', 'ubuntu', 'ntfs'):
        args += disco(carpeta / 'origen.qcow2', '32G' if nombre == 'instalacion' else '6G')
    if nombre == 'instalacion':
        if cache:
            args += ['-virtfs', f'local,path={qemu_ruta(cache)},mount_tag=forja_cache,security_model=none,readonly=on']
        usb = carpeta / 'rescate-usb.qcow2'
        disco(usb, '1G')
        args += ['-device', 'qemu-xhci', '-drive', f'if=none,id=rescate,format=qcow2,file={qemu_ruta(usb)}',
                 '-device', 'usb-storage,drive=rescate']
    if nombre in ('ubuntu', 'ntfs'):
        args += disco(carpeta / 'rescate.qcow2', '6G')
    if intercambio:
        args += unidad(intercambio)
    if nombre in ('receptor', 'emisor'):
        args += disco(carpeta / 'datos.qcow2', '10G')
        server = 'on' if nombre == 'receptor' else 'off'
        args += ['-netdev', f'stream,id=privada,server={server},addr.type=unix,addr.path={qemu_ruta(enlace)}',
                 '-device', 'virtio-net-pci,netdev=privada']
    if nombre in ('red', 'instalacion', 'apps'):
        redes = ['user,id=nic0,net=10.0.2.0/24']
        if nombre == 'red':
            redes.append('user,id=nic1,net=10.0.3.0/24')
        for i, red in enumerate(redes):
            args += ['-netdev', red, '-device', f'virtio-net-pci,netdev=nic{i},mac=52:54:00:00:42:{i:02x}']
    token = secrets.token_hex(12)
    salida = carpeta / 'serie.log'
    primer_arranque = carpeta / 'primer-arranque.log'
    inicio = time.monotonic()
    try:
        with vm(args, salida) as (proc, log):
            # El token no aparece contiguo en el comando, para no aceptar su eco.
            huella = f"'{token[:12]}' '{token[12:]}'"
            saludo = f"test -d /run && printf '\\n%s%s-LIVE\\n' {huella}\r".encode()
            esperar_login(proc, log, omitir_firstboot)
            esperar(proc, log, re.compile(f'{token}-LIVE\\r?\\n'.encode()), 30, saludo)
            print(f'  consola live disponible en {time.monotonic() - inicio:.2f} s', flush=True)
            orden = (f"mkdir -p /run/forja-e2e && mount -t 9p -o trans=virtio,ro,version=9p2000.L "
                     f"forja_pruebas /run/forja-e2e && bash /run/forja-e2e/invitado.sh {nombre} {modo}; "
                     f"printf '\\n%s%s-FIN:%s\\n' {huella} \"$?\"\r")
            proc.stdin.write(orden.encode())
            respuestas = ()
            if nombre == 'instalacion':
                contrasena = (secrets.token_urlsafe(24) + '\r').encode()
                respuestas = ((re.compile(rb'Escribe la ruta completa del disco \(/dev/vda\): '), b'/dev/vda\r'),
                              (re.compile(rb'(?:Retype|New|new) (?:new )?password:'), contrasena))
            res = esperar(proc, log, re.compile(f'{token}-FIN:(\\d+)\\r?\\n'.encode()), plazo,
                          respuestas=respuestas)
            estado = int(res[1])
            if estado == 0 and al_terminar:
                estado = al_terminar()
        if estado == 0 and nombre == 'instalacion':
            inicio = time.monotonic()
            motores = ('sway', 'niri', 'i3', 'labwc', 'openbox', 'xfce') if sesiones else ('base',)
            for motor in motores:
                with vm(instalado + ['-boot', 'order=c', '-vga', 'virtio'] + unidad(carpeta / 'origen.qcow2'),
                        primer_arranque) as (proc, log):
                    marca = re.compile(fr'FORJA-INSTALADA-MULTIUSER {motor}:(\d+)\r?\n'.encode())
                    resultado = int(esperar(proc, log, marca, 255)[1])
                    estado = estado or resultado
                    print(f'Sesión {motor}: {resultado}', flush=True)
                    if sesiones:
                        registro = primer_arranque.read_bytes()
                        if motor == 'sway' and not resultado:
                            muestras = muestras_sway(registro)
                            maximo = max(muestras) * 1024 / 1_000_000
                            print(f'Sway: {muestras} KiB. Máximo: {maximo:.2f} MB', flush=True)
                            if maximo > 500:
                                estado = 1
                        print(registro[-5000:].decode(errors='replace'), flush=True)
            print(f'  tiempo total de arranques del disco: {time.monotonic() - inicio:.2f} s', flush=True)
        return estado
    finally:
        for ruta in (salida, primer_arranque):
            if ruta.exists():
                with ruta.open('rb') as log:
                    log.seek(max(0, ruta.stat().st_size - 4500))
                    print(log.read().decode(errors='replace'), flush=True)


def prueba_datos(raiz):
    arbol = raiz / 'ficticios'
    generar(arbol)
    manifiesto = raiz / 'inventario.json'
    guardar(arbol, manifiesto)
    verificador = [sys.executable, str(AQUI / 'datos.py'), str(arbol), str(manifiesto)]
    subprocess.run(verificador, check=True)
    assert (arbol / 'ligero/Vídeo de prueba.bin').stat().st_size == 100 * 1024 ** 2
    assert (arbol / 'grande/Vídeo de prueba.bin').stat().st_size == 2048 * 1024 ** 2
    assert len(list((arbol / 'archivos pequeños').iterdir())) == 3000
    (arbol / 'archivos pequeños/nota 0000.txt').write_text('alterado', encoding='utf-8')
    if subprocess.run(verificador, check=False).returncode == 0:
        raise RuntimeError('El verificador no detectó la alteración')
    print('Datos ficticios: tamaños, contenido y rechazo de alteración verificados.')


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--iso', type=Path, help='ISO a probar (por defecto busca una sola en out/)')
    parser.add_argument('--modo', choices=('uefi', 'bios', 'ambos'), default='ambos')
    parser.add_argument('--caso', action='append', choices=CASOS)
    parser.add_argument('--cache', type=Path, help='Directorio de paquetes pacman de solo lectura')
    parser.add_argument('--sesiones', action='store_true', help='Arranca seis sesiones gráficas tras instalar')
    parser.add_argument('--solo-datos', action='store_true', help='Verifica el generador sin QEMU')
    parser.add_argument('--plazo', type=int, default=3600, help='Límite por escenario en segundos')
    parser.add_argument('--omitir-firstboot', action='store_true',
                        help='Solo diagnóstico: contesta a los prompts de firstboot en una ISO antigua')
    opts = parser.parse_args()
    raiz = None
    try:
        if not (scratch := os.environ.get('JCODE_SCRATCH_DIR')):
            raise RuntimeError('Define JCODE_SCRATCH_DIR para discos y datos desechables')
        modos = ('uefi', 'bios') if opts.modo == 'ambos' else (opts.modo,)
        casos = tuple(dict.fromkeys(opts.caso or CASOS))
        if not opts.solo_datos:
            isos = [opts.iso] if opts.iso else sorted(Path('out').glob('*.iso'))
            faltan = [x for x in ('qemu-system-x86_64', 'qemu-img') if not shutil.which(x)]
            if len(isos) != 1 or not isos[0].is_file() or not isos[0].stat().st_size:
                faltan.append('exactamente una ISO no vacía')
            if not os.access('/dev/kvm', os.R_OK | os.W_OK):
                faltan.append('/dev/kvm accesible')
            if faltan:
                raise RuntimeError('Requisitos ausentes: ' + ', '.join(faltan))
            iso = isos[0].resolve()
            if 'uefi' in modos:
                ovmf()
        with tempfile.TemporaryDirectory(prefix='forja-e2e-', dir=scratch) as directorio:
            raiz = Path(directorio).resolve()
            print(f'Directorio temporal: {raiz}', flush=True)
            if opts.solo_datos:
                prueba_datos(raiz)
                return 0
            comun = raiz / 'invitado'
            comun.mkdir()
            shutil.copyfile(AQUI / 'invitado.sh', comun / 'invitado.sh')
            shutil.copyfile(AQUI / 'ram.sh', comun / 'ram.sh')
            if opts.cache:
                validar_cache(opts.cache)
                (comun / 'cache').touch()
            if opts.sesiones:
                shutil.copyfile(AQUI / 'sesiones.sh', comun / 'sesiones.sh')
            shutil.copyfile('instalador/forja.ejemplo.toml', comun / 'forja.toml')
            if set(casos) & {'ubuntu', 'ntfs', 'archivo', 'envio'}:
                generar(comun / 'ficticios')
                with (comun / 'sumas').open('wb') as sumas:
                    subprocess.run(['bash', '-ec', 'find ligero grande "archivos pequeños" -type f -print0 | sort -z | xargs -0 sha256sum'],
                                   cwd=comun / 'ficticios', stdout=sumas, check=True)
            fallos = int(iso.stat().st_size > 1536 * 1024 ** 2)
            print(f'ISO: {iso.stat().st_size} bytes (límite: 1,5 GiB)', flush=True)
            if opts.omitir_firstboot:
                print('Diagnóstico: la consola puede omitir prompts de firstboot.', flush=True)
            for modo in modos:
                for nombre in casos:
                    print(f'=== {modo}/{nombre} ===', flush=True)
                    try:
                        def vm_caso(nombre_vm, firmware=modo, **extras):
                            return caso(iso, raiz, firmware, nombre_vm, comun, 2048, opts.plazo,
                                        omitir_firstboot=opts.omitir_firstboot, cache=opts.cache,
                                        sesiones=opts.sesiones, **extras)

                        if nombre == 'archivo':
                            intercambio = raiz / f'archivo-{modo}.qcow2'
                            disco(intercambio, '12G')
                            estado = vm_caso('exportar', intercambio=intercambio)
                            if estado == 0:
                                estado = vm_caso('importar', intercambio=intercambio)
                        elif nombre == 'envio':
                            if not shutil.which('ssh-keygen'):
                                print('Falta ssh-keygen en el host', file=sys.stderr)
                                estado = 77
                            else:
                                for clave in ('cliente', 'servidor'):
                                    ruta = comun / clave
                                    if not ruta.exists():
                                        subprocess.run(['ssh-keygen', '-q', '-t', 'ed25519', '-N', '', '-f', str(ruta)], check=True)
                                enlace = raiz / f'{modo}.sock'
                                estado = vm_caso('receptor', enlace=enlace,
                                                 al_terminar=lambda ruta=enlace: vm_caso('emisor', enlace=ruta))
                        else:
                            estado = vm_caso(nombre)
                    except (RuntimeError, OSError, subprocess.SubprocessError) as error:
                        print(error, file=sys.stderr)
                        estado = 1
                    print(f'RESULTADO {modo}/{nombre}: {"OK" if estado == 0 else "BLOQUEADO" if estado == 77 else "FALLO"}', flush=True)
                    fallos += estado != 0
            return int(bool(fallos))
    except (RuntimeError, OSError, subprocess.SubprocessError) as error:
        print(f'BLOQUEADO: {error}', file=sys.stderr)
        return 2
    except KeyboardInterrupt:
        return 130
    finally:
        if raiz and not raiz.exists():
            print(f'Limpieza confirmada: {raiz}', flush=True)


def interrumpir(_senal, _marco):
    raise KeyboardInterrupt


if __name__ == '__main__':
    signal.signal(signal.SIGTERM, interrumpir)
    sys.exit(main())
