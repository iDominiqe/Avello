import { useEffect, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { Activity, Cpu, Layers, MemoryStick } from 'lucide-react';

type Sample = { memory: number; cpu: number; available: number; total: number; loaded: number };

export function PerformanceMonitor() {
  const [sample, setSample] = useState<Sample>();
  const [cpuReady, setCpuReady] = useState(false);
  const [offline, setOffline] = useState(false);
  useEffect(() => {
    let disposed = false;
    let busy = false;
    let seen = false;
    const refresh = async () => {
      if (document.hidden || busy) return;
      busy = true;
      try {
        const next = await invoke<Sample>('resource_usage');
        if (!disposed) {
          setSample(next);
          setOffline(false);
          setCpuReady(seen);
          seen = true;
        }
      } catch {
        if (!disposed) setOffline(true);
      } finally { busy = false; }
    };
    void refresh();
    const timer = window.setInterval(refresh, 3000);
    return () => { disposed = true; window.clearInterval(timer); };
  }, []);
  const format = (mb: number) => mb >= 1024 ? (mb / 1024).toFixed(1) + ' ГБ' : mb + ' МБ';
  return (
    <section className="vision-glass-card av-resources" aria-label="Монитор ресурсов">
      <header><Activity size={17} /> Ресурсы Avello
        <small>{offline ? 'Нет данных' : 'Обновление каждые 3 с'}</small>
      </header>
      <dl>
        <div><dt><Cpu size={15} /> Процессор</dt><dd>{sample && cpuReady ? sample.cpu.toFixed(1) + ' %' : '—'}</dd></div>
        <div><dt><MemoryStick size={15} /> Память</dt><dd>{sample ? format(sample.memory) : '—'}</dd></div>
        <div><dt><Layers size={15} /> Страницы в памяти</dt><dd>{sample?.loaded ?? '—'}</dd></div>
      </dl>
      {sample && sample.total > 0 && <>
        <progress max={sample.total} value={sample.total - sample.available} aria-label="Занято памяти в системе" />
        <footer>Свободно {format(sample.available)} из {format(sample.total)} в системе</footer>
      </>}
    </section>
  );
}
