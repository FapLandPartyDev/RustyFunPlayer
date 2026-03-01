(request) => {
    // Store identifiers by element, so reusing a URL in a replaced video
    // does not let an old seek or pause command reach the new element.
    const key = Symbol.for("rfp.native.browser.playback");
    const state = globalThis[key] ??= { items: new WeakMap(), next: 0, epoch: crypto.randomUUID?.() ?? String(Math.random()) };
    const media = [];
    function visit(doc) {
        media.push(...doc.querySelectorAll("video"));
        for (const child of doc.querySelectorAll("iframe")) {
            if (child.contentDocument) visit(child.contentDocument);
        }
    }
    visit(document);
    const watchPage = (location) => /^(www\.)?faptap\.net$/i.test(location?.hostname ?? "")
        && /^\/(v|watch)\/\d+\/?$/.test(location.pathname);
    const ready = (element) => element.readyState !== 0 && Number.isFinite(element.currentTime);
    const playing = (element) => !element.paused && !element.ended;
    const area = (element) => {
        const { width, height } = element.getBoundingClientRect();
        return width * height;
    };
    const loaded = media.filter(ready);
    let video;
    if (watchPage(document.location)) {
        // FapTap autoplays small banner and preview clips beside its player,
        // and keeps them playing while the player loads or is paused. The
        // largest visible video is the player, a playing one among equals,
        // and nothing plays until it is ready.
        const better = (element, best) => area(element) > area(best)
            || (area(element) === area(best) && playing(element) && !playing(best));
        const visible = media.filter((element) => area(element) > 0);
        video = visible.reduce((best, element) => (better(element, best) ? element : best), visible[0])
            ?? loaded.find(playing)
            ?? loaded[0];
    } else {
        video = loaded.find(playing)
            ?? loaded.find((element) => element.getBoundingClientRect().width > 0)
            ?? loaded[0];
    }
    if (!video || !ready(video)) return null;
    const url = video.currentSrc;
    const page = video.ownerDocument.location;
    // FapTap streams through tokens that change per request, so its watch
    // page names the video instead.
    const faptap = watchPage(page);
    let observed = state.items.get(video);
    if (!observed || observed.url !== url || observed.stream !== video.srcObject) {
        observed = {
            item: `${state.epoch}:${++state.next}`, url, stream: video.srcObject,
            time: video.currentTime, lastProgress: performance.now(),
        };
        state.items.set(video, observed);
        video.addEventListener("emptied", () => {
            if (state.items.get(video) === observed) state.items.delete(video);
        }, { once: true });
    }
    const path = /^https?:/.test(url) && !faptap ? url : page.href;
    if (!/^https?:/.test(path)) return null;
    if (request) {
        if (request.item !== observed.item || request.media !== path) return false;
        const [action, value] = request.action;
        if (action === "play") {
            if (value) {
                video.play().catch(() => {});
            } else {
                video.pause();
            }
        } else if (action === "seek" && Number.isFinite(value)) {
            const end = Number.isFinite(video.duration) ? video.duration : value;
            video.currentTime = Math.max(0, Math.min(value, end));
        } else if (action === "speed") {
            video.playbackRate = value;
        }
        return true;
    }
    const canAdvance = !video.paused && !video.ended && !video.seeking
        && video.readyState >= HTMLMediaElement.HAVE_FUTURE_DATA;
    const now = performance.now();
    if (video.currentTime !== observed.time || !canAdvance) {
        observed.time = video.currentTime;
        observed.lastProgress = now;
    }
    return {
        item: observed.item,
        media: path,
        time: video.currentTime,
        duration: Number.isFinite(video.duration) ? video.duration : null,
        playing: canAdvance && now - observed.lastProgress < 400,
        seeking: video.seeking,
        speed: video.playbackRate,
    };
}
