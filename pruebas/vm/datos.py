"""Datos inventados y verificación independiente del producto."""
import hashlib
import json
import os
import stat
from pathlib import Path

MIB = 1024 ** 2


def inventario(raiz):
    resultado = {}
    for ruta in sorted(raiz.rglob('*')):
        modo = ruta.lstat().st_mode
        nombre = ruta.relative_to(raiz).as_posix()
        if stat.S_ISLNK(modo):
            resultado[nombre] = ['enlace', os.readlink(ruta)]
        elif stat.S_ISDIR(modo):
            resultado[nombre] = ['directorio', stat.S_IMODE(modo)]
        elif stat.S_ISREG(modo):
            with ruta.open('rb') as flujo:
                resultado[nombre] = ['archivo', stat.S_IMODE(modo), ruta.stat().st_size,
                                     hashlib.file_digest(flujo, 'sha256').hexdigest()]
        else:
            raise ValueError(f'Tipo inesperado: {ruta}')
    return resultado


def generar(raiz, grande=True):
    raiz.mkdir()
    (raiz / 'vacío').mkdir()
    for carpeta, cantidad in [('ligero', 100), ('grande', 2048 if grande else 2)]:
        destino = raiz / carpeta
        destino.mkdir()
        # Bloque repetible no nulo. Se escriben bytes reales, sin archivos dispersos.
        bloque = hashlib.shake_256(carpeta.encode()).digest(MIB)
        with (destino / 'Vídeo de prueba.bin').open('wb') as flujo:
            for _ in range(cantidad):
                flujo.write(bloque)
    pequenos = raiz / 'archivos pequeños'
    pequenos.mkdir()
    for i in range(3000):
        (pequenos / f'nota {i:04}.txt').write_text(f'Dato ficticio {i}\n', encoding='utf-8')
    (raiz / 'acceso a vídeo').symlink_to('ligero/Vídeo de prueba.bin')
    (raiz / 'enlace roto').symlink_to('archivo inexistente')
    compartido = raiz / 'compartido'
    compartido.mkdir()
    compartido.chmod(0o3770)
    ssh = raiz / '.ssh'
    ssh.mkdir(mode=0o700)
    clave = ssh / 'id_ed25519'
    clave.write_text('FICTICIA PARA PRUEBAS. NO ES UNA CLAVE SSH.\n', encoding='utf-8')
    clave.chmod(0o600)
    (ssh / 'id_ed25519.pub').write_text('ssh-ed25519 NO_ES_BASE64 forja-ficticia\n', encoding='utf-8')


def guardar(raiz, destino):
    destino.write_text(json.dumps(inventario(raiz), ensure_ascii=False), encoding='utf-8')


if __name__ == '__main__':
    import sys

    esperado = json.loads(Path(sys.argv[2]).read_text(encoding='utf-8'))
    obtenido = inventario(Path(sys.argv[1]))
    cambios = sorted(k for k in esperado.keys() | obtenido.keys() if esperado.get(k) != obtenido.get(k))
    if cambios:
        sys.exit(f'Inventario distinto: {len(cambios)} entradas, primeras: {cambios[:8]}')
    print(f'Inventario verificado: {len(esperado)} entradas')
