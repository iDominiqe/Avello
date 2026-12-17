// No field contents leave the document. Unknown capabilities prevent auto-sleep.
(() => {
    let edited = false, capture = true;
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
    Object.defineProperty(window, '__avelloCanSleep', { value: () => {
        if (edited || capture || document.readyState !== 'complete' ||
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
