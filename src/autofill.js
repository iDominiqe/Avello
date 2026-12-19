(() => {
    if (window.top !== window) return;
    const NONCE = __AVELLO_NONCE__;
    // A newly created controller may already be visible at document start.
    // Signal presentation for foreground and lazily restored tabs too.
    if (location.protocol !== 'about:') {
        try {
            const observer = new PerformanceObserver((list) => {
                if (!list.getEntries().some(e => e.name === 'first-paint')) return;
                observer.disconnect();
                // first-paint can precede presentation by the compositor.
                requestAnimationFrame(() => requestAnimationFrame(() =>
                    post({n: NONCE, t: 'firstFrame'})));
            });
            observer.observe({type: 'paint', buffered: true});
        } catch {}
    }
    let lastReadyUrl = '';
    let lastSent = '';
    let timer = 0;
    const dirtyPasswords = new WeakSet();
    let hasEdits = false;
    let pendingDetect = false;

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
        timer = 0;
        pendingDetect = document.hidden;
        const href = location.href;
        if (pendingDetect || !href || href === lastReadyUrl) return;
        if (findPasswordInput(document, false)) {
            lastReadyUrl = href;
            post({ t: 'ready', n: NONCE });
        }
    }

    function scheduleDetect() {
        if (timer || location.href === lastReadyUrl) return;
        if (document.hidden) {
            pendingDetect = true;
            return;
        }
        // Keep the first deadline even on a continuously updating feed.
        timer = setTimeout(detectReady, 500);
    }

    document.addEventListener('visibilitychange', () => {
        if (!document.hidden && pendingDetect) scheduleDetect();
    });

    const observer = new MutationObserver(mutations => {
        if (timer || pendingDetect || location.href === lastReadyUrl) return;
        for (const change of mutations) {
            for (const node of change.addedNodes) {
                if (node.nodeType !== 1) continue;
                // Only a container or a password input can introduce a form.
                // Do not search each subtree while the renderer is scrolling.
                if (node.firstElementChild || (node.tagName === 'INPUT' && node.type === 'password')) {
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
        if (!hasEdits) return false;
        const list = Array.from((container || document).querySelectorAll('input[type="password"]'));
        return list.some(el => isVisible(el) && el.value && el.value.length <= 512 && dirtyPasswords.has(el));
    }

    for (const ev of ['input', 'change']) {
        document.addEventListener(ev, e => {
            if (e.isTrusted && e.target instanceof HTMLInputElement && e.target.type === 'password') {
                hasEdits = true;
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
