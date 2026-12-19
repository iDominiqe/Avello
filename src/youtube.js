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
        '#masthead-ad', '#player-ads'
    ].join(',') + '{display:none!important}';
    (document.head || document.documentElement).appendChild(style);
    style.addEventListener('avello-stop', () => style.remove(), {once:true});
})();
