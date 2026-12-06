#!/usr/bin/env bash
# Serves the web build over HTTPS on the local network, to test on a phone or tablet.
# Godot's web page refuses to start without a secure context (HTTPS or localhost), so a
# plain http://192.168.x.x server is not enough. Uses a self-signed certificate (made
# once, kept in godot/build/lan-cert/, which git ignores); the phone shows a warning once.
# Usage: scripts/serve-lan.sh [port]   (build first: scripts/build-web.sh release)
set -euo pipefail

PORT="${1:-8443}"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
WEB="$ROOT/godot/build/web"
CERT_DIR="$ROOT/godot/build/lan-cert"

if [ ! -f "$WEB/index.html" ]; then
  echo "no web build in $WEB; run scripts/build-web.sh release first" >&2
  exit 1
fi

IP="$(ipconfig getifaddr en0 2>/dev/null || ipconfig getifaddr en1 2>/dev/null || hostname -I 2>/dev/null | awk '{print $1}')"
if [ -z "$IP" ]; then
  echo "could not find this machine's LAN address" >&2
  exit 1
fi

mkdir -p "$CERT_DIR"
if [ ! -f "$CERT_DIR/cert.pem" ] || ! openssl x509 -in "$CERT_DIR/cert.pem" -noout -text | grep -q "IP Address:$IP"; then
  openssl req -x509 -newkey rsa:2048 -nodes -days 30 \
    -keyout "$CERT_DIR/key.pem" -out "$CERT_DIR/cert.pem" \
    -subj "/CN=mockugan-lan" -addext "subjectAltName=IP:$IP,DNS:localhost" 2>/dev/null
  chmod 600 "$CERT_DIR/key.pem"
fi

echo "Open on the phone (same Wi-Fi): https://$IP:$PORT/"
echo "Accept the certificate warning once. Ctrl+C stops the server."
exec python3 - "$WEB" "$CERT_DIR" "$PORT" <<'EOF'
import functools, http.server, ssl, sys

web, cert_dir, port = sys.argv[1], sys.argv[2], int(sys.argv[3])
handler = functools.partial(http.server.SimpleHTTPRequestHandler, directory=web)
server = http.server.ThreadingHTTPServer(("0.0.0.0", port), handler)
context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
context.load_cert_chain(f"{cert_dir}/cert.pem", f"{cert_dir}/key.pem")
server.socket = context.wrap_socket(server.socket, server_side=True)
server.serve_forever()
EOF
