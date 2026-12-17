(() => {
    if (window.top !== window || !/(^|\.)youtube\.com\.?$/i.test(location.hostname)) return;
    const id = 'avello-youtube-filter';
    if (document.getElementById(id) || !document.documentElement) return;
    const style = document.createElement('style');
    style.id = id;
    style.textContent = [
        'ytd-ad-slot-renderer', 'ytd-promoted-sparkles-web-renderer',
        'ytd-promoted-video-renderer', 'ytd-in-feed-ad-layout-renderer',
        'ytd-display-ad-renderer', 'ytd-companion-slot-renderer',
        'ytd-banner-promo-renderer', 'ytd-action-companion-ad-renderer',
        'ytm-promoted-sparkles-web-renderer', 'ytm-ad-slot-renderer',
        'ytd-rich-item-renderer:has(ytd-ad-slot-renderer)',
        '#masthead-ad', '#player-ads', '.ytp-ad-overlay-container'
    ].join(',') + '{display:none!important}';
    (document.head || document.documentElement).appendChild(style);
    let player, retry, lastClick = -Infinity;
    function skip() {
        clearTimeout(retry);
        if (!player?.isConnected || !player.classList.contains('ad-showing')) return;
        const buttons = player.querySelectorAll(
            'button.ytp-skip-ad-button, button.ytp-ad-skip-button, button.ytp-ad-skip-button-modern, .ytp-ad-skip-button-container button'
        );
        for (const b of buttons) {
            if (b.disabled || b.closest('[aria-disabled="true"], [aria-hidden="true"], [hidden]') ||
                !b.getClientRects().length || getComputedStyle(b).visibility !== 'visible') continue;
            if (performance.now() - lastClick > 1000) {
                lastClick = performance.now();
                b.click();
            }
            break;
        }
        if (player?.classList.contains('ad-showing')) retry = setTimeout(skip, 350);
    }
    const active = new MutationObserver(skip);
    function bind() {
        const next = document.getElementById('movie_player');
        if (next === player) return;
        active.disconnect();
        player = next;
        lastClick = -Infinity;
        if (player) active.observe(player, {attributes: true, attributeFilter: ['class']});
        skip();
    }
    // YouTube reuses the document. Rebind on navigation or media creation.
    const events = ['yt-navigate-finish','yt-player-updated','loadedmetadata','playing'];
    for (const event of events) document.addEventListener(event, bind, true);
    style.addEventListener('avello-stop', () => {
        active.disconnect();
        clearTimeout(retry);
        for (const event of events) document.removeEventListener(event, bind, true);
        player = null;
        style.remove();
    }, {once: true});
    bind();
})();
