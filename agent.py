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


DEFAULTS = {"memory": 8192, "cpus": 2, "players": 100}
POLICY = HOME / "limits.json"
BLOCKED = HOME / "disk.blocked"


def local_policy():
    if not POLICY.exists():
        with POLICY.open("x") as file:
            json.dump({**DEFAULTS, "diskGiB": 50}, file, indent=2)
    policy = json.loads(POLICY.read_text())
    disk = policy.pop("diskGiB")
    bounds = {"memory": (1024, 8192), "cpus": (1, 16), "players": (1, 100)}
    if (type(disk) is not int or not 1 <= disk <= 65536 or policy.keys() != bounds.keys()
            or any(type(policy[k]) is not int or not lo <= policy[k] <= hi
                   for k, (lo, hi) in bounds.items())):
        raise SystemExit(f"Limites locais inválidos em {POLICY}")
    return policy, disk


def compose_spec(config, limits=DEFAULTS):
    cpus = config.get("cpus", 2)
    memory, players, version = config["memory"], config["players"], config["version"]
    if (type(config["running"]) is not bool or type(memory) is not int
            or not 1024 <= memory <= limits["memory"]
            or type(cpus) is not int or not 1 <= cpus <= limits["cpus"] or type(players) is not int
            or not 1 <= players <= limits["players"] or not isinstance(version, str)
            or not re.fullmatch(r"LATEST|[0-9]{1,3}(\.[0-9]{1,3}){1,2}", version)):
        raise ValueError("Configuração inválida")
    game = {
        "image": "itzg/minecraft-server:latest",
        "ports": ["25565:25565/tcp"],
        "volumes": ["world:/data"],
        "mem_limit": f"{memory + 1024}m",
        "cpus": cpus,
        "memswap_limit": f"{memory + 1024}m",
        "stop_grace_period": "90s",
        "environment": {"EULA": "TRUE", "TYPE": "VANILLA", "VERSION": version,
                        "MEMORY": f"{memory}M", "MAX_PLAYERS": str(players),
                        "ONLINE_MODE": "TRUE", "OVERRIDE_SERVER_PROPERTIES": "TRUE"},
    }
    return json.dumps({"services": {"game": game}, "volumes": {"world": {}}})


def reconcile(project, config, previous, limits=DEFAULTS, disk=None):
    # A lower local ceiling always permits stopping an existing container.
    safe_stop = {**limits, "version": "LATEST", "running": False}
    blocked = disk is not None and BLOCKED.exists()
    try:
        spec = compose_spec(config if config["running"] else safe_stop, limits)
    except (KeyError, TypeError, ValueError):
        blocked = True
        spec = compose_spec(safe_stop, limits)

    def compose(*args):
        return subprocess.run(
            ["docker", "compose", "-p", project, "-f", "-", *args],
            input=spec, cwd=HOME, text=True, stdout=subprocess.PIPE,
            check=True, timeout=600).stdout.strip()

    def running():
        return bool(compose("ps", "--status", "running", "-q", "game"))

    if blocked:
        if running():
            compose("stop", "game")
        return "error"
    if config["running"]:
        if config != previous or not running():
            compose("up", "-d", "game")
    elif previous != config or running():
        compose("stop", "game")
    if not running():
        return "stopped"
    if disk is not None:
        try:
            used = compose("exec", "-T", "game", "du", "-sk", "/data")
            if int(used.split()[0]) >= disk * 1024 * 1024:
                BLOCKED.touch()
                print(f"Limite de disco atingido. Libere espaço e remova {BLOCKED}.")
                compose("stop", "game")
                return "error"
        except (OSError, ValueError, IndexError, subprocess.SubprocessError):
            compose("stop", "game")
            raise
    return "running"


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
        claim = post(origin, "claim", {"code": getpass.getpass("Código: ").strip()})
        print("Conta proprietária:", ascii(claim["username"]))
        if input("É sua conta e você autoriza os convidados dela? Digite SIM: ") != "SIM":
            raise SystemExit("Vínculo local cancelado. Desvincule no painel antes de tentar novamente.")
        key = claim["key"]
        with os.fdopen(os.open(STATE, os.O_CREAT | os.O_EXCL | os.O_WRONLY, 0o600), "w") as file:
            json.dump({"origin": origin, "key": key, "project": "mp" + secrets.token_hex(10)}, file)
    if not STATE.exists():
        parser.error("Use --pair https://endereco-do-painel")
    state = json.loads(STATE.read_text())
    limits, disk = local_policy()
    print("Limites locais:", limits, disk, "GiB em", POLICY)
    previous, status = None, "waiting"
    print("Projeto Docker:", state["project"])
    while True:
        try:
            config = post(state["origin"], "poll", {"key": state["key"], "status": status, "limits": limits})
            status = reconcile(state["project"], config, previous, limits, disk)
            previous = config
        except (OSError, http.client.HTTPException, subprocess.SubprocessError,
                KeyError, TypeError, ValueError) as error:
            print("Falha no painel ou Docker:", type(error).__name__)
            status = "error"
        time.sleep(10)


if __name__ == "__main__":
    main()
