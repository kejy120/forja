[[ -f ~/.bashrc ]] && . ~/.bashrc
if [[ $(tty) == /dev/tty1 && -z ${FORJA_SIN_GUI:-} ]] && ! grep -qw forja.sin_gui /proc/cmdline; then
    /usr/local/bin/forja-live-inicio
fi
