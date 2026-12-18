// No field contents leave the document. Unknown capabilities prevent auto-sleep.
(() => {
    let edited = false, capture = true;
    const liveTracks = new Set();
    const peerRefs = new Set();
    for (const name of ['input', 'change', 'beforeinput', 'paste', 'drop']) {
        addEventListener(name, () => { edited = true }, true);
    }
    if (navigator.permissions) {
        Promise.all(['camera','microphone'].map(name => navigator.permissions.query({name})))
            .then(states => {
                const update = () => { capture = states.some(s => s.state === 'granted') };
                states.forEach(s => s.addEventListener('change', update));
                update();
            }).catch(() => {});
    }
    const trackStream = (stream) => {
        try {
            for (const tr of stream?.getTracks?.() || []) {
                if (tr.readyState === 'live') {
                    liveTracks.add(tr);
                    tr.addEventListener?.('ended', () => liveTracks.delete(tr), { once: true });
                }
            }
        } catch {}
        return stream;
    };
    const md = navigator.mediaDevices;
    if (md) {
        for (const method of ['getUserMedia', 'getDisplayMedia']) {
            if (typeof md[method] === 'function') {
                const orig = md[method].bind(md);
                try {
                    md[method] = (...args) => orig(...args).then(trackStream);
                } catch {}
            }
        }
    }
    if (typeof window.RTCPeerConnection === 'function' && typeof WeakRef === 'function') {
        const OrigRTC = window.RTCPeerConnection;
        try {
            window.RTCPeerConnection = new Proxy(OrigRTC, {
                construct(target, args, newTarget) {
                    const pc = Reflect.construct(target, args, newTarget);
                    const ref = new WeakRef(pc);
                    peerRefs.add(ref);
                    pc.addEventListener?.('connectionstatechange', () => {
                        if (pc.connectionState === 'closed' || pc.connectionState === 'failed') {
                            peerRefs.delete(ref);
                        }
                    });
                    return pc;
                }
            });
        } catch {}
    }
    const hasActiveCall = () => {
        for (const tr of liveTracks) {
            if (tr.readyState === 'live') return true;
            liveTracks.delete(tr);
        }
        for (const ref of peerRefs) {
            const pc = ref.deref();
            if (!pc || pc.connectionState === 'closed' || pc.connectionState === 'failed') {
                peerRefs.delete(ref);
                continue;
            }
            if (pc.connectionState === 'connected' || pc.connectionState === 'connecting' ||
                pc.iceConnectionState === 'connected' || pc.iceConnectionState === 'completed' ||
                pc.iceConnectionState === 'checking') {
                return true;
            }
        }
        return false;
    };
    Object.defineProperty(window, '__avelloCanSleep', { value: () => {
        if (edited || capture || hasActiveCall() ||
            typeof window.onbeforeunload === 'function' ||
            document.readyState !== 'complete' ||
            document.pictureInPictureElement || document.designMode === 'on' ||
            document.querySelector('iframe,frame,object,embed,[contenteditable],textarea,canvas')) return false;
        for (const el of document.querySelectorAll('audio,video')) {
            if (!el.paused || el.srcObject) return false;
        }
        for (const el of document.querySelectorAll('input,select')) {
            if (el.type !== 'hidden' && (el.value || el.checked)) return false;
        }
        return true;
    }});
})();
