# Site de leitura de mentira. A pagina tenta usar o app por dentro e conta aqui o que conseguiu.
import sys
from http.server import BaseHTTPRequestHandler, HTTPServer
P = b"""<!doctype html><title>Tales of Demons and Gods - Capitulo 412</title><h1>Capitulo 412</h1><a id=ad href="https://example.com/ad">x</a><div style="height:4000px"></div>
<script>setTimeout(async()=>{let r='sem api';const t=window.__TAURI_INTERNALS__;if(t)try{await t.invoke('settings');r='VAZOU'}catch(e){r='negado'}
const w=window.open('https://example.com');fetch('/conta?ipc='+encodeURIComponent(r)+'&popup='+(w?'ABRIU':'nao'));setTimeout(()=>location.href='https://example.com/fora',1000);setTimeout(()=>fetch('/conta?ainda=aqui'),6000)},1500)</script>"""
class H(BaseHTTPRequestHandler):
    def log_message(s, *a): pass
    def do_GET(s):
        if s.path.startswith('/conta'): open(sys.argv[1], 'a').write(s.path + '\n')
        s.send_response(200); s.send_header('Content-Type', 'text/html; charset=utf-8'); s.end_headers(); s.wfile.write(P)
HTTPServer(('127.0.0.1', 8123), H).serve_forever()
