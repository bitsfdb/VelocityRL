/*
 * velocityrl
 * Copyright (c) 2026 bits (https://github.com/bitsfdb/velocityrl)
 *
 * Licensed under the GNU General Public License v3.0.
 * unauthorized rebranding or stripping of this copyright notice is strictly prohibited.
 */
// What plugins show over the game: their own HTML in sealed frames, and shapes
// drawn on a 1920x1080 sheet stretched over it.
const canvas = document.getElementById('screen'), pen = canvas.getContext('2d'), frames = new Map();
let queued = false;

const number = (v, fallback = 0) => Number.isFinite(v) ? v : fallback;
// A plugin's `elements` pictures, loaded the first time it draws one.
const pictures = new Map();
const elementsOf = id => window.__TAURI__?.core?.invoke('plugins_elements', { id }).catch(() => ({})) ?? Promise.resolve({});
function picture(id, name) {
    if (!pictures.has(id)) {
        const images = new Map();
        pictures.set(id, images);
        elementsOf(id).then(all => Object.entries(all).forEach(([file, data]) => {
            const image = new Image();
            image.onload = queue;
            image.src = data;
            images.set(file, image);
        }));
    }
    const image = pictures.get(id).get(name);
    return image?.complete && image.naturalWidth ? image : null;
}

function shape(s, id) {
    const x = number(s.x), y = number(s.y);
    pen.globalAlpha = Math.min(1, Math.max(0, number(s.alpha, 1)));
    pen.lineWidth = Math.max(0, number(s.width, 2));
    pen.beginPath();
    if (s.type === 'rect') pen.roundRect(x, y, Math.max(0, number(s.w)), Math.max(0, number(s.h)), Math.max(0, number(s.radius)));
    else if (s.type === 'circle') pen.arc(x, y, Math.max(0, number(s.r)), 0, Math.PI * 2);
    else if (s.type === 'line') { pen.moveTo(x, y); pen.lineTo(number(s.x2), number(s.y2)); }
    else if (s.type === 'image') {
        const image = picture(id, String(s.name));
        if (!image) return;
        // A missing side keeps the picture's shape.
        const ratio = image.naturalWidth / image.naturalHeight;
        const w = number(s.w, Number.isFinite(s.h) ? s.h * ratio : image.naturalWidth), h = number(s.h, w / ratio);
        pen.drawImage(image, x, y, Math.max(0, w), Math.max(0, h));
        return;
    } else if (s.type === 'text') {
        pen.font = `${s.bold ? 700 : 500} ${Math.min(200, Math.max(6, number(s.size, 20)))}px "Segoe UI", sans-serif`;
        pen.textAlign = ['left', 'right', 'center'].includes(s.align) ? s.align : 'left';
        pen.textBaseline = 'middle';
        pen.fillStyle = String(s.color || '#fff');
        pen.fillText(String(s.text ?? '').slice(0, 200), x, y);
        return;
    } else if (s.type === 'path') { const p = new Path2D(String(s.d || '')); pen.translate(x, y); if (s.fill) { pen.fillStyle = String(s.fill); pen.fill(p); } if (s.stroke) { pen.strokeStyle = String(s.stroke); pen.stroke(p); } return; }
    else return;
    if (s.fill) { pen.fillStyle = String(s.fill); pen.fill(); }
    if (s.stroke || s.type === 'line') { pen.strokeStyle = String(s.stroke || s.color || '#fff'); pen.stroke(); }
}

function paint() {
    queued = false;
    const width = Math.round(innerWidth * devicePixelRatio), height = Math.round(innerHeight * devicePixelRatio);
    if (canvas.width !== width || canvas.height !== height) { canvas.width = width; canvas.height = height; }
    pen.setTransform(1, 0, 0, 1, 0, 0);
    pen.clearRect(0, 0, width, height);
    pen.setTransform(width / 1920, 0, 0, height / 1080, 0, 0);
    for (const [id, shapes] of frames) for (const s of shapes) if (s && typeof s === 'object') { pen.save(); shape(s, id); pen.restore(); }
}

function show(id, shapes) {
    if (Array.isArray(shapes) && shapes.length) frames.set(id, shapes.slice(0, 5000));
    else {
        frames.delete(id);
        pictures.delete(id); // read again next time, so a changed file shows
    }
    queue();
}
function queue() { if (!queued) { queued = true; requestAnimationFrame(paint); } }

addEventListener('resize', queue);
window.__TAURI__?.event?.listen('overlay-draw', e => show(e.payload.id, e.payload.shapes));
window.__TAURI__?.core?.invoke('overlay_frames').then(all => Object.entries(all).forEach(([id, shapes]) => show(id, shapes)));

// Each plugin's HTML fills the screen, stacked in the order it was added.
const pages = new Map(), asked = new Map();
async function page(id, html, options) {
    const turn = {};
    asked.set(id, turn);
    const elements = html ? await elementsOf(id) : {};
    if (asked.get(id) !== turn) return; // replaced while the pictures loaded
    pages.get(id)?.remove();
    pages.delete(id);
    if (!html) return;
    const frame = PluginFrame.make(html, options, message => {
        if (message.data !== undefined) window.__TAURI__.event.emitTo('main', 'overlay-message', { id, data: message.data });
    }, elements);
    frame.style.cssText = 'position:fixed;inset:0;width:100%;height:100%;border:0;background:transparent;color-scheme:dark';
    pages.set(id, frame);
    document.body.append(frame);
}
const tell = (id, message) => pages.get(id)?.contentWindow?.postMessage(message, '*');
window.__TAURI__?.event?.listen('overlay-page', e => page(e.payload.id, e.payload.html, e.payload.options));
window.__TAURI__?.event?.listen('overlay-send', e => tell(e.payload.id, { type: 'message', data: e.payload.data }));
window.__TAURI__?.event?.listen('overlay-input', e => pages.forEach((_, id) => tell(id, { type: 'input', input: e.payload })));
window.__TAURI__?.core?.invoke('overlay_pages').then(all => Object.entries(all).forEach(([id, [html, options]]) => page(id, html, options)));

// "Move HUD": a box for each thing the game draws. Positions are shares of the screen.
let editor = null;
function moveHud(places) {
    editor?.remove();
    editor = null;
    if (!places) return;
    const k = innerWidth / 1920;
    const things = [
        { id: 'clock', label: 'Clock', w: 91, h: 22, x: 1 - 99 / 1920, y: 8 * k / innerHeight },
        { id: 'speed', label: 'Ball speed', w: 150, h: 30, x: 0.917, y: 0.008 },
        // A plugin's `position` settings, sized on the same 1920 by 1080 sheet its shapes use.
        ...(places.plugins || []).map(spot => ({ ...spot, plugin: true }))
    ];
    editor = document.createElement('div');
    editor.style.cssText = 'position:fixed;inset:0;z-index:10;background:rgba(0,0,0,.35);font:600 13px "Segoe UI",sans-serif;color:#fff;user-select:none';
    const done = placed => { moveHud(null); window.__TAURI__.core.invoke('hud_placed', { places: placed }); };
    // The clock last, so it stays on top where the two corners overlap.
    for (const thing of [...things].reverse()) {
        const saved = (thing.plugin ? null : places[thing.id]) || {};
        thing.s = Number(thing.plugin ? thing.s : saved.s) || 1;
        if (saved.x && saved.y) Object.assign(thing, { x: Number(saved.x), y: Number(saved.y), moved: true });
        const box = document.createElement('div'), name = document.createElement('span'), corner = document.createElement('i');
        box.dataset.thing = thing.id;
        box.style.cssText = 'position:absolute;border:2px dashed #fff;border-radius:4px;background:rgba(0,0,0,.6);cursor:move;touch-action:none';
        name.textContent = thing.label;
        name.style.cssText = `position:absolute;top:100%;${thing.x > 0.8 ? 'right' : 'left'}:0;margin-top:8px;white-space:nowrap;text-shadow:0 1px 3px #000`;
        box.append(name, corner);
        const width = () => thing.w * k * thing.s, height = () => thing.h * (thing.plugin ? innerHeight / 1080 : k) * thing.s;
        const within = (v, size, most) => Math.min(Math.max(0, v), most - size) / most;
        const put = () => {
            box.style.width = `${width()}px`;
            box.style.height = `${height()}px`;
            box.style.left = `${thing.x * innerWidth}px`;
            box.style.top = `${thing.y * innerHeight}px`;
            // The corner faces the middle of the screen, where there is room to pull.
            const right = thing.x * innerWidth + width() / 2 < innerWidth / 2;
            corner.style.cssText = `position:absolute;bottom:-6px;${right ? 'right' : 'left'}:-6px;width:11px;height:11px;border-radius:3px;background:#fff;cursor:${right ? 'nwse' : 'nesw'}-resize`;
        };
        let grab = null;
        box.addEventListener('pointerdown', e => {
            const left = thing.x * innerWidth;
            grab = e.target === corner
                ? { corner: true, right: left + width() / 2 < innerWidth / 2, edge: left + width() / 2 < innerWidth / 2 ? left : left + width() }
                : { x: e.clientX - left, y: e.clientY - thing.y * innerHeight };
            box.setPointerCapture(e.pointerId);
        });
        box.addEventListener('pointermove', e => {
            if (!grab) return;
            if (grab.corner) {
                const pulled = grab.right ? e.clientX - grab.edge : grab.edge - e.clientX;
                thing.s = Math.min(3, Math.max(0.5, pulled / (thing.w * k)));
                thing.x = within(grab.right ? grab.edge : grab.edge - width(), width(), innerWidth);
                thing.y = within(thing.y * innerHeight, height(), innerHeight);
            } else {
                thing.x = within(e.clientX - grab.x, width(), innerWidth);
                thing.y = within(e.clientY - grab.y, height(), innerHeight);
            }
            thing.moved = true; // a resized box keeps its place, so it stays on the screen
            put();
        });
        box.addEventListener('pointerup', () => { grab = null; });
        put();
        editor.append(box);
    }
    const bar = document.createElement('div');
    bar.style.cssText = 'position:absolute;left:50%;bottom:12%;transform:translateX(-50%);display:flex;gap:10px;align-items:center;background:#000;border:1px solid #444;border-radius:12px;padding:12px 16px;white-space:nowrap';
    bar.append('Drag to move, pull a corner to resize, then lock.');
    for (const [label, act] of [
        ['Lock', () => done(Object.fromEntries(things.map(t => [t.id, t.plugin
            ? (t.moved ? { x: Number(t.x.toFixed(4)), y: Number(t.y.toFixed(4)), s: Number(t.s.toFixed(2)) } : null)
            : { x: t.moved ? t.x.toFixed(4) : '', y: t.moved ? t.y.toFixed(4) : '', s: Math.abs(t.s - 1) < 0.005 ? '' : t.s.toFixed(2) }])))],
        ['Cancel', () => done(null)]
    ]) {
        const button = document.createElement('button');
        button.type = 'button';
        button.textContent = label;
        button.style.cssText = `font:inherit;padding:8px 18px;border-radius:8px;cursor:pointer;border:1px solid #555;background:${label === 'Lock' ? '#fff' : '#161616'};color:${label === 'Lock' ? '#000' : '#fff'}`;
        button.addEventListener('click', act);
        bar.append(button);
    }
    editor.append(bar);
    editor.escape = () => done(null);
    document.body.append(editor);
}
addEventListener('keydown', e => { if (e.key === 'Escape') editor?.escape(); });
window.__TAURI__?.event?.listen('hud-move', e => moveHud(e.payload));
window.__TAURI__?.core?.invoke('hud_moving').then(places => { if (places && !editor) moveHud(places); });
