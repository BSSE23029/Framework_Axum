"""Local mail catcher for the Newman run: SMTP on one port, the last code per address over HTTP on another.
Usage: python3 -I sink.py SMTP_PORT HTTP_PORT LOG_FILE"""
import json, re, socketserver, sys, threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import parse_qs, urlparse

CODES, LOG = {}, sys.argv[3]


class Smtp(socketserver.StreamRequestHandler):
    def handle(self):
        self.wfile.write(b"220 sink\r\n")
        to, data = [], None
        for raw in self.rfile:
            line = raw.decode("utf-8", "replace").rstrip("\r\n")
            if data is None:
                if line.startswith("DATA"):
                    data = []
                    self.wfile.write(b"354 go\r\n")
                    continue
                if line.startswith("RCPT TO:<"):
                    to.append(line[9:].rstrip(">"))
                self.wfile.write(b"221 bye\r\n" if line == "QUIT" else b"250 ok\r\n")
                if line == "QUIT":
                    return
            elif line == ".":
                code = re.search(r"<b>(\d{6})</b>", "\n".join(data))
                for address in to:
                    if code:
                        CODES[address] = code[1]
                with open(LOG, "a") as log:
                    log.write("caught " + ",".join(to) + "\n")
                to, data = [], None
                self.wfile.write(b"250 ok\r\n")
            else:
                data.append(line)


class Http(BaseHTTPRequestHandler):
    def do_GET(self):
        to = parse_qs(urlparse(self.path).query).get("to", [""])[0]
        body = json.dumps({"code": CODES.get(to)}).encode()
        self.send_response(200)
        self.send_header("content-type", "application/json")
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, *_):
        pass


socketserver.ThreadingTCPServer.allow_reuse_address = True
smtp = socketserver.ThreadingTCPServer(("127.0.0.1", int(sys.argv[1])), Smtp)
threading.Thread(target=smtp.serve_forever, daemon=True).start()
ThreadingHTTPServer(("127.0.0.1", int(sys.argv[2])), Http).serve_forever()
