# Adaptador Gio embebido. Nunca compone órdenes de shell con datos del monitor.
import json
import sys
from gi.repository import Gio, GLib

bus = Gio.bus_get_sync(Gio.BusType.SESSION, None)
name = 'org.gnome.Mutter.DisplayConfig'

def call(method, arguments=None):
    return bus.call_sync(name, '/' + name.replace('.', '/'), name, method,
                         arguments, None, Gio.DBusCallFlags.NONE, 3000, None).unpack()

serial, monitors, logical, properties = call('GetCurrentState')
current = {}
for (output, *_), modes, _ in monitors:
    for mode in modes:
        if mode[-1].get('is-current'):
            current[output] = mode[:4]
if len(sys.argv) == 1:
    print(json.dumps(current))
    sys.exit()

target, width, height, rate = sys.argv[1:]
if target not in current:
    sys.exit('Salida inactiva')
choices = [m for (output, *_), modes, _ in monitors if output == target
           for m in modes if m[1:3] == (int(width), int(height))
           and abs(m[3] - float(rate)) < 0.5]
if not choices:
    sys.exit('Mutter exige un modo anunciado. Usa forja-pantalla edid.')
current[target] = min(choices, key=lambda m: abs(m[3] - float(rate)))
layout = [(x, y, scale, transform, primary,
           [(out, current[out][0], {}) for out, *_ in members])
          for x, y, scale, transform, primary, members, _ in logical]
options = {}
if properties.get('supports-changing-layout-mode'):
    options['layout-mode'] = GLib.Variant('u', properties['layout-mode'])
call('ApplyMonitorsConfig', GLib.Variant('(uua(iiduba(ssa{sv}))a{sv})',
                                         (serial, 1, layout, options)))
