(() => {
    if (window.top !== window || !/(^|\.)(youtube|youtube-nocookie)\.com\.?$/i.test(location.hostname)) return;
    const id = 'avello-youtube-filter';
    if (document.getElementById(id) || !document.documentElement) return;
    const style = document.createElement('style');
    style.id = id;
    style.textContent = [
        'ytd-ad-slot-renderer', 'ytd-promoted-sparkles-web-renderer',
        'ytd-promoted-video-renderer', 'ytd-in-feed-ad-layout-renderer',
        'ytd-display-ad-renderer', 'ytd-companion-slot-renderer',
        'ytd-banner-promo-renderer', 'ytd-action-companion-ad-renderer',
        'ytd-statement-banner-renderer',
        'ytd-engagement-panel-section-list-renderer[target-id="engagement-panel-ads"]',
        'ytm-promoted-sparkles-web-renderer', 'ytm-ad-slot-renderer',
        'ad-slot-renderer',
        'ytd-rich-item-renderer:has(ytd-ad-slot-renderer)',
        '#masthead-ad', '#player-ads',
        '.ytp-ad-overlay-container', '.ytp-ad-module',
        '.ytp-ad-player-overlay', '.ytp-ad-player-overlay-layout',
        '.ytp-ad-image-overlay', '.ytp-ad-action-interstitial',
        '.ytp-ad-text-overlay'
    ].join(',') + '{display:none!important}';
    (document.head || document.documentElement).appendChild(style);
    let player, retry, lastClick = -Infinity;
    let savedAudio = null;
    function restoreVideo() {
        if (!savedAudio) return;
        const v = document.querySelector('#movie_player video');
        if (v) {
            try {
                v.muted = savedAudio.muted;
                if (savedAudio.rate > 0 && savedAudio.rate <= 4) v.playbackRate = savedAudio.rate;
            } catch {}
        }
        savedAudio = null;
    }
    function skip() {
        clearTimeout(retry);
        const isAd = player?.isConnected && (
            player.classList.contains('ad-showing') ||
            player.classList.contains('ad-interrupting')
        );
        if (!isAd) {
            restoreVideo();
            return;
        }
        const buttons = player.querySelectorAll(
            'button.ytp-skip-ad-button, button.ytp-ad-skip-button, button.ytp-ad-skip-button-modern, .ytp-ad-skip-button-container button, .ytp-skip-ad-button'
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
        const v = player.querySelector('video');
        if (v) {
            if (!savedAudio) savedAudio = { muted: v.muted, rate: v.playbackRate || 1 };
            try {
                v.muted = true;
                if (v.playbackRate < 16) v.playbackRate = 16;
                if (Number.isFinite(v.duration) && v.duration > 0 && v.currentTime < v.duration - 0.15) {
                    v.currentTime = v.duration;
                }
            } catch {}
        }
        retry = setTimeout(skip, 250);
    }
    const active = new MutationObserver(skip);
    function bind() {
        const next = document.getElementById('movie_player');
        if (next === player) return;
        active.disconnect();
        restoreVideo();
        player = next;
        lastClick = -Infinity;
        if (player) active.observe(player, {attributes: true, attributeFilter: ['class']});
        skip();
    }
    // YouTube reuses the document. Rebind on navigation or media creation.
    const events = ['yt-navigate-finish', 'yt-player-updated', 'loadedmetadata', 'loadeddata', 'playing'];
    for (const event of events) document.addEventListener(event, bind, true);
    style.addEventListener('avello-stop', () => {
        active.disconnect();
        clearTimeout(retry);
        restoreVideo();
        for (const event of events) document.removeEventListener(event, bind, true);
        player = null;
        style.remove();
    }, {once: true});
    bind();
})();
