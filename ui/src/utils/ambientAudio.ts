// Zero-network Web Audio Focus Soundscape & Custom Audio Stream Player
// Syncs live state across the New Tab Music Widget and Avello Island.

export interface AudioTrack {
  id: string;
  title: string;
  subtitle: string;
  kind: 'synth-rain' | 'synth-cosmos' | 'synth-focus' | 'synth-lofi' | 'url';
  url?: string;
}

export const BUILTIN_TRACKS: AudioTrack[] = [
  { id: 'rain', title: 'Тёплый дождь', subtitle: 'Генератор фокуса • 0 Б трафика', kind: 'synth-rain' },
  { id: 'cosmos', title: 'Глубокий космос', subtitle: 'Пространственный эмбиент', kind: 'synth-cosmos' },
  { id: 'lofi', title: 'Avello Lo-Fi Pad', subtitle: 'Спокойный ритм для работы', kind: 'synth-lofi' },
  { id: 'focus', title: 'Альфа-волны 432 Гц', subtitle: 'Концентрация и чтение', kind: 'synth-focus' },
];

export interface AudioState {
  playing: boolean;
  track: AudioTrack;
  volume: number;
  customUrl?: string;
}

type Listener = (state: AudioState) => void;

class AmbientAudioController {
  private ctx: AudioContext | null = null;
  private stopFns: Array<() => void> = [];
  private htmlAudio: HTMLAudioElement | null = null;
  private listeners = new Set<Listener>();
  private state: AudioState = {
    playing: false,
    track: BUILTIN_TRACKS[0],
    volume: 0.45,
  };

  getState(): AudioState {
    return this.state;
  }

  subscribe(fn: Listener): () => void {
    this.listeners.add(fn);
    fn(this.state);
    return () => {
      this.listeners.delete(fn);
    };
  }

  private emit() {
    for (const fn of this.listeners) fn(this.state);
  }

  private stopSound() {
    for (const stop of this.stopFns) {
      try {
        stop();
      } catch {
        // Ignore cleanup errors
      }
    }
    this.stopFns = [];
    if (this.htmlAudio) {
      this.htmlAudio.pause();
    }
  }

  private startTrackSound(track: AudioTrack, volume: number) {
    this.stopSound();
    if (track.kind === 'url' && track.url) {
      if (!this.htmlAudio) {
        this.htmlAudio = new Audio();
        this.htmlAudio.loop = true;
      }
      this.htmlAudio.src = track.url;
      this.htmlAudio.volume = volume;
      this.htmlAudio.play().catch(() => {});
      return;
    }

    const AudioCtx = window.AudioContext || (window as unknown as { webkitAudioContext: typeof AudioContext }).webkitAudioContext;
    if (!AudioCtx) return;
    if (!this.ctx) this.ctx = new AudioCtx();
    if (this.ctx.state === 'suspended') {
      void this.ctx.resume();
    }
    const ctx = this.ctx;
    const master = ctx.createGain();
    master.gain.value = volume * 0.28;
    master.connect(ctx.destination);

    if (track.kind === 'synth-rain') {
      const len = ctx.sampleRate * 2;
      const buf = ctx.createBuffer(1, len, ctx.sampleRate);
      const data = buf.getChannelData(0);
      let b0 = 0;
      let b1 = 0;
      for (let i = 0; i < len; i++) {
        const white = Math.random() * 2 - 1;
        b0 = 0.98 * b0 + white * 0.04;
        b1 = 0.85 * b1 + b0 * 0.25;
        data[i] = b1 * 0.65;
      }
      const src = ctx.createBufferSource();
      src.buffer = buf;
      src.loop = true;
      const filter = ctx.createBiquadFilter();
      filter.type = 'lowpass';
      filter.frequency.value = 950;
      src.connect(filter);
      filter.connect(master);
      src.start();
      this.stopFns.push(() => {
        src.stop();
        src.disconnect();
        master.disconnect();
      });
      return;
    }

    const freqs =
      track.kind === 'synth-cosmos'
        ? [110, 164.81, 220, 277.18]
        : track.kind === 'synth-lofi'
        ? [146.83, 174.61, 220, 261.63]
        : [216, 432, 436];
    const oscs: OscillatorNode[] = [];
    for (let i = 0; i < freqs.length; i++) {
      const osc = ctx.createOscillator();
      const gain = ctx.createGain();
      osc.type = i === 0 ? 'sine' : 'triangle';
      osc.frequency.value = freqs[i];
      gain.gain.value = i === 0 ? 0.45 : 0.18;
      osc.connect(gain);
      gain.connect(master);
      osc.start();
      oscs.push(osc);
    }
    this.stopFns.push(() => {
      for (const osc of oscs) {
        osc.stop();
        osc.disconnect();
      }
      master.disconnect();
    });
  }

  toggle() {
    const next = !this.state.playing;
    if (next) {
      this.startTrackSound(this.state.track, this.state.volume);
    } else {
      this.stopSound();
    }
    this.state = { ...this.state, playing: next };
    this.emit();
  }

  selectTrack(track: AudioTrack, autoPlay = true) {
    this.state = { ...this.state, track, playing: autoPlay };
    if (autoPlay) {
      this.startTrackSound(track, this.state.volume);
    } else {
      this.stopSound();
    }
    this.emit();
  }

  nextTrack() {
    const idx = BUILTIN_TRACKS.findIndex(t => t.id === this.state.track.id);
    const next = BUILTIN_TRACKS[(idx + 1) % BUILTIN_TRACKS.length];
    this.selectTrack(next, true);
  }

  setVolume(vol: number) {
    const clamped = Math.max(0, Math.min(1, vol));
    this.state = { ...this.state, volume: clamped };
    if (this.htmlAudio) {
      this.htmlAudio.volume = clamped;
    }
    if (this.state.playing) {
      this.startTrackSound(this.state.track, clamped);
    }
    this.emit();
  }

  playCustomUrl(url: string, title = 'Аудиопоток') {
    const clean = url.trim();
    if (!clean) return;
    this.selectTrack({ id: 'custom', title, subtitle: clean, kind: 'url', url: clean }, true);
  }

  pause() {
    if (!this.state.playing) return;
    this.stopSound();
    this.state = { ...this.state, playing: false };
    this.emit();
  }
}

export const ambientAudio = new AmbientAudioController();
