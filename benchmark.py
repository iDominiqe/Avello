"""Run with Python 3.12 + psutil on Windows. Each trial owns a new temporary profile."""
from http.server import ThreadingHTTPServer, BaseHTTPRequestHandler
import sys, os, subprocess, time, threading, tempfile, json, statistics, pathlib
import psutil

root=pathlib.Path(__file__).resolve().parent
apps={'Chrome':pathlib.Path(os.environ['ProgramFiles'])/'Google/Chrome/Application/chrome.exe',
      'Edge':pathlib.Path(os.environ['ProgramFiles(x86)'])/'Microsoft/Edge/Application/msedge.exe',
      'Previous':root/'target/release/v041.exe','Before':root/'target/release/baseline.exe','Avello':root/'target/release/AvelloNative.exe'}
page=b"""<!doctype html><meta charset=utf-8><title>Avello benchmark</title>
<style>body{background:#15223d;color:#fff;font:18px Segoe UI;margin:5%}article{background:#203554;margin:10px;padding:18px;border-radius:12px}</style>
<h1>Avello / Browser benchmark</h1><div id=feed></div><script>
document.title+=' '+location.pathname;
feed.innerHTML=Array.from({length:300},(_,i)=>'<article><b>Article '+i+'</b> &nbsp; Local test page &middot; Windows x64</article>').join('');
const report=(s)=>navigator.sendBeacon('/'+s+location.pathname);
report('loaded');
new PerformanceObserver(l=>{if(l.getEntries().some(e=>e.name==='first-contentful-paint'))report('paint')}).observe({type:'paint',buffered:true});
document.onvisibilitychange=()=>{let t=Date.now();report(document.hidden?'hidden/'+t:'visible/'+t);if(!document.hidden)requestAnimationFrame(()=>report('frame/'+Date.now()))};
setInterval(()=>{feed.firstChild.dataset.tick=Date.now();report('tick')},2000);
</script>"""
events=[]
class LabServer(ThreadingHTTPServer):
    request_queue_size=128

class Handler(BaseHTTPRequestHandler):
    def log_message(self,*args): pass
    def do_GET(self):
        data=page if self.path[1:].isdigit() else b''
        self.send_response(200 if data else 404)
        self.send_header('Content-Type','text/html')
        self.send_header('Content-Length',str(len(data)))
        self.end_headers()
        self.wfile.write(data)
    def do_POST(self):
        events.append((time.perf_counter(),self.path))
        self.send_response(204)
        self.end_headers()

def snapshot(parent):
    sample={}
    for p in [parent]+parent.children(recursive=True):
        try:
            with p.oneshot():
                m=p.memory_info()
                t=p.cpu_times()
                sample[p.pid]=(m.rss,m.private,t.user+t.system)
        except psutil.Error: pass
    return sample

def measure(p):
    start=time.perf_counter()
    samples=[snapshot(p)]
    for _ in range(6):
        time.sleep(.5)
        samples.append(snapshot(p))
    seconds=time.perf_counter()-start
    cpu=sum(max(0,b[k][2]-a[k][2]) for a,b in zip(samples,samples[1:]) for k in a.keys() & b.keys())
    ram=[round(statistics.median(sum(v[i] for v in s.values()) for s in samples)/1048576,1) for i in range(2)]
    return dict(rss=ram[0],private=ram[1],cpu=round(cpu/seconds*100/psutil.cpu_count(),3),processes=len(samples[-1]))

def trial(name,n,wait):
    events.clear()
    server=LabServer(('127.0.0.1',0),Handler)
    threading.Thread(target=server.serve_forever,daemon=True).start()
    with tempfile.TemporaryDirectory(prefix='AvelloLab-',ignore_cleanup_errors=True) as temp:
        env=os.environ.copy()
        args=[str(apps[name])]
        if name in ('Avello','Before','Previous'):
            env['LOCALAPPDATA']=temp
            folder=pathlib.Path(temp)/'AvelloNative-QA02'
            folder.mkdir()
            (folder/'profile.json').write_text('{"prefs":{"sleep_minutes":1,"mode":"Eco"}}')
            args+=['--test-profile']
        else:
            args+=['--user-data-dir='+temp,'--no-first-run','--no-default-browser-check','--start-maximized','--disable-background-mode','--disable-sync']
        args+=[f'http://127.0.0.1:{server.server_port}/{i}' for i in range(n)]
        start=time.perf_counter()
        proc=psutil.Popen(args,env=env)
        try:
            def count(key,after=0):
                return len({path for at,path in events if path.startswith('/'+key+'/') and at>after})
            while time.perf_counter()-start<25 and (count('loaded')<n or not count('paint')):
                time.sleep(.05)
            paint=next((round((t-start)*1000) for t,s in events if s.startswith('/paint/')),None)
            time.sleep(4)
            result=dict(browser=name,tabs=n,loaded=count('loaded'),paint_ms=paint,**measure(proc))
            print(json.dumps(result),flush=True)
            if wait:
                time.sleep(wait)
                result['later']=measure(proc)
                result['later']['timer_tabs']=count('tick',time.perf_counter()-6)
                print(json.dumps(result),flush=True)
            with (root/'target/results.jsonl').open('a') as f: print(json.dumps(result),file=f)
            with (root/'target/events.jsonl').open('a') as f: print(json.dumps([name,n,events]),file=f)
        finally:
            children=proc.children(recursive=True) if proc.is_running() else []
            if proc.is_running(): proc.terminate()
            for p in children:
                try: p.terminate()
                except psutil.NoSuchProcess: pass
            psutil.wait_procs(children+[proc],timeout=3)
            server.shutdown()
            server.server_close()
if __name__=='__main__':
    for job in sys.argv[1:]:
        name,n,*delay=job.split(':')
        try:
            trial(name,int(n),int(delay[0]) if delay else 0)
        except psutil.NoSuchProcess:
            print(name, 'closed before sampling completed',flush=True)
