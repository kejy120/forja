#!/usr/bin/env bash
set -euo pipefail
export LC_ALL=C
sleep 30
printf '\nFORJA-RAM-INICIO %s\n' "$1"
free -m
ps -eo pid,comm,rss --sort=-rss | sed -n '1,16p'
awk '/^MemTotal:/ {t=$2} /^MemAvailable:/ {a=$2}
     END { printf "RAM disponible: %d KiB; total - disponible: %d KiB\n", a, t-a;
           exit !(t > 0 && a > 0) }' /proc/meminfo
printf 'FORJA-RAM-FIN %s\n' "$1"
