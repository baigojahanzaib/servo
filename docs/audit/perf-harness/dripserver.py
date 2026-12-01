import http.server, time, threading, os
os.chdir("/tmp/restylebench")
class H(http.server.SimpleHTTPRequestHandler):
    def do_GET(self):
        if self.path.startswith("/swlog"):
            open("/tmp/swresults.log","a").write(self.path + "\n")
            self.send_response(200)
            self.send_header("Access-Control-Allow-Origin", "*")
            self.end_headers()
            return
        if self.path.startswith("/drip.js"):
            body = b"/*MARKER-A*/" + b"x" * 4000 + b"/*MARKER-B-END*/"
            self.send_response(200)
            self.send_header("Content-Type", "application/javascript")
            self.send_header("Cache-Control", "max-age=3600")
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            # drip slowly: 10 chunks over ~4s
            n = 10
            step = len(body) // n
            for i in range(0, len(body), step):
                try:
                    self.wfile.write(body[i:i+step])
                    self.wfile.flush()
                except Exception:
                    return
                time.sleep(0.4)
            return
        return http.server.SimpleHTTPRequestHandler.do_GET(self)
    def do_POST(self):
        if self.path.startswith("/echo"):
            n = int(self.headers.get("Content-Length") or 0)
            body = self.rfile.read(n) if n else b""
            self.send_response(200)
            self.send_header("Content-Type", "text/plain")
            self.send_header("Access-Control-Allow-Origin", "*")
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)
            return
        self.send_response(404); self.end_headers()
    def log_message(self, *a): pass
http.server.ThreadingHTTPServer(("127.0.0.1", 8912), H).serve_forever()
