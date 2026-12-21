function avelloPreload(config) {
    "use strict";
    const {origin, domain, extended, dwell} = config;
    const stopEvent = "avello:stop-preload";
    window.dispatchEvent(new Event(stopEvent));
    const used = Symbol.for("avello.preload.used");
    if (window !== top || location.origin !== origin || !document.head || document[used]) return;

    const sensitive = /(?:^|[./_-])(?:auth|oauth\d*|sso|sign[-_]?in|sign[-_]?out|sign[-_]?up|log[-_]?in|log[-_]?out|account[s]?|admin|private|checkout|cart|pay(?:ments?)?|bank(?:ing)?|order[s]?|password|reset|delete|remove|edit|unsubscribe|download|redirect|token|session|api|action|secure|billing|settings|profile|register|confirm|invite|verify|callback|wp-admin|wp-login)(?:[./_-]|$)/i;
    function safe(u) {
        return u.protocol === "https:" && !u.port && !u.password && !u.username &&
            !u.href.includes("?") && !u.href.includes("#") && !u.pathname.includes("%") &&
            !sensitive.test(u.hostname + u.pathname);
    }
    function available() {
        const net = navigator.connection;
        return !document.hidden && document.hasFocus() && navigator.onLine &&
            !net?.saveData && !/^(slow-2g|2g|3g)$/.test(net?.effectiveType) &&
            location.origin === origin && safe(location);
    }
    function candidate(link) {
        if (!link?.isConnected || !available() ||
            link.closest("form,[contenteditable]") ||
            link.matches("[download],[ping],[target],[onclick],[data-method],[role=button],[rel~=nofollow],[rel~=sponsored]")) return;
        let url;
        try { url = new URL(link.href); } catch { return; }
        if (!safe(url) || url.href === location.href) return;
        if (url.origin !== origin) {
            // Never prepare a connection to an arbitrary third party.
            if (![domain, "www." + domain, "docs." + domain, "blog." + domain].includes(url.hostname)) return;
            return {connect: url.origin};
        }
        if (!extended || !HTMLScriptElement.supports?.("speculationrules") ||
            !/^\/(?:docs|wiki|blog|articles|guides?)\/[a-z0-9_-]+(?:\/[a-z0-9_-]+)*\/?$/i.test(url.pathname)) return;
        return {page: url.href};
    }
    let pending, timer, hint;
    const events = new AbortController();
    const options = {signal: events.signal, capture: true, passive: true};
    function cancel() {
        clearTimeout(timer);
        pending = null;
    }
    function stop() {
        cancel();
        events.abort();
        hint?.remove();
    }
    function over(e) {
        if (!e.isTrusted || e.pointerType !== "mouse" || e.buttons || hint) return;
        const link = e.target.closest?.("a[href]");
        if (!link || pending === link) return;
        cancel();
        const destination = link.href;
        pending = link;
        timer = setTimeout(() => {
            if (pending !== link || link.href !== destination || !link.matches(":hover")) return;
            const target = candidate(link);
            if (!target || hint) return;
            try {
                if (target.connect) {
                    hint = document.createElement("link");
                    hint.rel = "preconnect";
                    hint.href = target.connect;
                } else {
                    hint = document.createElement("script");
                    hint.type = "speculationrules";
                    hint.textContent = JSON.stringify({prefetch:[{
                        source:"list", urls:[target.page], eagerness:"immediate", referrer_policy:"no-referrer"
                    }]});
                }
                document.head.appendChild(hint);
                document[used] = true;
            } catch { stop(); } // CSP or Trusted Types can reject the hint.
        }, dwell);
    }
    document.addEventListener("pointerover", over, options);
    document.addEventListener("pointerout", e => {
        if (pending && (!e.relatedTarget?.nodeType || !pending.contains(e.relatedTarget))) cancel();
    }, options);
    document.addEventListener("pointerdown", cancel, options);
    document.addEventListener("visibilitychange", cancel, options);
    window.addEventListener("blur", cancel, options);
    window.addEventListener("pagehide", stop, options);
    window.addEventListener(stopEvent, stop, options);
}
