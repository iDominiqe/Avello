"""Compare two local heavy pages with the specified Avello build (Windows).

python flicker_probe.py target/release/AvelloNative.exe --capture --restore
Add --light to test the light theme. Without --capture the test window must
remain unobstructed. PrintWindow sampling can miss short compositor frames.
Only color transitions at the center of the test client are written to disk.
"""
import statistics
import ctypes as c
from ctypes import wintypes as w
import http.server, os, pathlib, subprocess, sys, tempfile, threading, time, json

u, g = c.windll.user32, c.windll.gdi32
u.SetProcessDPIAware()
u.GetDC.restype = w.HDC
g.GetPixel.argtypes = [w.HDC, c.c_int, c.c_int]
u.ReleaseDC.argtypes = [w.HWND, w.HDC]
clock = time.perf_counter
colors = ['#25bf79', '#9435df']
target = [int.from_bytes(bytes.fromhex(s[1:]), 'little') for s in colors]

tabs = int(sys.argv[sys.argv.index('--tabs')+1]) if '--tabs' in sys.argv else 2
loaded = set()
ready = threading.Event()

class Page(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        if self.path.startswith('/ready/'):
            loaded.add(self.path)
            if len(loaded) == tabs:
                ready.set()
            self.send_response(204)
            self.end_headers()
            return
        if self.path not in [f'/{i}' for i in range(tabs)]:
            self.send_error(404)
            return
        i = int(self.path[1:])
        if i<2: time.sleep(.3)
        data = (f'<!doctype html><title>Test {i}</title><style>html{{background:{colors[i%2]}}}div{{width:24%;box-shadow:0 3px 4px #444}}</style>' + '<div>Test page</div>' * (7000 if i<2 else 50)).encode()
        data += f"<script>fetch('/ready/{i}')</script>".encode()
        self.send_response(200)
        self.send_header('Content-Type','text/html')
        self.end_headers()
        self.wfile.write(data)
    def log_message(self,*args): pass

def find_window(pid):
    found = []
    @c.WINFUNCTYPE(w.BOOL,w.HWND,w.LPARAM)
    def enum(h, _):
        owner = w.DWORD()
        u.GetWindowThreadProcessId(h,c.byref(owner))
        r = w.RECT()
        u.GetClientRect(h,c.byref(r))
        if owner.value == pid and u.IsWindowVisible(h) and r.right > 600:
            found.append(h)
        return True
    for _ in range(120):
        u.EnumWindows(enum,0)
        if found:
            return found[0]
        time.sleep(.1)
    raise RuntimeError("No test window")

def measure(p, light):
    h = find_window(p.pid)
    capture = '--capture' in sys.argv
    time.sleep(.35)
    scale = u.GetDpiForWindow(h)/96
    r = w.RECT()
    u.GetClientRect(h,c.byref(r))
    point = w.POINT(r.right//2,r.bottom//2)
    u.ClientToScreen(h,c.byref(point))
    dc = u.GetDC(0)
    if capture:
        g.CreateCompatibleDC.restype = w.HDC
        g.CreateCompatibleDC.argtypes = [w.HDC]
        g.CreateCompatibleBitmap.restype = w.HBITMAP
        g.CreateCompatibleBitmap.argtypes = [w.HDC,c.c_int,c.c_int]
        g.SelectObject.argtypes = [w.HDC,w.HANDLE]
        g.SelectObject.restype = w.HANDLE
        u.PrintWindow.argtypes=[w.HWND,w.HDC,w.UINT]
        mem = g.CreateCompatibleDC(dc)
        bmp = g.CreateCompatibleBitmap(dc,r.right,r.bottom)
        old = g.SelectObject(mem,bmp)
    def sample():
        if capture:
            if not u.PrintWindow(h,mem,3):
                raise RuntimeError('PrintWindow failed')
            return g.GetPixel(mem,r.right//2,r.bottom//2)
        if u.GetAncestor(u.WindowFromPoint(point),2) != h:
            raise RuntimeError("Test window obscured")
        return g.GetPixel(dc,point.x,point.y)
    def click(i):
        tw = min(210,max(90,(round(r.right/scale)-266)//tabs))
        pos = (round(18*scale)<<16) | round((146+i*tw)*scale)
        u.PostMessageW(h,0x201,1,pos)
        u.PostMessageW(h,0x202,0,pos)
    try:
        if not ready.wait(100):
            raise RuntimeError(f'Only {len(loaded)} of {tabs} tabs ready')
        for _ in range(150):
            if (capture or u.GetAncestor(u.WindowFromPoint(point),2)==h) and sample()==target[0]:
                break
            time.sleep(.05)
        else:
            raise RuntimeError('Check test window visibility or colors')
        time.sleep(1)
        runs = []
        for k in range(2 if '--quick' in sys.argv else 21):
            i = (k+1)%2
            start = clock()
            click(i)
            changes = []
            cover = []
            count = 0
            stable = None
            while clock()-start < 8:
                color = sample()
                t = clock()
                count += 1
                if k==0:
                    layer = u.GetDlgItem(h,917)
                    showing = bool(u.IsWindowVisible(layer))
                    if showing and layer != u.GetWindow(h,5):
                        showing = 'under'
                    if not cover or cover[-1][1]!=showing:
                        cover.append([round((t-start)*1000,1),showing])
                if not changes or changes[-1][1]!=color:
                    changes.append([round((t-start)*1000,1),color])
                if color==target[i]:
                    if stable is None:
                        stable = t
                    if t-stable > .12:
                        break
                else:
                    stable = None
                time.sleep(.003)
            else:
                raise RuntimeError(str(changes[:8]))
            # Allow one theme-colored phase on a first reveal, never on a warm switch.
            theme = 0xf8f0ea if light else 0x251712
            extra = [v for _,v in changes if v not in target]
            runs.append(dict(cover=cover, ms=changes[-1][0],
                             unexpected=bool(extra and (k != 0 or extra != [theme])),
                             changes=changes, samples=count))
        times = sorted(run['ms'] for run in runs[1:])
        print(tabs,'tabs, first',runs[0]['ms'],'warm median',round(statistics.median(times),2),
              'p95',times[(95*len(times)-1)//100], 'ms',flush=True)
        print('Total unexpected transitions:',sum(x['unexpected'] for x in runs))
        if '--restore' in sys.argv:
            u.ShowWindow(h,6)
            time.sleep(.35)
            u.ShowWindow(h,9)
            time.sleep(.8)
            if sample()!=target[i]:
                raise RuntimeError('Wrong color after restore')
            print('Restore: pass')
        return runs
    finally:
        if capture:
            g.SelectObject(mem,old)
            g.DeleteObject(w.HBITMAP(bmp))
            g.DeleteDC(w.HDC(mem))
        u.ReleaseDC(0,dc)
        u.PostMessageW(h,0x10,0,0)

if __name__=='__main__':
    exe=pathlib.Path(sys.argv[1]).resolve(strict=True)
    with http.server.ThreadingHTTPServer(('127.0.0.1',0),Page) as srv, tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as temp:
        threading.Thread(target=srv.serve_forever,daemon=True).start()
        cfg=pathlib.Path(temp)/'AvelloNative-QA02'
        cfg.mkdir()
        light = '--light' in sys.argv
        (cfg/'profile.json').write_text(json.dumps(dict(prefs=dict(light=light,auto_update=False))))
        urls=[f'http://127.0.0.1:{srv.server_port}/{i}' for i in range(tabs)]
        p=subprocess.Popen([str(exe),'--test-profile',*urls],env=dict(os.environ,LOCALAPPDATA=temp))
        try:
            data=measure(p,light)
            pathlib.Path('target',exe.stem+f'-{tabs}tabs'+('-capture' if '--capture' in sys.argv else '')+('-quick' if '--quick' in sys.argv else '')+('-light' if light else '-dark')+'-flicker.json').write_text(json.dumps(data))
        finally:
            try:
                p.wait(timeout=4)
            except subprocess.TimeoutExpired:
                p.terminate()
            srv.shutdown()
