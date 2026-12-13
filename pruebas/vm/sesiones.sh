#!/usr/bin/env bash
# Solo se instala en el qcow2 de prueba. Un arranque independiente por motor.
set -euo pipefail
estado=/var/lib/forja-e2e-motor
motor=sway
if [[ -f $estado ]]; then read -r motor < "$estado"; fi
case $motor in
    sway) proceso=sway; siguiente=niri; orden='env LIBGL_ALWAYS_SOFTWARE=1 niri-session' ;;
    niri) proceso=niri; siguiente=i3; orden='startx /usr/bin/i3' ;;
    i3) proceso=i3; siguiente=labwc; orden='env WLR_RENDERER=pixman labwc' ;;
    labwc) proceso=labwc; siguiente=openbox; orden='startx /usr/bin/openbox-session' ;;
    openbox) proceso=openbox; siguiente=xfce; orden=startxfce4 ;;
    xfce) proceso=xfwm4; siguiente=fin; orden=true ;;
    *) exit 1 ;;
esac
terminar() {
    local resultado=$?
    sed -i "/^\\[initial_session\\]/,\$ s|^command = .*|command = \"$orden\"|" /etc/greetd/config.toml
    echo "$siguiente" > "$estado"
    sync
    echo "FORJA-INSTALADA-MULTIUSER $motor:$resultado"
}
trap terminar EXIT
lista() {
    pgrep -u forja -x "$proceso" >/dev/null || return 1
    case $motor in
        sway|niri|labwc) [[ -S /run/user/1000/wayland-0 || -S /run/user/1000/wayland-1 ]] ;;
        *) [[ -S /tmp/.X11-unix/X0 ]] ;;
    esac
}
for _ in {1..50}; do lista && break; sleep 1; done
if ! lista; then
    journalctl -b -u greetd --no-pager -n 30
    exit 1
fi
if [[ $motor == sway ]]; then
    sleep 60
    for i in 1 2 3; do
        lista
        awk '/^MemTotal:/ {t=$2} /^MemAvailable:/ {a=$2}
            END {if (!a || t<a) exit 1; printf "FORJA-SWAY %d KiB %.2f MB\n", t-a, (t-a)*1024/1000000}' /proc/meminfo
        [[ $i == 3 ]] || sleep 30
    done
    ps -eo comm,rss --sort=-rss | head -16 || true
    zramctl
    systemctl is-active systemd-oomd || true
    sysctl vm.swappiness vm.vfs_cache_pressure
    journalctl --disk-usage
    runuser -u forja -- swaymsg -s "$(find /run/user -name 'sway-ipc.*.sock' -print -quit)" -t get_outputs -p
else
    /usr/local/lib/forja-e2e-ram "instalado/$motor"
fi
lista
