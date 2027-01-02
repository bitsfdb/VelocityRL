/*
 * velocityrl
 * Copyright (c) 2026 bits (https://github.com/bitsfdb/velocityrl)
 *
 * Licensed under the GNU General Public License v3.0.
 * unauthorized rebranding or stripping of this copyright notice is strictly prohibited.
 */

// Replaces the system colour dialog. Each <input type="color"> stays in the page
// as the value holder, so existing `input` / `change` listeners keep working.
(() => {
    const PRESETS = ['#ffffff', '#ff3b30', '#ff9500', '#ffd60a', '#30d158', '#00e6ff', '#0a84ff', '#9298fe', '#bf5af2', '#ff2d92'];

    const hexToHsv = (hex) => {
        const n = parseInt(hex.slice(1), 16);
        const r = (n >> 16 & 255) / 255, g = (n >> 8 & 255) / 255, b = (n & 255) / 255;
        const max = Math.max(r, g, b), d = max - Math.min(r, g, b);
        let h = 0;
        if (d) h = max === r ? ((g - b) / d + 6) % 6 : max === g ? (b - r) / d + 2 : (r - g) / d + 4;
        return { h: h * 60, s: max ? d / max : 0, v: max };
    };
    const hsvToHex = ({ h, s, v }) => {
        const f = (k) => {
            const x = (k + h / 60) % 6;
            return Math.round((v - v * s * Math.max(0, Math.min(x, 4 - x, 1))) * 255);
        };
        return '#' + [f(5), f(3), f(1)].map((c) => c.toString(16).padStart(2, '0')).join('');
    };
    const clamp = (x) => Math.max(0, Math.min(1, x));

    let open = null;
    const close = (refocus) => {
        if (!open) return;
        const { pop, trigger } = open;
        open = null;
        pop.remove();
        trigger.setAttribute('aria-expanded', 'false');
        if (refocus) trigger.focus();
    };

    function show(input, trigger) {
        close();
        const pop = document.createElement('div');
        pop.className = 'cp-pop';
        pop.setAttribute('role', 'dialog');
        pop.setAttribute('aria-label', input.getAttribute('aria-label') || 'Pick a color');
        pop.innerHTML = `
            <div class="cp-square" tabindex="0" role="slider" aria-label="Saturation and brightness"><span class="cp-dot"></span></div>
            <div class="cp-hue" tabindex="0" role="slider" aria-label="Hue" aria-valuemin="0" aria-valuemax="360"><span class="cp-dot"></span></div>
            <div class="cp-row"><span class="cp-preview"></span><input class="cp-hex" type="text" maxlength="7" spellcheck="false" autocomplete="off" aria-label="Hex color"></div>
            <div class="cp-presets">${PRESETS.map((c) => `<button type="button" style="background:${c}" data-color="${c}" aria-label="${c}"></button>`).join('')}</div>`;
        document.body.appendChild(pop);

        const square = pop.querySelector('.cp-square');
        const hue = pop.querySelector('.cp-hue');
        const hex = pop.querySelector('.cp-hex');
        let c = hexToHsv(input.value);
        const start = input.value;

        const paint = (keepText) => {
            const value = hsvToHex(c);
            square.style.backgroundColor = hsvToHex({ h: c.h, s: 1, v: 1 });
            square.firstElementChild.style.left = `${c.s * 100}%`;
            square.firstElementChild.style.top = `${(1 - c.v) * 100}%`;
            square.setAttribute('aria-valuetext', value);
            hue.firstElementChild.style.left = `${(c.h / 360) * 100}%`;
            hue.setAttribute('aria-valuenow', Math.round(c.h));
            pop.querySelector('.cp-preview').style.background = value;
            if (!keepText) hex.value = value.slice(1).toUpperCase();
        };
        // `input` while dragging, `change` once the choice is made (that is what saves).
        const set = (keepText) => {
            paint(keepText);
            input.value = hsvToHex(c);
            input.dispatchEvent(new Event('input', { bubbles: true }));
        };
        let committed = start;
        const commit = () => {
            if (input.value === committed) return;
            committed = input.value;
            input.dispatchEvent(new Event('change', { bubbles: true }));
        };

        const drag = (el, move) => {
            el.addEventListener('pointerdown', (e) => {
                e.preventDefault();
                el.focus();
                el.setPointerCapture(e.pointerId);
                const at = (ev) => {
                    const r = el.getBoundingClientRect();
                    move(clamp((ev.clientX - r.left) / r.width), clamp((ev.clientY - r.top) / r.height));
                    set();
                };
                at(e);
                el.onpointermove = at;
                el.onpointerup = el.onpointercancel = () => {
                    el.onpointermove = el.onpointerup = el.onpointercancel = null;
                    commit();
                };
            });
        };
        drag(square, (x, y) => { c.s = x; c.v = 1 - y; });
        drag(hue, (x) => { c.h = x * 359.9; });

        const keys = (el, step) => el.addEventListener('keydown', (e) => {
            const dir = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, 1], ArrowDown: [0, -1] }[e.key];
            if (!dir) return;
            e.preventDefault();
            step(dir[0] * (e.shiftKey ? 10 : 1), dir[1] * (e.shiftKey ? 10 : 1));
            set();
            commit();
        });
        keys(square, (x, y) => { c.s = clamp(c.s + x / 100); c.v = clamp(c.v + y / 100); });
        keys(hue, (x, y) => { c.h = (c.h + x + y + 360) % 360; });

        hex.addEventListener('input', () => {
            const m = hex.value.trim().match(/^#?([0-9a-f]{6})$/i);
            if (!m) return;
            c = hexToHsv('#' + m[1]);
            set(true);
        });
        hex.addEventListener('change', commit);
        hex.addEventListener('keydown', (e) => { if (e.key === 'Enter') { e.preventDefault(); commit(); close(true); } });
        pop.querySelector('.cp-presets').addEventListener('click', (e) => {
            const color = e.target.dataset?.color;
            if (!color) return;
            c = hexToHsv(color);
            set();
            commit();
        });
        paint();

        // Below the swatch, or above it when there is no room.
        const r = trigger.getBoundingClientRect();
        const h = pop.offsetHeight, w = pop.offsetWidth;
        pop.style.left = `${Math.max(8, Math.min(r.left, window.innerWidth - w - 8))}px`;
        pop.style.top = `${r.bottom + h + 8 < window.innerHeight ? r.bottom + 6 : Math.max(8, r.top - h - 6)}px`;
        trigger.setAttribute('aria-expanded', 'true');
        open = { pop, trigger, commit };
        square.focus();
    }

    function enhance(input) {
        if (input.dataset.cp) return;
        input.dataset.cp = '1';
        // An invisible input laid over a button (the paint chips): that button is
        // already the swatch, so only its click needs taking over.
        if (input.style.opacity === '0') {
            input.dataset.cpBare = '1';
            return;
        }
        const trigger = document.createElement('button');
        trigger.type = 'button';
        trigger.className = 'cp-trigger';
        trigger.setAttribute('aria-label', input.getAttribute('aria-label') || 'Pick a color');
        trigger.setAttribute('aria-haspopup', 'dialog');
        trigger.setAttribute('aria-expanded', 'false');
        input.after(trigger);
        input.hidden = true;

        const sync = () => { trigger.style.setProperty('--cp-color', input.value); };
        // Settings code assigns `.value` directly; keep the swatch in step.
        const proto = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value');
        Object.defineProperty(input, 'value', {
            configurable: true,
            get() { return proto.get.call(this); },
            set(v) { proto.set.call(this, v); sync(); },
        });
        sync();
        trigger.addEventListener('click', () => (open?.trigger === trigger ? close() : show(input, trigger)));
    }

    // The system dialog never opens, whatever clicked the input: the input itself,
    // a <label> around it, or one the page created after load.
    document.addEventListener('click', (e) => {
        const input = e.target;
        if (!(input instanceof HTMLInputElement) || input.type !== 'color') return;
        e.preventDefault();
        enhance(input);
        const anchor = input.dataset.cpBare ? input.parentElement : input.nextElementSibling;
        if (open?.trigger !== anchor) show(input, anchor);
    }, true);

    document.addEventListener('pointerdown', (e) => {
        if (open && !open.pop.contains(e.target) && e.target !== open.trigger) {
            open.commit();
            close();
        }
    }, true);
    document.addEventListener('keydown', (e) => {
        if (e.key === 'Escape' && open) {
            e.stopPropagation();
            open.commit();
            close(true);
        }
    }, true);
    // The popover is fixed to the window, so it would drift away while scrolling.
    document.addEventListener('scroll', (e) => {
        if (open && !open.pop.contains(e.target)) { open.commit(); close(); }
    }, true);

    const run = () => document.querySelectorAll('input[type="color"]').forEach(enhance);
    window.vrlColorPickers = run; // for inputs a page adds later
    if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', run);
    else run();
})();
