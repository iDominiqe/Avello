import { useEffect, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';

const inflight = new Map<string, Promise<string | null>>();
const resolved = new Map<string, string | null>();

function extractHost(rawUrl: string): string {
  try {
    return new URL(rawUrl).hostname.toLowerCase();
  } catch {
    return '';
  }
}

/**
 * Generates an inline SVG monogram data URI locally with zero network requests.
 */
export function localMonogramFavicon(rawUrl: string, size = 32): string {
  const host = extractHost(rawUrl).replace(/^www\./, '');
  const letter = (host[0] || 'A').toUpperCase().replace(/[^A-Z0-9]/g, 'A');
  const hue = host
    .split('')
    .reduce((acc, ch) => (acc * 31 + ch.charCodeAt(0)) % 360, 210);
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${size} ${size}"><rect width="${size}" height="${size}" rx="${Math.round(size * 0.25)}" fill="hsl(${hue} 55% 42%)"/><text x="50%" y="54%" dominant-baseline="middle" text-anchor="middle" fill="#ffffff" font-family="system-ui,sans-serif" font-weight="600" font-size="${Math.round(size * 0.52)}">${letter}</text></svg>`;
  return `data:image/svg+xml,${encodeURIComponent(svg)}`;
}

/**
 * Resolves a cached or direct-origin favicon through the privacy-guarded Rust backend.
 * Never contacts external third-party favicon APIs and never fetches for incognito tabs.
 */
export function fetchPrivacyFavicon(rawUrl: string, incognito = false): Promise<string | null> {
  if ('__AVELLO_SELF_TEST__' in window || incognito || (!rawUrl.startsWith('http://') && !rawUrl.startsWith('https://'))) {
    return Promise.resolve(null);
  }
  const host = extractHost(rawUrl);
  if (!host) return Promise.resolve(null);
  if (resolved.has(host)) return Promise.resolve(resolved.get(host) ?? null);

  const pending = inflight.get(host);
  if (pending) return pending;

  const task = invoke<string | null>('fetch_favicon', { url: rawUrl, incognito: false })
    .then(uri => {
      const value = uri && uri.startsWith('data:image/') ? uri : null;
      if (resolved.size >= 256) {
        const oldest = resolved.keys().next().value;
        if (oldest) resolved.delete(oldest);
      }
      resolved.set(host, value);
      inflight.delete(host);
      return value;
    })
    .catch(() => {
      inflight.delete(host);
      return null;
    });

  inflight.set(host, task);
  return task;
}

/**
 * React hook that lazily populates direct-origin favicons for a list of URLs.
 */
export function usePrivacyFavicons(urls: string[], incognito = false): Record<string, string> {
  const [icons, setIcons] = useState<Record<string, string>>({});
  const key = urls.join('|');

  useEffect(() => {
    if (incognito || !key) return;
    let active = true;
    const list = key.split('|');
    for (const rawUrl of list) {
      if (!rawUrl.startsWith('http://') && !rawUrl.startsWith('https://')) continue;
      const host = extractHost(rawUrl);
      if (!host) continue;
      const mem = resolved.get(host);
      if (mem) {
        setIcons(prev => (prev[host] === mem ? prev : { ...prev, [host]: mem }));
        continue;
      }
      fetchPrivacyFavicon(rawUrl, false).then(uri => {
        if (active && uri) {
          setIcons(prev => (prev[host] === uri ? prev : { ...prev, [host]: uri }));
        }
      });
    }
    return () => {
      active = false;
    };
  }, [key, incognito]);

  return icons;
}

export function pickDisplayFavicon(
  rawUrl: string,
  explicit?: string,
  iconMap?: Record<string, string>,
  size = 32
): string {
  if (explicit && !explicit.includes('google.com/s2/favicons')) return explicit;
  const host = extractHost(rawUrl);
  if (host && iconMap?.[host]) return iconMap[host];
  const cached = host ? resolved.get(host) : null;
  if (cached) return cached;
  return localMonogramFavicon(rawUrl, size);
}
