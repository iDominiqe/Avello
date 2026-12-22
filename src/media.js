// Report media state without sending URLs, titles or page content.
// Poll only during playback or when the open panel requests fresh counters.
(() => {
    const bridge = window.chrome?.webview;
    if (!bridge) return;
    const post = bridge.postMessage.bind(bridge);
    const prefix = __AV_MEDIA__;
    const players = new Set();
    let current, fitted, sheet, waitSince = 0, failure = 0, preferredVolume;
    let pending = false, watch = 0, last = '', expect = '', fitTimer = 0;
    const isPlaying = el => !!el && !el.paused && !el.ended && !el.error;
    const volume = el => Math.round(el.volume * 100);
    const send = data => {
        const body = JSON.stringify(data);
        if (last === body) return;
        last = body;
        try { post(prefix + body); } catch {}
    };
    function clearFit() {
        clearInterval(fitTimer);
        expect = '';
        if (sheet) {
            document.adoptedStyleSheets = document.adoptedStyleSheets.filter(s => s !== sheet);
            sheet = null;
        }
        if (fitted) {
            fitted.removeAttribute('data-avello-mini');
            fitted = null;
        }
    }
    function fit(el) {
        clearFit();
        if (!el?.isConnected || !document.documentElement) return false;
        try {
            sheet = new CSSStyleSheet();
            sheet.replaceSync(
                'html:root,html:root body{overflow:hidden!important;background:#000!important;margin:0!important}' +
                'html:root body *{visibility:hidden!important;pointer-events:none!important}' +
                'html:root :has([data-avello-mini]),html:root{transform:none!important;filter:none!important;' +
                'perspective:none!important;contain:none!important;clip-path:none!important;opacity:1!important;' +
                'content-visibility:visible!important;will-change:auto!important;overflow:visible!important}' +
                'html:root body [data-avello-mini]{position:fixed!important;inset:0!important;display:block!important;' +
                'visibility:visible!important;transform:none!important;object-fit:contain!important;background:#000!important;' +
                'margin:0!important;padding:0!important;max-width:none!important;max-height:none!important;' +
                'min-height:0!important;min-width:0!important;border:0!important;width:100vw!important;' +
                'height:100vh!important;z-index:2147483647!important}'
            );
            fitted = el;
            el.setAttribute('data-avello-mini', '');
            document.adoptedStyleSheets = [...document.adoptedStyleSheets, sheet];
            return true;
        } catch { clearFit(); return false; }
    }
    // A direct child may identify its iframe only during an explicit host
    // request. The short-lived key is independent of the reporting prefix.
    if (top === window) addEventListener('message', e => {
        if (!expect || e.data !== expect || !e.source) return;
        for (const f of document.querySelectorAll('iframe')) {
            if (f.contentWindow === e.source) { fit(f); break; }
        }
    });
    const MEDIA_EXT = /\.(mp4|webm|mov|m4v|mkv|mp3|m4a|ogg|opus|wav|flac|aac)(?:$|[?#])/i;
    const safeName = raw => String(raw || '').replace(/[<>:"/\\|?*\x00-\x1f]/g, ' ').replace(/\s+/g, ' ').trim().slice(0, 80);
    const guessName = (src, video) => {
        try {
            const u = new URL(src, location.href);
            const last = decodeURIComponent(u.pathname.split('/').pop() || '');
            const clean = safeName(last);
            if (clean && MEDIA_EXT.test(clean)) return clean;
        } catch {}
        const base = safeName(document.title) || (video ? 'video' : 'audio');
        const ext = video ? '.mp4' : '.mp3';
        return base.toLowerCase().endsWith(ext) ? base : base + ext;
    };
    const sendDl = data => {
        try { post(prefix + 'DL:' + JSON.stringify(data)); } catch {}
    };
    const MANIFEST_RE = /\.(m3u8|mpd)(?:$|[?#])/i;
    const POST_LINK_RE = /\/(?:comments|status|watch|shorts|reel|reels|video|videos|clip|clips|pin)\b/i;
    const absHttp = raw => {
        if (!raw || typeof raw !== 'string') return '';
        try {
            const u = new URL(raw.trim(), location.href);
            return (u.protocol === 'http:' || u.protocol === 'https:') ? u.href : '';
        } catch { return ''; }
    };
    const VREDDIT_RE = /https?:\/\/v\.redd\.it\/([a-z0-9]+)/i;
    const findStreamContext = el => {
        let postUrl = '';
        let manifest = '';
        let postTitle = '';
        const extractRedditId = raw => {
            const m = String(raw || '').match(/(?:^|[^a-z0-9])t3_([a-z0-9]+)/i);
            return m ? 'https://www.reddit.com/comments/' + m[1] + '/' : '';
        };
        const checkMediaHint = raw => {
            if (!raw || typeof raw !== 'string') return;
            const vm = raw.match(VREDDIT_RE);
            if (vm && !manifest) manifest = 'https://v.redd.it/' + vm[1] + '/HLSPlaylist.m3u8';
        };
        const UI_LABEL_RE = /^(?:pause|play|mute|unmute|fullscreen|volume|seek|video player|youtube|проигрыватель|плеер|воспроизвести|пауза)/i;
        checkMediaHint(el.currentSrc || el.src || el.getAttribute?.('poster'));
        let cur = el;
        for (let depth = 0; cur && depth < 28; depth++) {
            if (cur.nodeType === 1) {
                if (!postTitle) {
                    const pt = cur.getAttribute?.('post-title')
                        || ((cur.tagName === 'ARTICLE' || cur.tagName === 'SHREDDIT-POST') ? cur.getAttribute?.('aria-label') : '')
                        || cur.querySelector?.('h1, [data-test-id="pin-title"]')?.textContent
                        || '';
                    const cleanPt = safeName(pt);
                    if (cleanPt.length >= 3 && !UI_LABEL_RE.test(cleanPt)) postTitle = cleanPt;
                }
                if (!postUrl) {
                    const perm = cur.getAttribute?.('permalink') || cur.getAttribute?.('content-href') || cur.getAttribute?.('data-permalink');
                    const pAbs = absHttp(perm);
                    if (pAbs && POST_LINK_RE.test(pAbs)) postUrl = pAbs;
                    else if (!postUrl) {
                        const tid = extractRedditId(cur.getAttribute?.('thing-id') || cur.id);
                        if (tid) postUrl = tid;
                    }
                }
                if (!manifest) {
                    for (const attr of ['src', 'data-hls', 'data-mpd', 'data-src', 'data-video-url', 'packaged-media-json', 'poster']) {
                        const v = cur.getAttribute?.(attr);
                        if (!v) continue;
                        if (attr === 'packaged-media-json' && v.includes('http')) {
                            const m = v.match(/https?:\/\/[^"'\s\\]+?\.(?:m3u8|mpd|mp4)[^"'\s\\]*/i);
                            if (m && !manifest) manifest = absHttp(m[0]);
                            checkMediaHint(v);
                        } else {
                            const u = absHttp(v);
                            if (u && (MANIFEST_RE.test(u) || MEDIA_EXT.test(u))) { manifest = u; break; }
                            checkMediaHint(v);
                        }
                    }
                }
                const tag = cur.tagName;
                if (!postUrl && (tag === 'ARTICLE' || tag === 'SHREDDIT-POST' || cur.getAttribute?.('role') === 'article' || cur.getAttribute?.('data-testid') === 'tweet')) {
                    const links = cur.querySelectorAll?.('a[href]') || [];
                    for (const a of links) {
                        const u = absHttp(a.getAttribute('href'));
                        if (u && POST_LINK_RE.test(u)) { postUrl = u; break; }
                    }
                }
            }
            cur = cur.assignedSlot || cur.parentElement || (cur.getRootNode?.()?.host || null);
        }
        if (!manifest) {
            try {
                const entries = performance.getEntriesByType('resource');
                for (let i = entries.length - 1; i >= 0; i--) {
                    const name = entries[i]?.name || '';
                    if (MANIFEST_RE.test(name)) {
                        const u = absHttp(name);
                        if (u) { manifest = u; break; }
                    }
                }
            } catch {}
        }
        const pageUrl = postUrl || absHttp(location.href);
        return { pageUrl, fallbackUrl: manifest, postTitle };
    };
    const pick = el => {
        if (el !== current) { current = el; waitSince = 0; failure = 0; }
    };
    function report() {
        pending = false;
        clearTimeout(watch);
        for (const el of players) if (!el.isConnected || el.ended) players.delete(el);
        if (!players.has(current)) pick(null);
        if (!isPlaying(current)) {
            const playing = Array.from(players).find(isPlaying);
            if (playing || !current) pick(playing || Array.from(players).pop());
        }
        const el = current;
        if (!el) {
            if (!(fitted instanceof HTMLIFrameElement)) clearFit();
            send(null);
            return;
        }
        if (fitted instanceof HTMLVideoElement && fitted !== el) {
            clearFit();
            send(null);
        }
        const active = isPlaying(el);
        const video = el instanceof HTMLVideoElement;
        const q = video && el.getVideoPlaybackQuality?.();
        const rect = video && el.getBoundingClientRect();
        const wait = active && el.readyState < 3;
        if (!wait) waitSince = 0;
        else if (!waitSince) waitSince = performance.now();
        const at = Math.max(0, Math.floor(el.currentTime || 0));
        const duration = Number.isFinite(el.duration) ? Math.max(0,Math.floor(el.duration)) : 0;
        const canFit = video && !!el.videoWidth && !el.disablePictureInPicture &&
            !document.pictureInPictureElement && !document.fullscreenElement &&
            el.getRootNode() === document && (top === window || top === parent) &&
            (document.permissionsPolicy || document.featurePolicy)?.allowsFeature?.('picture-in-picture') !== false;
        send({video,active,wait,at,duration,muted:el.muted,volume:volume(el),
            width:el.videoWidth || 0,height:el.videoHeight || 0,
            frames:q?.totalVideoFrames || 0,drops:q?.droppedVideoFrames || 0,
            code:el.error?.code || failure || (wait && performance.now()-waitSince>=8000 ? 5 : 0),
            fit:canFit, visible:!!(canFit && rect.width>=240 && rect.height>=132 &&
                rect.right>0 && rect.bottom>0 && rect.left<innerWidth && rect.top<innerHeight)});
        // A detached, silently playing element may never fire pause.
        if (active) watch = setTimeout(report, wait ? 2100 : 5000);
    }
    function schedule() {
        if (!pending) { pending = true; queueMicrotask(report); }
    }
    function event(e) {
        const el = e.target;
        if (!e.isTrusted || !(el instanceof HTMLMediaElement)) return;
        if (e.type === 'emptied' || e.type === 'ended') {
            players.delete(el);
        } else {
            if (!players.has(el) && !['play','playing','error'].includes(e.type)) return;
            players.add(el);
            if (e.type==='play' && preferredVolume !== undefined && !el.muted) {
                el.volume=preferredVolume;
            }
            if (e.type==='play' || e.type==='playing' || !isPlaying(current)) pick(el);
            if (el === current && e.type==='playing') failure = 0;
        }
        schedule();
    }
    for (const type of ['play','playing','waiting','pause','ended','error','emptied','seeked',
        'loadedmetadata','volumechange','resize','enterpictureinpicture','leavepictureinpicture']) {
        document.addEventListener(type,event,true);
    }
    document.addEventListener('fullscreenchange',schedule,true);
    addEventListener('pagehide',()=>{clearFit();clearTimeout(watch);send(null);});
    addEventListener('pageshow',()=>{if (players.size) schedule();});
    bridge.addEventListener('message', e => {
        const msg=e.data;
        if (msg?.channel !== 'avello.media') return;
        const {op,value,key}=msg;
        if (op==='restore') {clearFit();return;}
        if (op==='expect' && top===window) {
            clearFit(); expect=key;
            setTimeout(()=>{if(expect===key)expect='';},1800);
            return;
        }
        const el=current;
        if (!el) {if(op==='mini') send(null);return;}
        try {
            if (op==='toggle') {
                failure=0;
                if (isPlaying(el)) el.pause();
                else el.play().catch(()=>{failure=6;schedule();});
            } else if (op==='volume') {
                preferredVolume=value/100;
                for (const player of players) player.volume=preferredVolume;
                if (value>0) el.muted=false;
            } else if (op==='seek' && Number.isFinite(el.duration)) {
                el.currentTime=Math.min(el.duration,Math.max(0,el.currentTime+value));
            } else if (op==='download') {
                const video = el instanceof HTMLVideoElement;
                const src = (el.currentSrc || el.src || el.querySelector('source[src]')?.src || '').trim();
                if (!src) { sendDl({kind:'none',url:'',filename:'',video}); return; }
                const ctx = findStreamContext(el);
                const filename = ctx.postTitle
                    ? (ctx.postTitle + (video ? '.mp4' : '.mp3'))
                    : guessName(src, video);
                if (src.startsWith('blob:') || src.startsWith('data:')) {
                    fetch(src).then(r => r.blob()).then(b => {
                        const obj = URL.createObjectURL(b);
                        const a = document.createElement('a');
                        a.href = obj;
                        a.download = filename;
                        a.style.display = 'none';
                        (document.body || document.documentElement).appendChild(a);
                        a.click();
                        setTimeout(() => { a.remove(); URL.revokeObjectURL(obj); }, 4000);
                        sendDl({kind:'ok',url:'',filename,video});
                    }).catch(() => sendDl({
                        kind:'stream',
                        url:'',
                        filename,
                        video,
                        page_url: ctx.pageUrl,
                        fallback_url: ctx.fallbackUrl
                    }));
                    return;
                }
                sendDl({kind:'http',url:src,filename,video,page_url:ctx.pageUrl,fallback_url:ctx.fallbackUrl});
                return;
            } else if (op==='mini') {
                if (el.disablePictureInPicture || !el.videoWidth || !fit(el)) {
                    failure=7;
                } else if (top!==window) {
                    parent.postMessage(key,'*');
                    let left=5;
                    fitTimer=setInterval(()=>{
                        parent.postMessage(key,'*');
                        if (--left===0) clearInterval(fitTimer);
                    },100);
                }
            }
        } catch { failure=op==='mini'?7:6; }
        schedule();
    });
})();
