#!/usr/bin/env python3
"""Serves DIR/<host>/<path> as https://<host>/<path> on this machine, for the
hosts that uti is installed from: the commands of README.md run as they stand,
with the packages of this commit. Trusts its own certificate.

Usage: standin.py DIR (as root, in a container)
"""

import http.server
import json
import shutil
import ssl
import subprocess
import sys
import tempfile
from pathlib import Path

# Where each system keeps certificates to trust, and what reads them.
TRUST = {
    "/etc/pki/ca-trust/source/anchors": ["update-ca-trust"],
    "/usr/local/share/ca-certificates": ["update-ca-certificates"],
    "/etc/ca-certificates/trust-source/anchors": ["update-ca-trust"],
}


class Handler(http.server.SimpleHTTPRequestHandler):
    root = ""
    # Keeps connections open: apt takes the end of one without a TLS goodbye,
    # which Python does not send, for an error.
    protocol_version = "HTTP/1.1"

    def translate_path(self, path):
        self.directory = f"{self.root}/{self.headers['Host']}"
        return super().translate_path(path)

    def send_head(self):
        # GitHub's releases/latest.
        redirect = Path(self.translate_path(self.path)) / "redirect"
        if not redirect.is_file():
            return super().send_head()
        self.send_response(302)
        self.send_header("Location", redirect.read_text().strip())
        self.send_header("Content-Length", "0")
        self.end_headers()
        return None

    def do_GET(self):
        # A file with the answer of an API, whose path ends like a folder.
        path = Path(self.translate_path(self.path))
        if (path / "answer.json").is_file():
            body = (path / "answer.json").read_bytes()
            self.send_response(200)
            self.send_header("Content-Type", "application/json")
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)
        else:
            super().do_GET()


def main():
    root = Path(sys.argv[1]).resolve()
    hosts = sorted(path.name for path in root.iterdir())
    work = Path(tempfile.mkdtemp())
    names = ",".join(f"DNS:{host}" for host in hosts)
    subprocess.run(
        ["openssl", "req", "-x509", "-newkey", "rsa:2048", "-nodes", "-days", "2", "-subj", "/CN=uti stand-in",
         "-addext", f"subjectAltName={names}", "-keyout", work / "key.pem", "-out", work / "cert.pem"],
        check=True, capture_output=True,
    )  # fmt: skip
    for folder, update in TRUST.items():
        if Path(folder).is_dir():
            shutil.copy(work / "cert.pem", f"{folder}/uti-standin.crt")
            subprocess.run(update, check=True, capture_output=True)
    with open("/etc/hosts", "a", encoding="utf-8") as file:
        file.writelines(f"127.0.0.1 {host}\n" for host in hosts)
    context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    context.load_cert_chain(work / "cert.pem", work / "key.pem")
    Handler.root = str(root)
    server = http.server.ThreadingHTTPServer(("127.0.0.1", 443), Handler)
    server.socket = context.wrap_socket(server.socket, server_side=True)
    print("serving " + json.dumps(hosts), flush=True)
    server.serve_forever()


if __name__ == "__main__":
    main()
