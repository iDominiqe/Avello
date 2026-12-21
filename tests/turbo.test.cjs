// node --test tests/turbo.test.cjs
// Simulates trusted input in a fixture only. No network requests.
const {test} = require("node:test");
const assert = require("node:assert/strict");
const vm = require("node:vm");
const fs = require("node:fs");
const script = fs.readFileSync(require.resolve("../src/turbo.js"), "utf8");

function fixture(extended, supported = true) {
    const location = new URL("https://example.org/docs/start");
    const listeners = new Map(), tasks = new Map(), hints = [];
    let seq = 0;
    const fire = (name, event = {}) => listeners.get(name)?.(event);
    const events = {
        addEventListener(name, fn, opts) {
            listeners.set(name, fn);
            opts.signal.addEventListener("abort", () => listeners.delete(name));
        },
        dispatchEvent(e) { fire(e.type); }
    };
    const document = {
        ...events, hidden: false, hasFocus: () => true,
        head: {appendChild(node) { hints.push(node); }},
        createElement(tag) {
            return {tag, remove() { hints.splice(hints.indexOf(this), 1); }};
        }
    };
    const navigator = {onLine:true, connection:{}};
    const context = {
        window:events,top:events,document,location,navigator,URL,AbortController,Event,
        HTMLScriptElement: {supports: () => supported},
        setTimeout(fn, delay) {
            assert.equal(delay,320);
            tasks.set(++seq, fn);
            return seq;
        },
        clearTimeout(id) { tasks.delete(id); },
        config:{origin:location.origin,domain:location.hostname,extended,dwell:320}
    };
    vm.runInNewContext("(" + script + ")(config)", context);
    function hover(path, trusted=true, attr=false) {
        const link = {
            href: new URL(path,location).href, isConnected:true,
            closest: () => null, matches: selector => selector === ":hover" || attr,
            contains: () => false
        };
        fire("pointerover",{isTrusted:trusted,pointerType:"mouse",target:{closest:()=>link}});
        return link;
    }
    function tick() {
        const callbacks=[...tasks.values()];
        tasks.clear();
        for (const fn of callbacks) fn();
    }
    return {fire,hover,tick,hints,document,navigator,location};
}

test("standard only hints the origin of related public hosts", () => {
    const f=fixture(false);
    for(const path of ["/docs/article","https://other.org/docs/test","https://auth.example.org/login",
        "https://docs.example.org.evil.org/","https://untrusted.example.org/","http://docs.example.org/"]) {
        f.hover(path); f.tick();
        assert.equal(f.hints.length,0,path);
    }
    f.hover("https://docs.example.org/docs/topic");
    assert.equal(f.hints.length,0);
    f.tick();
    assert.equal(f.hints[0].rel,"preconnect");
    assert.equal(f.hints[0].href,"https://docs.example.org");
});

test("extended adds one same-origin prefetch and removes it on disable", () => {
    const f=fixture(true);
    for(const path of ["/","/docs/start","/docs/confirm","/docs/sign-out","/docs/account",
        "/docs/delete/42","/docs/redirect","/docs/cart","/docs/payments/123","/docs/checkout",
        "/docs/download","/docs/x.zip","/docs/post#anchor","/docs/post?session=1","/docs/%61dmin",
        "/admin/dashboard","/docs/oauth2/login","https://user@example.org/docs/post"]) {
        f.hover(path); f.tick();
        assert.equal(f.hints.length,0,path);
    }
    f.hover("/wiki/Example_page"); f.tick();
    f.hover("/docs/another"); f.tick();
    assert.equal(f.hints.length,1);
    assert.equal(f.hints[0].type,"speculationrules");
    const rules=JSON.parse(f.hints[0].textContent);
    assert.deepEqual(rules.prefetch[0].urls,["https://example.org/wiki/Example_page"]);
    assert.equal(rules.prerender,undefined);
    f.fire("avello:stop-preload"); f.hover("/blog/next"); f.tick();
    assert.equal(f.hints.length,0);
});

test("cancel, focus, synthetic input, changed links and connection restrictions", () => {
    const path="/blog/sample";
    for (const event of ["pointerout","pointerdown","blur","visibilitychange","pagehide","avello:stop-preload"]) {
        const f=fixture(true);
        f.hover(path); f.fire(event); f.tick();
        assert.equal(f.hints.length,0,event);
    }
    const f=fixture(true);
    f.hover(path,false); f.tick();
    f.hover(path,true,true); f.tick();
    f.hover(path).href="https://example.org/wiki/moved"; f.tick();
    f.document.hidden=true; f.hover(path); f.tick();
    f.document.hidden=false; f.navigator.connection.saveData=true;
    f.hover(path); f.tick();
    f.navigator.connection={effectiveType:"2g"}; f.hover(path); f.tick();
    f.navigator.connection={}; f.location.pathname="/login"; f.hover(path); f.tick();
    assert.equal(f.hints.length,0);
    const unsupported=fixture(true,false);
    unsupported.hover(path); unsupported.tick();
    assert.equal(unsupported.hints.length,0);
});
