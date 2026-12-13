# El instalador solo acepta directorios de sistema de confianza.
if [ "$(id -u)" = 0 ]; then
    export PATH=/usr/local/bin:/usr/bin
fi
