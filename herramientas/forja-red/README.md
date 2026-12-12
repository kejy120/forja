# forja-red

CLI IPv4 sin dependencias de Rust. Necesita `iproute2`, `iputils` y systemd.
NetworkManager u otro gestor debe mantener en la tabla `main` una ruta
`default via ... dev ...` por enlace. `estado` muestra esas salidas y el
estado local de cada dispositivo, sin enviar tráfico.

```sh
forja-red estado
forja-red configurar eth0:3 wlan0:1 --simular
sudo forja-red configurar --todas
sudo forja-red configurar eth0 wlan0 --modo respaldo
sudo forja-red configurar eth0 wlan0 --modo mptcp
sudo forja-red quitar
```

- **balanceo** (predeterminado): ECMP por flujo, pesos de 1 a 256. No suma
  automáticamente las velocidades en una sola descarga.
- **respaldo**: la primera interfaz tiene la métrica más baja. Con `--todas`
  se sigue el orden de las rutas detectadas en cada sondeo.
- **mptcp**: instala endpoints `subflow` y solicita `mptcpd.service` desde
  el sondeo. Requiere MPTCP habilitado, gestor de rutas del núcleo compatible,
  límites de subflujos suficientes y soporte de la aplicación y el servidor.
  No se modifican parámetros globales ni se detiene un demonio compartido.

Se reservan las tablas 30100 a 30132, prioridades 30000 a 30099 e IDs
MPTCP 200 a 231. No usar si otra herramienta ocupa esos rangos. Se conservan
las rutas específicas de `main`. Comprueba las políticas de VPN antes de usarlo.

`forja-red.timer` ejecuta `sondear` al arrancar y 30 segundos tras cada pasada.
Comprueba por interfaz si responde 1.1.1.1 o 9.9.9.9 por ICMP. Las redes que
bloquean ambos destinos se consideran caídas. Si no queda ninguna salida sana,
se retiran las reglas propias y vuelve a decidir el gestor de red normal.
`quitar` desactiva el temporizador y elimina las entradas registradas en
`/run/forja-red/activo`, la configuración y las unidades de Forja.

## Pruebas sin red

`--raiz DIR` usa exclusivamente archivos bajo un directorio de pruebas, no
un chroot. No ejecuta `ip`, `ping` ni `systemctl`. Lee `run/forja-red/rutas`
(salida de `ip -4 route show table main default`), `run/forja-red/direcciones`
(salida de `ip -o -4 addr show scope global` si falta `src`),
`sys/class/net/INTERFAZ/operstate` y `run/forja-red/salud/INTERFAZ` (`ok`
para una respuesta positiva). Registra las órdenes en `run/forja-red/acciones`.
`--simular` imprime cambios sin escribir ni hacer sondeos.
