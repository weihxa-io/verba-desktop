#!/usr/bin/env python3
"""
知言（Verba）自定义工具 —— 本地测试用 HTTP 服务（仅标准库，无第三方依赖）。

用途：配合「工具与管理 → 自定义工具」验证：
  - HTTP 响应提取路径（data.items[0].title 等）
  - 命名密钥占位 {{secret:名称}} 注入 Header
  - 响应长度上限 / 未命中回退原始响应

运行：
  python3 scripts/customtools-test-server.py            # 默认 127.0.0.1:8765，token=s3cr3t
  TOKEN=my-token python3 scripts/customtools-test-server.py
  python3 scripts/customtools-test-server.py 9000       # 指定端口

端点：
  GET  /weather?q=城市         → 返回嵌套 JSON（测提取路径 data.items[0].title）
  GET  /secure                 → 需要 Authorization: Bearer <TOKEN>，否则 401
  ANY  /echo                   → 回显 method / path / query / headers(小写键) / body
  GET  /big                    → 返回一段较长的文本（测响应长度上限）
"""
import json
import os
import sys
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import urlparse, parse_qs

TOKEN = os.environ.get("TOKEN", "s3cr3t")


class Handler(BaseHTTPRequestHandler):
    server_version = "VerbaTest/1.0"

    def _send(self, code, obj, raw=None):
        body = raw if raw is not None else json.dumps(obj, ensure_ascii=False, indent=2)
        data = body.encode("utf-8")
        self.send_response(code)
        self.send_header("Content-Type", "application/json; charset=utf-8")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def _read_body(self):
        length = int(self.headers.get("Content-Length", 0) or 0)
        return self.rfile.read(length).decode("utf-8", "replace") if length else ""

    def _headers_lower(self):
        return {k.lower(): v for k, v in self.headers.items()}

    def _handle(self, method):
        parsed = urlparse(self.path)
        query = {k: v[0] for k, v in parse_qs(parsed.query).items()}
        path = parsed.path.rstrip("/") or "/"

        if path == "/weather" and method in ("GET", "HEAD"):
            city = query.get("q", "Unknown")
            self._send(200, {
                "code": 0,
                "data": {
                    "city": city,
                    "unit": "celsius",
                    "items": [
                        {"title": f"{city} 今日天气", "temp": 21, "desc": "sunny"},
                        {"title": f"{city} 明日天气", "temp": 18, "desc": "cloudy"},
                    ],
                },
            })
            return

        if path == "/secure":
            auth = self.headers.get("Authorization", "")
            if auth != f"Bearer {TOKEN}":
                self._send(401, {"ok": False, "error": "unauthorized",
                                 "hint": "Authorization 头应为 `Bearer <TOKEN>`，检查 {{secret:名称}} 是否配置正确"})
                return
            self._send(200, {"ok": True, "data": {"greeting": "hello from secure endpoint",
                                                  "items": [{"id": 1}, {"id": 2}]}})
            return

        if path == "/echo":
            self._send(200, {
                "method": method,
                "path": parsed.path,
                "query": query,
                "headers": self._headers_lower(),
                "body": self._read_body(),
            })
            return

        if path == "/big" and method in ("GET", "HEAD"):
            text = "\n".join(f"line {i:04d}: " + "x" * 40 for i in range(1, 501))
            self._send(200, {"data": {"text": text}})
            return

        self._send(404, {"error": "not found", "path": parsed.path,
                         "endpoints": ["/weather?q=", "/secure", "/echo", "/big"]})

    def do_GET(self):
        self._handle("GET")

    def do_HEAD(self):
        self._handle("HEAD")

    def do_POST(self):
        self._handle("POST")

    def do_PUT(self):
        self._handle("PUT")

    def do_DELETE(self):
        self._handle("DELETE")

    def log_message(self, fmt, *args):
        sys.stderr.write("[customtools-test] %s - %s\n" % (self.address_string(), fmt % args))


def main():
    port = 8765
    for arg in sys.argv[1:]:
        if arg.isdigit():
            port = int(arg)
    server = ThreadingHTTPServer(("127.0.0.1", port), Handler)
    print(f"测试服务已启动：http://127.0.0.1:{port}")
    print(f"受保护端点 /secure 使用的 TOKEN = {TOKEN!r}")
    print("端点：/weather?q= /secure /echo /big")
    print("按 Ctrl+C 停止。")
    try:
        server.serve_forever()
    except KeyboardInterrupt:
        print("\n已停止。")


if __name__ == "__main__":
    main()
