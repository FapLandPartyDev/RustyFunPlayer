import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { createContext, runInContext } from "node:vm";

const source = readFileSync(
    new URL("../../crates/rfp-adapters/src/sources/web/player.js", import.meta.url),
    "utf8",
);

function fixture() {
    let now = 0;
    const listeners = new EventTarget();
    const video = {
        ownerDocument: { location: { href: "https://fixture.invalid/player" } },
        currentSrc: "blob:first",
        srcObject: null,
        currentTime: 1,
        duration: 30,
        readyState: 4,
        paused: false,
        ended: false,
        seeking: false,
        playbackRate: 1,
        play: () => new Promise(() => {}),
        pause() { this.paused = true; },
        getBoundingClientRect: () => ({ width: 100 }),
        addEventListener: listeners.addEventListener.bind(listeners),
    };
    const context = createContext({
        crypto: { randomUUID: () => "test-video" },
        performance: { now: () => now },
        HTMLMediaElement: { HAVE_FUTURE_DATA: 3 },
        document: { querySelectorAll: (tag) => tag === "video" ? [video] : [] },
    });
    return {
        video,
        listeners,
        read: runInContext(source, context),
        advance: (milliseconds) => { now += milliseconds; },
    };
}

test("stalling, buffering and seeking freeze motion while normal playback can resume", () => {
    const { video, read, advance } = fixture();
    assert.equal(read(null).playing, true);
    advance(450);
    assert.equal(read(null).playing, false);
    video.currentTime += 0.2;
    assert.equal(read(null).playing, true);
    video.readyState = 2;
    assert.equal(read(null).playing, false);
    video.readyState = 4;
    video.seeking = true;
    assert.equal(read(null).playing, false);
    video.seeking = false;
    video.currentTime += 1;
    assert.equal(read(null).playing, true);
});

test("an unresolved Play does not block and stale commands cannot reach a new blob", () => {
    const { video, listeners, read } = fixture();
    const first = read(null);
    assert.equal(read({ item: first.item, media: first.media, action: ["play", true] }), true);
    video.currentSrc = "blob:second";
    const second = read(null);
    assert.equal(first.media, second.media);
    assert.notEqual(first.item, second.item);
    assert.equal(read({ item: first.item, media: first.media, action: ["play", false] }), false);
    assert.equal(video.paused, false);
    assert.equal(read({ item: second.item, media: second.media, action: ["play", false] }), true);
    assert.equal(video.paused, true);
    listeners.dispatchEvent(new Event("emptied"));
    assert.notEqual(read(null).item, second.item);
});

function page(href, videos) {
    const location = new URL(href);
    const context = createContext({
        crypto: { randomUUID: () => "test-video" },
        performance: { now: () => 0 },
        HTMLMediaElement: { HAVE_FUTURE_DATA: 3 },
        document: { location, querySelectorAll: (tag) => tag === "video" ? videos : [] },
    });
    return runInContext(source, context);
}

function clip(src, { width, readyState = 4, paused = false }) {
    return {
        ownerDocument: { location: new URL("https://fixture.invalid/player") },
        currentSrc: src,
        srcObject: null,
        currentTime: 1,
        duration: 30,
        readyState,
        paused,
        ended: false,
        seeking: false,
        playbackRate: 1,
        getBoundingClientRect: () => ({ width, height: width / 2 }),
        addEventListener() {},
    };
}

test("other sites follow the playing video even beside a larger loading one", () => {
    const read = page("https://fixture.invalid/player", [
        clip("https://fixture.invalid/hero.mp4", { width: 1000, readyState: 0, paused: true }),
        clip("https://fixture.invalid/main.mp4", { width: 640 }),
    ]);
    assert.equal(read(null).media, "https://fixture.invalid/main.mp4");
});

test("a FapTap watch page follows its player, not a playing preview", () => {
    const preview = clip("https://faptap.net/preview.mp4", { width: 200 });
    const player = clip("blob:https://faptap.net/player", { width: 1000, readyState: 0, paused: true });
    for (const video of [preview, player]) {
        video.ownerDocument = { location: new URL("https://faptap.net/v/123") };
    }
    const read = page("https://faptap.net/v/123", [preview, player]);
    assert.equal(read(null), null);
    player.readyState = 4;
    assert.equal(read(null).media, "https://faptap.net/v/123");
});
