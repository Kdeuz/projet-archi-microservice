#!/usr/bin/env python3
"""Spike AD-24 : le temps de réponse de POST /password-resets et de
POST /verification-emails révèle-t-il qu'une adresse a un compte ?

Mesure par `web`, pile compose isolée, quota AD-25 inchangé (3 demandes par
adresse). Voir le plan du ticket 14 pour la méthode et le verdict.

    python3 -I services/identity/tests/timing_leak.py \
        --project messagerie-spike --env-file <fichier.env> --per-series 500
"""
import argparse
import http.client
import json
import random
import secrets
import statistics
import subprocess
import sys
import time
import urllib.parse

REQUESTS_PER_ADDRESS = 3
WARMUP = 30
THRESHOLD_MS = 1.0

# (route, branche, chemin, statut inséré ou None, lettre d'adresse)
SERIES = [
    ("password-resets", "existant", "/password-resets", "active", "r"),
    ("password-resets", "absent", "/password-resets", None, "r"),
    ("verification-emails", "existant", "/verification-emails", "unverified", "v"),
    ("verification-emails", "absent", "/verification-emails", None, "v"),
]


def fail(msg):
    print(f"ERREUR : {msg}", file=sys.stderr)
    sys.exit(1)


def read_env_value(path, key):
    with open(path, encoding="utf-8") as f:
        for line in f:
            line = line.strip()
            if line.startswith(key + "="):
                return line.split("=", 1)[1].strip().strip("'\"")
    return None


def insert_fixtures(args, rows):
    """rows : liste de (email, username, status). Un seul INSERT par psql."""
    user = read_env_value(args.env_file, "POSTGRES_USER") or "messagerie"
    values = ",\n".join(
        f"(gen_random_uuid(), '{e}', '{u}', 'x', '{s}')" for e, u, s in rows
    )
    sql = (
        "INSERT INTO users (id, email, username, password_hash, status) VALUES\n"
        f"{values};\n"
    )
    cmd = [
        "docker", "compose", "-p", args.project, "--env-file", args.env_file,
        "exec", "-T", "postgres",
        "psql", "-U", user, "-d", "identity", "-v", "ON_ERROR_STOP=1",
    ]
    res = subprocess.run(cmd, input=sql, text=True, capture_output=True)
    if res.returncode != 0:
        fail(f"fixtures : {res.stderr.strip()}")


def timed_post(conn, path, email):
    body = json.dumps({"email": email}).encode()
    t0 = time.perf_counter_ns()
    conn.request("POST", path, body=body, headers={"Content-Type": "application/json"})
    resp = conn.getresponse()
    resp.read()
    t1 = time.perf_counter_ns()
    return resp.status, (t1 - t0) / 1e6


def main():
    p = argparse.ArgumentParser()
    p.add_argument("--project", required=True)
    p.add_argument("--env-file", required=True)
    p.add_argument("--base-url", default="http://127.0.0.1:8080/api/identity")
    p.add_argument("--per-series", type=int, default=500)
    args = p.parse_args()

    run = secrets.token_hex(3)
    k = args.per_series
    url = urllib.parse.urlparse(args.base_url)
    prefix = url.path.rstrip("/")

    def addr(letter, i, tag=""):
        return f"t{run}{tag}-{letter}-{i}@timing.test"

    def pseudo(letter, i):
        return f"t{run}{letter}{i}"

    rows = []
    for idx, (name, branch, _, status, letter) in enumerate(SERIES):
        if status:
            for i in range(k):
                rows.append((addr(letter, i, tag=f"e{idx}"), pseudo(letter, i), status))
    insert_fixtures(args, rows)

    # Adresses par série ; existantes et absentes ont la même longueur (tag e<idx> ou x<idx>).
    plan = []
    for idx, (route, branch, path, status, letter) in enumerate(SERIES):
        for i in range(k):
            email = addr(letter, i, tag=f"e{idx}") if status else addr(letter, i, tag=f"x{idx}")
            for _ in range(REQUESTS_PER_ADDRESS):
                plan.append((idx, path, email))
    random.shuffle(plan)
    # La borne de 3 demandes par adresse tient par construction (REQUESTS_PER_ADDRESS).

    conn = http.client.HTTPConnection(url.hostname, url.port or 80, timeout=30)

    for i in range(WARMUP):
        status, _ = timed_post(
            conn, prefix + "/password-resets", f"t{run}w-{i}@timing.test"
        )
        if status != 202:
            fail(f"chauffe : statut {status}")

    samples = [[] for _ in SERIES]
    for idx, path, email in plan:
        status, ms = timed_post(conn, prefix + path, email)
        if status != 202:
            fail(f"{path} {email} : statut {status} au lieu de 202")
        samples[idx].append(ms)
    conn.close()

    def q(data):
        qs = statistics.quantiles(data, n=100, method="inclusive")
        return qs[49], qs[94]

    print(f"{'route':22} {'branche':9} {'n':>5} {'p50 ms':>8} {'p95 ms':>8}")
    p50 = {}
    for (route, branch, *_), data in zip(SERIES, samples):
        a, b = q(data)
        p50[(route, branch)] = a
        print(f"{route:22} {branch:9} {len(data):>5} {a:>8.2f} {b:>8.2f}")
    print()
    for route in ("password-resets", "verification-emails"):
        gap = p50[(route, "existant")] - p50[(route, "absent")]
        verdict = "exploitable" if abs(gap) >= THRESHOLD_MS else "non exploitable"
        print(f"{route}: écart p50 (existant - absent) = {gap:+.2f} ms -> {verdict}")


if __name__ == "__main__":
    main()
