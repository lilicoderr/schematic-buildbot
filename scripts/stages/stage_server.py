#!/usr/bin/env python3
"""Prepare (and optionally launch) a disposable Minecraft server for stage tests.

Never touches 25565/25575. The RCON password is generated here and written only
into the new folder's server.properties. Nothing is started unless --start is given.
"""
import argparse
import pathlib
import secrets
import shutil
import subprocess
import sys

FORBIDDEN_PORTS = {25565, 25575}


def check_ports(port, rcon_port):
    for p in (port, rcon_port):
        if p in FORBIDDEN_PORTS:
            raise ValueError(f"refusing protected port {p} (25565/25575 are the owner's server)")
        if not 1024 <= p <= 65535:
            raise ValueError(f"port out of range: {p}")
    if port == rcon_port:
        raise ValueError("port and rcon port must differ")


def properties(port, rcon_port, password, extra=None):
    props = {
        "server-port": port, "enable-rcon": "true", "rcon.port": rcon_port,
        "rcon.password": password, "online-mode": "false", "white-list": "false",
        "difficulty": "normal", "spawn-protection": 0, "view-distance": 6,
        "simulation-distance": 4, "max-players": 4, "motd": "stage-test",
        "enable-command-block": "false", "level-name": "world",
    }
    props.update(extra or {})
    return "\n".join(f"{k}={v}" for k, v in props.items()) + "\n"


def prepare(folder, jar, port, rcon_port, seed=None):
    check_ports(port, rcon_port)
    jar = pathlib.Path(jar)
    if not jar.is_file():
        raise FileNotFoundError(jar)
    folder = pathlib.Path(folder)
    folder.mkdir(parents=True, exist_ok=True)
    shutil.copy2(jar, folder / "server.jar")
    (folder / "eula.txt").write_text("eula=true\n", encoding="utf-8")
    extra = {"level-seed": seed} if seed is not None else None
    (folder / "server.properties").write_text(
        properties(port, rcon_port, secrets.token_urlsafe(18), extra), encoding="utf-8")
    (folder / "ops.json").write_text("[]", encoding="utf-8")
    return folder


def start(folder):
    """Launch hidden, BelowNormal, -Xmx2G, logs to console.out.log/console.err.log."""
    folder = pathlib.Path(folder)
    ps = (
        f"$p=Start-Process java -ArgumentList '-Xmx2G','-jar','server.jar','nogui' "
        f"-WorkingDirectory '{folder}' -WindowStyle Hidden -PassThru "
        f"-RedirectStandardOutput '{folder / 'console.out.log'}' "
        f"-RedirectStandardError '{folder / 'console.err.log'}'; "
        f"$p.PriorityClass='BelowNormal'; $p.Id | Out-File '{folder / 'server.pid'}'"
    )
    subprocess.run(["powershell", "-NoProfile", "-Command", ps], check=True)


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("folder")
    ap.add_argument("--jar", required=True, help="path to a vanilla server jar")
    ap.add_argument("--port", type=int, required=True)
    ap.add_argument("--rcon-port", type=int, required=True)
    ap.add_argument("--seed")
    ap.add_argument("--start", action="store_true", help="launch it (default: only prepare)")
    a = ap.parse_args(argv)
    try:
        prepare(a.folder, a.jar, a.port, a.rcon_port, a.seed)
    except (ValueError, FileNotFoundError) as e:
        print(f"error: {e}", file=sys.stderr)
        return 2
    print(f"prepared {a.folder} (port {a.port}, rcon {a.rcon_port})")
    if a.start:
        start(a.folder)
        print("started")
    return 0


if __name__ == "__main__":
    sys.exit(main())
