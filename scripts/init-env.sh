#!/usr/bin/env bash
# Crée `.env` depuis `.env.example` pour un lancement local : deux paires de clés
# Ed25519 (jeton d'accès d'`identity`, billets d'image de `core`) et un mot de
# passe PostgreSQL aléatoire. Ne touche jamais un `.env` existant.
set -euo pipefail

cd "$(dirname "$0")/.."

if [[ -e .env ]]; then
  echo ".env existe déjà : rien n'est écrit. Supprimez-le pour le régénérer." >&2
  exit 1
fi

command -v openssl >/dev/null || { echo "openssl est requis." >&2; exit 1; }

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

# Écrit dans $tmp/<nom>.priv la clé privée DER en base64, et dans $tmp/<nom>.pub
# la clé publique brute (32 octets) en base64 : le format lu par `crates/common`.
keypair() {
  openssl genpkey -algorithm ed25519 -outform DER -out "$tmp/$1.der"
  base64 -w0 "$tmp/$1.der" >"$tmp/$1.priv"
  openssl pkey -inform DER -in "$tmp/$1.der" -pubout -outform DER | tail -c 32 | base64 -w0 >"$tmp/$1.pub"
}

keypair identity
keypair core

set_var() {
  # Les valeurs (base64, hexadécimal) ne contiennent jamais `|`.
  sed -i "s|^$1=.*|$1=$2|" "$tmp/env"
}

cp .env.example "$tmp/env"
identity_kid=$(grep -E '^IDENTITY_JWT_KID=' .env.example | cut -d= -f2)
core_kid=$(grep -E '^CORE_MEDIA_TICKET_KID=' .env.example | cut -d= -f2)

set_var POSTGRES_PASSWORD "$(openssl rand -hex 16)"
set_var IDENTITY_JWT_PRIVATE_KEY "$(cat "$tmp/identity.priv")"
set_var IDENTITY_JWT_PUBLIC_KEYS "$identity_kid=$(cat "$tmp/identity.pub")"
set_var CORE_MEDIA_TICKET_PRIVATE_KEY "$(cat "$tmp/core.priv")"
set_var CORE_MEDIA_TICKET_PUBLIC_KEYS "$core_kid=$(cat "$tmp/core.pub")"

install -m 600 "$tmp/env" .env
echo ".env créé. Suite : docker compose -f compose.yaml -f compose.dev.yaml up --build -d"
