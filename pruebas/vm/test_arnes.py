"""Pruebas del arnés sin QEMU ni privilegios. Los hijos simulan solo la consola."""

import os
import re
import signal
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

from ejecutar import esperar, esperar_login, muestras_sway, validar_cache, vm


class Consola(unittest.TestCase):
    def setUp(self):
        self.raiz = tempfile.TemporaryDirectory(dir=os.environ['JCODE_SCRATCH_DIR'])
        self.addCleanup(self.raiz.cleanup)
        self.registro = Path(self.raiz.name) / 'serie.log'

    def test_ram_sway_no_admite_series_parciales(self):
        muestra = b'FORJA-SWAY 312760 KiB 320.27 MB\r\n'
        with self.assertRaisesRegex(RuntimeError, 'incompleta'):
            muestras_sway(muestra * 2)
        ruido = b'mensaje systemd\r\n' * 500
        self.assertEqual(muestras_sway(ruido.join([muestra] * 3)), [312760] * 3)

    def test_cache_requiere_firmas_separadas(self):
        ruta = Path(self.raiz.name)
        with self.assertRaisesRegex(RuntimeError, 'No hay paquetes'):
            validar_cache(ruta)
        paquete = ruta / 'linux.pkg.tar.zst'
        paquete.touch()
        firma = ruta / 'linux.pkg.tar.zst.sig'
        with self.assertRaisesRegex(RuntimeError, 'Falta la firma'):
            validar_cache(ruta)
        firma.touch()
        with self.assertRaisesRegex(RuntimeError, 'Falta la firma'):
            validar_cache(ruta)
        firma.write_bytes(b'pacman comprueba el contenido')
        validar_cache(ruta)

    def test_marca_y_respuesta(self):
        programa = '''
import sys
print('Disco: ', end='', flush=True)
respuesta = sys.stdin.readline().strip()
print('FIN:' + ('0' if respuesta == '/dev/vda' else '1'), flush=True)
'''
        with vm([sys.executable, '-c', programa], self.registro) as (proc, log):
            fin = esperar(proc, log, re.compile(rb'FIN:(\d+)\n'), 3,
                          respuestas=((re.compile(rb'Disco: '), b'/dev/vda\n'),))
            self.assertEqual(fin[1], b'0')
        self.assertIn(b'FIN:0', self.registro.read_bytes())
        self.assertIsNotNone(proc.returncode)

    def test_fallo_finaliza_hijo(self):
        programa = 'import time; print("LISTO", flush=True); time.sleep(60)'
        with (self.assertRaisesRegex(RuntimeError, 'Tiempo agotado'),
              vm([sys.executable, '-c', programa], self.registro) as (proc, log)):
            esperar(proc, log, re.compile(b'LISTO'), 3)
            esperar(proc, log, re.compile(b'NO-EXISTE'), 0.1)
        self.assertEqual(proc.returncode, -signal.SIGTERM)
        with self.assertRaises(ProcessLookupError):
            os.kill(proc.pid, 0)

    def test_error_de_arranque_no_se_disfraza_de_exito(self):
        with (self.assertRaisesRegex(RuntimeError, 'cerró la consola'),
              vm([sys.executable, '-c', 'raise SystemExit(3)'], self.registro) as (proc, log)):
            esperar(proc, log, re.compile(b'FIN:0'), 2)
        self.assertEqual(proc.wait(), 3)

    def test_firstboot_no_cuenta_como_arranque_sin_intervencion(self):
        programa = 'print("Please configure the system!", flush=True); input()'
        with (self.assertRaisesRegex(RuntimeError, 'systemd-firstboot bloquea'),
              vm([sys.executable, '-c', programa], self.registro) as (proc, log)):
            esperar_login(proc, log, False, plazo=2)

    def test_diagnostico_solo_responde_al_prompt_reconocido(self):
        programa = '''
import sys
print('Forja Live (x86_64)', flush=True)
print('Please enter the new timezone name or number ("list" to list options, empty to skip): ', flush=True)
if sys.stdin.buffer.read(1) == b'\\r':
    print('[root@forja ~]# ', flush=True)
'''
        with vm([sys.executable, '-c', programa], self.registro) as (proc, log):
            esperar_login(proc, log, True, plazo=2)
        self.assertIn(b'[root@forja ~]# ', self.registro.read_bytes())

    def test_preflight_sin_scratch(self):
        env = os.environ.copy()
        env.pop('JCODE_SCRATCH_DIR')
        ruta = Path(__file__).resolve().parent.parent / 'vm-e2e.sh'
        resultado = subprocess.run([ruta, '--solo-datos'], capture_output=True, env=env, check=False)
        self.assertEqual(resultado.returncode, 2)
        self.assertIn(b'JCODE_SCRATCH_DIR', resultado.stderr)
