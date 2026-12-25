import os
import socket
import sys
import tempfile

REFUSAL = "network access is off (KELVIN_OFFLINE=1 or a scene run)"
LOCAL = ("", "localhost", "127.0.0.1", "::1")


def _check(host):
    if isinstance(host, bytes):
        host = host.decode("ascii", "replace")
    if host is None or host in LOCAL:
        return
    with open(os.path.join(tempfile.gettempdir(), "kelvin-network-refused.log"), "a", encoding="utf-8") as log:
        log.write(f"{host} | python | arguments {' '.join(sys.argv[1:])}\n")
    raise OSError(REFUSAL)


def _checked(original, address_of):
    def call(*args, **named):
        address = address_of(args)
        if isinstance(address, tuple):
            _check(address[0])
        return original(*args, **named)

    return call


def guard():
    if os.environ.get("KELVIN_OFFLINE") != "1":
        return
    socket.socket.connect = _checked(socket.socket.connect, lambda args: args[1])
    socket.socket.connect_ex = _checked(socket.socket.connect_ex, lambda args: args[1])
    socket.socket.sendto = _checked(socket.socket.sendto, lambda args: args[-1])
    socket.create_connection = _checked(socket.create_connection, lambda args: args[0])
    resolve = socket.getaddrinfo

    def getaddrinfo(host, *args, **named):
        _check(host)
        return resolve(host, *args, **named)

    socket.getaddrinfo = getaddrinfo
