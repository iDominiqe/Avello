(() => {
    if (window.top !== window) return;
    const NONCE = __AVELLO_NONCE__;
    // Only a new background document needs a first-paint signal.
    if (document.hidden && location.protocol !== 'about:') {
        try {
            const observer = new PerformanceObserver((list) => {
                if (!list.getEntries().some(e => e.name === 'first-paint')) return;
                observer.disconnect();
                // first-paint can precede presentation by the compositor.
                requestAnimationFrame(() => requestAnimationFrame(() =>
                    window.chrome.webview.postMessage(JSON.stringify({n: NONCE, t: 'firstFrame'}))));
            });
            observer.observe({type: 'paint', buffered: true});
        } catch {}
    }
    let lastReadyUrl = '';
    let lastSent = '';
    let timer = 0;
    const dirtyPasswords = new WeakSet();

    function isVisible(el) {
        if (!el || !el.isConnected || el.disabled || el.type === 'hidden') return false;
        if (!el.getClientRects().length) return false;
        const st = getComputedStyle(el);
        return st.visibility !== 'hidden' && st.display !== 'none';
    }

    function findPasswordInput(root, requireValue) {
        const list = Array.from((root || document).querySelectorAll('input[type="password"]')).filter(isVisible);
        const filtered = requireValue ? list.filter(el => el.value && el.value.length <= 512) : list;
        if (!filtered.length) return null;
        if (requireValue) {
            return filtered.find(el => (el.autocomplete || '').includes('new-password')) || filtered[filtered.length - 1];
        }
        return filtered[0];
    }

    function findUsernameInput(passEl) {
        const scope = passEl.form || passEl.closest('form, main, section, dialog, [role="dialog"]') || document;
        const inputs = Array.from(scope.querySelectorAll('input')).filter(el => {
            if (!isVisible(el) || el === passEl) return false;
            const t = (el.type || 'text').toLowerCase();
            return t === 'email' || t === 'text' || t === 'tel';
        });
        const before = inputs.filter(el => (el.compareDocumentPosition(passEl) & Node.DOCUMENT_POSITION_FOLLOWING) !== 0);
        const candidates = before.length ? before : inputs;
        let best = null;
        let bestScore = -1;
        for (let i = 0; i < candidates.length; i++) {
            const el = candidates[i];
            const ac = (el.autocomplete || '').toLowerCase();
            const type = (el.type || '').toLowerCase();
            const meta = `${el.name || ''} ${el.id || ''} ${el.placeholder || ''} ${el.getAttribute('aria-label') || ''}`;
            let score = i; // prefer closer preceding inputs on tie
            if (ac.includes('username') || ac.includes('email')) score += 100;
            if (type === 'email') score += 80;
            if (/user|login|email|mail|account|phone|nick/i.test(meta)) score += 50;
            if (score > bestScore) {
                bestScore = score;
                best = el;
            }
        }
        return best;
    }

    function post(obj) {
        try {
            window.chrome?.webview?.postMessage(JSON.stringify(obj));
        } catch {}
    }

    function detectReady() {
        const pass = findPasswordInput(document, false);
        if (!pass) return;
        const href = location.href;
        if (href && href !== lastReadyUrl) {
            lastReadyUrl = href;
            post({ t: 'ready', n: NONCE });
        }
    }

    function scheduleDetect() {
        clearTimeout(timer);
        timer = setTimeout(detectReady, 500);
    }

    function hasPasswordNode(node) {
        if (!node || node.nodeType !== 1) return false;
        if (node.tagName === 'INPUT') return (node.type || '').toLowerCase() === 'password';
        return !!node.querySelector?.('input[type="password"]');
    }

    const observer = new MutationObserver(mutations => {
        for (let i = 0; i < mutations.length; i++) {
            const added = mutations[i].addedNodes;
            for (let j = 0; j < added.length; j++) {
                if (hasPasswordNode(added[j])) {
                    scheduleDetect();
                    return;
                }
            }
        }
    });

    function captureFrom(container) {
        const pass = findPasswordInput(container || document, true) || findPasswordInput(document, true);
        if (!pass || !pass.value || pass.value.length > 512) return;
        const userEl = findUsernameInput(pass);
        const u = userEl ? userEl.value.trim().slice(0, 256) : '';
        const p = pass.value;
        const key = `${location.href}\0${u}\0${p}`;
        if (key === lastSent) return;
        lastSent = key;
        post({ t: 'submit', n: NONCE, u, p });
    }

    function hasDirtyPassword(container) {
        const list = Array.from((container || document).querySelectorAll('input[type="password"]'));
        return list.some(el => isVisible(el) && el.value && el.value.length <= 512 && dirtyPasswords.has(el));
    }

    for (const ev of ['input', 'change']) {
        document.addEventListener(ev, e => {
            if (e.isTrusted && e.target instanceof HTMLInputElement && e.target.type === 'password') {
                dirtyPasswords.add(e.target);
            }
        }, true);
    }

    document.addEventListener('submit', e => {
        if (e.target instanceof Element) captureFrom(e.target);
    }, true);

    document.addEventListener('keydown', e => {
        if (e.key === 'Enter' && e.target instanceof HTMLInputElement) {
            const container = e.target.form || e.target.closest('form, main, section, dialog, [role="dialog"]') || document;
            if (hasDirtyPassword(container) || findPasswordInput(container, true)) {
                captureFrom(container);
            }
        }
    }, true);

    document.addEventListener('click', e => {
        const target = e.target instanceof Element ? e.target.closest('button, input[type="submit"], [role="button"]') : null;
        if (!target) return;
        if (target.tagName === 'BUTTON') {
            const tp = (target.getAttribute('type') || 'submit').toLowerCase();
            if (tp !== 'submit') return;
        }
        const container = target.form || target.closest('form, main, section, dialog, [role="dialog"]') || document;
        if (hasDirtyPassword(container) || hasDirtyPassword(document)) {
            captureFrom(container);
        }
    }, true);

    addEventListener('pagehide', () => {
        if (hasDirtyPassword(document)) captureFrom(document);
    }, true);

    addEventListener('popstate', scheduleDetect, true);
    addEventListener('hashchange', scheduleDetect, true);

    const start = () => {
        if (document.documentElement) {
            observer.observe(document.documentElement, { childList: true, subtree: true });
        }
        detectReady();
    };
    if (document.readyState === 'loading') {
        document.addEventListener('DOMContentLoaded', start, { once: true });
    } else {
        start();
    }
})();
