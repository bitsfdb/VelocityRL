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
function shape(s) {
    const x = number(s.x), y = number(s.y);
    pen.globalAlpha = Math.min(1, Math.max(0, number(s.alpha, 1)));
    pen.lineWidth = Math.max(0, number(s.width, 2));
    pen.beginPath();
    if (s.type === 'rect') pen.roundRect(x, y, Math.max(0, number(s.w)), Math.max(0, number(s.h)), Math.max(0, number(s.radius)));
    else if (s.type === 'circle') pen.arc(x, y, Math.max(0, number(s.r)), 0, Math.PI * 2);
    else if (s.type === 'line') { pen.moveTo(x, y); pen.lineTo(number(s.x2), number(s.y2)); }
    else if (s.type === 'text') {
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
    for (const shapes of frames.values()) for (const s of shapes) if (s && typeof s === 'object') { pen.save(); shape(s); pen.restore(); }
}

function show(id, shapes) {
    if (Array.isArray(shapes) && shapes.length) frames.set(id, shapes.slice(0, 5000));
    else frames.delete(id);
    if (!queued) { queued = true; requestAnimationFrame(paint); }
}

addEventListener('resize', () => { if (!queued) { queued = true; requestAnimationFrame(paint); } });
window.__TAURI__?.event?.listen('overlay-draw', e => show(e.payload.id, e.payload.shapes));
window.__TAURI__?.core?.invoke('overlay_frames').then(all => Object.entries(all).forEach(([id, shapes]) => show(id, shapes)));

// Each plugin's HTML fills the screen, stacked in the order it was added.
const pages = new Map();
function page(id, html, options) {
    pages.get(id)?.remove();
    pages.delete(id);
    if (!html) return;
    const frame = PluginFrame.make(html, options, message => {
        if (message.data !== undefined) window.__TAURI__.event.emitTo('main', 'overlay-message', { id, data: message.data });
    });
    frame.style.cssText = 'position:fixed;inset:0;width:100%;height:100%;border:0;background:transparent;color-scheme:dark';
    pages.set(id, frame);
    document.body.append(frame);
}
const tell = (id, message) => pages.get(id)?.contentWindow?.postMessage(message, '*');
window.__TAURI__?.event?.listen('overlay-page', e => page(e.payload.id, e.payload.html, e.payload.options));
window.__TAURI__?.event?.listen('overlay-send', e => tell(e.payload.id, { type: 'message', data: e.payload.data }));
window.__TAURI__?.event?.listen('overlay-input', e => pages.forEach((_, id) => tell(id, { type: 'input', input: e.payload })));
window.__TAURI__?.core?.invoke('overlay_pages').then(all => Object.entries(all).forEach(([id, [html, options]]) => page(id, html, options)));
