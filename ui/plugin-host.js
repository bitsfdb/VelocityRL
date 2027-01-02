/*
 * velocityrl
 * Copyright (c) 2026 bits (https://github.com/bitsfdb/velocityrl)
 *
 * Licensed under the GNU General Public License v3.0.
 * unauthorized rebranding or stripping of this copyright notice is strictly prohibited.
 */
// Runs each plugin's ui/main.js in its own worker: it gets the `velocity` API
// below and no access to the app's page or its commands.
const PluginHost = (() => {
    const ENABLED = 'plugins.enabled';
    const running = new Map();
    const core = () => window.__TAURI__?.core;
    const draw = (id, shapes) => core()?.invoke('overlay_draw', { id, shapes })?.catch?.(() => {});
    // The overlay window exists only while a running plugin uses it.
    let overlayOn = false;
    function overlayNeeded() {
        const on = [...running.values()].some(entry => entry.overlay);
        if (on !== overlayOn) core()?.invoke('overlay_enable', { on: overlayOn = on })?.catch?.(e => console.warn('overlay', e));
    }
    window.__TAURI__?.event?.listen('overlay-input', e => {
        for (const entry of running.values()) if (entry.overlay) entry.worker?.postMessage({ type: 'input', input: e.payload });
    });
    // The game's picture in pixels, as last seen in front.
    let gameSize = null;
    window.__TAURI__?.event?.listen('game-size', e => {
        gameSize = e.payload;
        for (const entry of running.values()) if (entry.overlay) entry.worker?.postMessage({ type: 'size', size: gameSize });
    });
    window.__TAURI__?.event?.listen('overlay-message', e => running.get(e.payload.id)?.worker?.postMessage({ type: 'overlay', data: e.payload.data }));

    // The open plugin page's frame, if the plugin brought one.
    let shown = null;
    function mount(plugin, box, html, elements) {
        const frame = PluginFrame.make(html, values(plugin), message => {
            if (message.height) frame.style.height = `${Math.min(1600, Math.max(60, message.height))}px`;
            if (message.data !== undefined) running.get(plugin.id)?.worker?.postMessage({ type: 'page', data: message.data });
        }, elements);
        frame.style.cssText = 'display:block;width:100%;height:120px;border:0';
        shown = { id: plugin.id, frame };
        box.append(frame);
    }
    let changed = () => {};

    // Runs inside the worker, ahead of the plugin's own code.
    const PRELUDE = `'use strict';
const velocity = (() => {
    const waiting = new Map(), clicks = new Map(), watchers = [], sized = [], heard = { page: [], overlay: [] };
    let next = 1, size = null;
    const send = (type, data) => postMessage({ type, ...data });
    const ask = (type, data) => new Promise(done => { const id = next++; waiting.set(id, done); send(type, { id, ...data }); });
    addEventListener('message', ({ data }) => {
        if (data.type === 'reply') { waiting.get(data.id)?.(data.value); waiting.delete(data.id); }
        if (data.type === 'click') clicks.get(data.button)?.();
        if (data.type === 'input') watchers.forEach(watch => watch(data.input));
        if (data.type === 'size') { size = Object.freeze(data.size); sized.forEach(watch => watch(size)); }
        heard[data.type]?.forEach(watch => watch(data.data));
    });
    return ({
        toast: text => send('toast', { text: String(text) }),
        log: (...parts) => send('log', { text: parts.map(String).join(' ') }),
        status: text => send('status', { text: String(text) }),
        button: (label, onClick) => { const button = next++; clicks.set(button, onClick); send('button', { button, label: String(label) }); },
        overlay: Object.freeze({
            draw: shapes => send('draw', { shapes }),
            clear: () => send('draw', { shapes: [] }),
            send: data => send('toOverlay', { data }),
            on: watch => { heard.overlay.push(watch); }
        }),
        page: Object.freeze({
            send: data => send('toPage', { data }),
            on: watch => { heard.page.push(watch); }
        }),
        input: Object.freeze({ on: watch => { watchers.push(watch); } }),
        game: Object.freeze({
            get size() { return size; },
            on: watch => { sized.push(watch); if (size) watch(size); }
        }),
        storage: Object.freeze({
            get: key => ask('get', { key: String(key) }),
            set: (key, value) => ask('set', { key: String(key), value })
        })
    });
})();
`;

    const enabled = () => {
        try { return new Set(JSON.parse(localStorage.getItem(ENABLED)) || []); } catch { return new Set(); }
    };
    const optionKey = id => `plugin.options.${id}`;
    const saved = id => {
        try { return JSON.parse(localStorage.getItem(optionKey(id))) || {}; } catch { return {}; }
    };
    const values = plugin => Object.fromEntries((plugin.options || []).map(o => [o.id, saved(plugin.id)[o.id] ?? o.default ?? null]));
    const setOptions = (id, chosen) => localStorage.setItem(optionKey(id), JSON.stringify(chosen));
    const save = set => localStorage.setItem(ENABLED, JSON.stringify([...set]));

    function handle(entry, id, message, toast) {
        const key = `plugin.${id}.${String(message.key).slice(0, 100)}`;
        const reply = value => entry.worker.postMessage({ type: 'reply', id: message.id, value });
        const text = String(message.text ?? '').slice(0, 300);
        if (message.type === 'toast') toast(`${entry.name}: ${text}`);
        else if (message.type === 'draw') { if (entry.overlay) draw(id, message.shapes); }
        else if (message.type === 'toOverlay') { if (entry.overlay) core()?.invoke('overlay_send', { id, data: message.data ?? null }); }
        else if (message.type === 'toPage') { if (shown?.id === id) shown.frame.contentWindow?.postMessage({ type: 'message', data: message.data }, '*'); }
        else if (message.type === 'log') console.log(`[plugin ${id}] ${text}`);
        else if (message.type === 'status') { entry.status = text; changed(); }
        else if (message.type === 'button' && entry.buttons.length < 8) {
            entry.buttons.push({ id: message.button, label: String(message.label).slice(0, 40) });
            changed();
        } else if (message.type === 'get') {
            let value = null;
            try { value = JSON.parse(localStorage.getItem(key)); } catch {}
            reply(value);
        } else if (message.type === 'set') {
            let ok = false;
            try {
                const json = JSON.stringify(message.value ?? null);
                if (json.length <= 65536) { localStorage.setItem(key, json); ok = true; }
            } catch {}
            reply(ok);
        }
    }

    function stop(id) {
        const entry = running.get(id);
        if (!entry) return;
        entry.worker?.terminate();
        running.delete(id);
        if (entry.overlay) { draw(id, []); core()?.invoke('overlay_page', { id, html: null, options: {} }); overlayNeeded(); }
    }

    async function start(plugin, load, toast) {
        if (running.has(plugin.id)) return;
        const entry = { name: plugin.name, status: '', buttons: [], worker: null, overlay: !!plugin.overlay };
        running.set(plugin.id, entry);
        try {
            const source = await load(plugin.id) ?? (plugin.overlay_html ? '' : null);
            if (running.get(plugin.id) !== entry || source == null) return;
            const url = URL.createObjectURL(new Blob([PRELUDE, `velocity.options = Object.freeze(${JSON.stringify(values(plugin))});\n`, source], { type: 'text/javascript' }));
            entry.worker = new Worker(url);
            URL.revokeObjectURL(url);
            overlayNeeded();
            if (entry.overlay && gameSize) entry.worker.postMessage({ type: 'size', size: gameSize });
            entry.worker.onmessage = ({ data }) => handle(entry, plugin.id, data || {}, toast);
            entry.worker.onerror = event => { entry.status = `Error: ${event.message}`; event.preventDefault?.(); changed(); };
            // After the handlers: nothing the script says early is lost while this waits.
            if (plugin.overlay_html) {
                const html = await core().invoke('plugins_html', { id: plugin.id, which: 'overlay' });
                if (running.get(plugin.id) !== entry) return;
                await core().invoke('overlay_page', { id: plugin.id, html, options: values(plugin) });
            }
        } catch (error) {
            entry.status = `Error: ${error.message || error}`;
        }
        changed();
    }

    /** Start what is turned on and stop the rest, dependencies first. */
    async function sync(plugins, load, toast) {
        const on = enabled(), byId = new Map(plugins.map(p => [p.id, p])), seen = new Set();
        for (const id of [...running.keys()]) if (!on.has(id) || !byId.has(id)) stop(id);
        const visit = async id => {
            const plugin = byId.get(id);
            if (!plugin || seen.has(id) || !on.has(id) || plugin.error) return;
            seen.add(id);
            for (const other of plugin.needs) await visit(other);
            await start(plugin, load, toast);
        };
        for (const id of on) await visit(id);
        changed();
    }

    /** Turning one on turns on what it needs; turning one off stops what needs it. */
    function setEnabled(plugins, id, value) {
        const on = enabled(), seen = new Set();
        const visit = current => {
            if (seen.has(current)) return;
            seen.add(current);
            if (value) {
                on.add(current);
                plugins.find(p => p.id === current)?.needs.forEach(visit);
            } else {
                on.delete(current);
                plugins.filter(p => p.needs.includes(current)).forEach(p => visit(p.id));
            }
        };
        visit(id);
        save(on);
    }

    return {
        sync, setEnabled, enabled, values, saved, setOptions, stop, mount,
        state: id => running.get(id),
        click: (id, button) => running.get(id)?.worker?.postMessage({ type: 'click', button }),
        onChange: fn => { changed = fn; }
    };
})();
