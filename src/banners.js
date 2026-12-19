(() => {
    if (window.top !== window || !document.documentElement) return;
    // Clear only styles installed by Avello. Switching off the YouTube
    // filter must leave ordinary banner filtering in place.
    document.querySelector('style#avello-youtube-filter')?.remove();
    if (document.getElementById('avello-shield-style')) return;
    const style = document.createElement('style');
    style.id = 'avello-shield-style';
    // A generic data-ad-slot can contain the actual player or a whole article.
    // Hide empty placeholders and dedicated ad frames, never their parents.
    style.textContent = [
        'ins.adsbygoogle',
        'div[data-ad-slot]:empty',
        'iframe[src^="https://doubleclick.net/"]',
        'iframe[src^="https://googleads.g.doubleclick.net/"]',
        'iframe[src^="https://ad.doubleclick.net/"]',
        'div[id^="div-gpt-ad-"]:not(:has(video,audio,form,iframe))'
    ].join(',') + '{display:none!important}';
    (document.head || document.documentElement).appendChild(style);
})();