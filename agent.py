"""MinePanel agent for Windows and Linux. Python 3.10+, Docker Compose v2."""
import argparse
import getpass
import http.client
import json
import os
from pathlib import Path
import re
import secrets
import subprocess
import time
from urllib.parse import urlsplit

HOME = Path.home() / ".minepanel-agent"
STATE = HOME / "pair.json"


def post(origin, route, data):
    if not re.fullmatch(r"https://[A-Za-z0-9.-]+(:[0-9]{1,5})?", origin):
        raise ValueError("Use a origem HTTPS do painel, sem caminho.")
    conn = http.client.HTTPSConnection(urlsplit(origin).netloc, timeout=20)
    try:
        conn.request("POST", "/node/" + route, json.dumps(data),
                     {"Content-Type": "application/json", "Origin": origin})
        response = conn.getresponse()
        if response.status in (401, 403):
            raise SystemExit("Acesso negado. Confira vínculo, conta e endereço.")
        if response.status != 200:
            raise OSError(f"HTTP {response.status}")
        return json.loads(response.read(4096))
    finally:
        conn.close()


def compose_spec(config):
    memory, players, version = config["memory"], config["players"], config["version"]
    if (type(config["running"]) is not bool or type(memory) is not int
            or not 1024 <= memory <= 8192 or type(players) is not int
            or not 1 <= players <= 100 or not isinstance(version, str)
            or not re.fullmatch(r"LATEST|[0-9]{1,3}(\.[0-9]{1,3}){1,2}", version)):
        raise ValueError("Configuração inválida")
    game = {
        "image": "itzg/minecraft-server:latest",
        "ports": ["25565:25565/tcp"],
        "volumes": ["world:/data"],
        "mem_limit": f"{memory + 1024}m",
        "cpus": 2,
        "stop_grace_period": "90s",
        "environment": {"EULA": "TRUE", "TYPE": "VANILLA", "VERSION": version,
                        "MEMORY": f"{memory}M", "MAX_PLAYERS": str(players),
                        "ONLINE_MODE": "TRUE", "OVERRIDE_SERVER_PROPERTIES": "TRUE"},
    }
    return json.dumps({"services": {"game": game}, "volumes": {"world": {}}})


def reconcile(project, config, previous):
    spec = compose_spec(config)

    def compose(*args):
        return subprocess.run(
            ["docker", "compose", "-p", project, "-f", "-", *args],
            input=spec, cwd=HOME, text=True, stdout=subprocess.PIPE,
            check=True, timeout=600).stdout.strip()

    def running():
        return bool(compose("ps", "--status", "running", "-q", "game"))

    if config["running"]:
        if config != previous or not running():
            compose("up", "-d", "game")
    elif previous != config or running():
        compose("stop", "game")
    return "running" if running() else "stopped"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--pair", metavar="HTTPS_ORIGIN")
    args = parser.parse_args()
    HOME.mkdir(mode=0o700, exist_ok=True)
    if args.pair:
        if STATE.exists():
            raise SystemExit(f"Vínculo já existe em {STATE}")
        origin = args.pair.rstrip("/")
        print("O titular do código poderá iniciar Minecraft neste PC e publicar TCP 25565.")
        print("Use somente o código da sua conta. https://aka.ms/MinecraftEULA")
        if input("Aceita a EULA e autoriza este painel? Digite SIM: ") != "SIM":
            return
        key = post(origin, "claim", {"code": getpass.getpass("Código: ").strip()})["key"]
        with os.fdopen(os.open(STATE, os.O_CREAT | os.O_EXCL | os.O_WRONLY, 0o600), "w") as file:
            json.dump({"origin": origin, "key": key, "project": "mp" + secrets.token_hex(10)}, file)
    if not STATE.exists():
        parser.error("Use --pair https://endereco-do-painel")
    state = json.loads(STATE.read_text())
    previous, status = None, "waiting"
    print("Projeto Docker:", state["project"])
    while True:
        try:
            config = post(state["origin"], "poll", {"key": state["key"], "status": status})
            status = reconcile(state["project"], config, previous)
            previous = config
        except (OSError, http.client.HTTPException, subprocess.SubprocessError,
                KeyError, TypeError, ValueError) as error:
            print("Falha no painel ou Docker:", type(error).__name__)
            status = "error"
        time.sleep(10)


if __name__ == "__main__":
    main()
