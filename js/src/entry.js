/*
 * Entry points the Rust engine calls. Loaded after dom.js, canvas.js and the
 * plotly.js bundle.
 *
 * QuickJS has no event loop of its own, so rendering is split in two:
 *   __plotkiln_start(figureJson, optionsJson) starts Plotly.toImage and returns
 *   at once; the host then alternates between running QuickJS's pending
 *   promise jobs and __plotkiln_runTimers() until __plotkiln_poll() reports
 *   that the render finished.
 *
 * The SVG comes from plotly.js's own Plotly.toImage with format 'svg', which
 * is the same path Kaleido and the plotly.js image tests use, so the output
 * is plotly.js's export, not a re-implementation of it.
 */
(function (g) {
    'use strict';

    var state = { done: true, svg: null, error: null };
    // Each render gets a generation number. A promise from an earlier render
    // that settles late (after a timeout or a reset) checks it and leaves
    // the current render's state alone.
    var generation = 0;

    // Math.random seeded the same way for every render, so the same figure
    // gives the same SVG (plotly.js draws its clip-path and defs ids from
    // Math.random). mulberry32; quality is not a concern here.
    var SEED = 0x9e3779b9;
    var rngState = SEED;
    Math.random = function () {
        rngState = (rngState + 0x6d2b79f5) | 0;
        var t = rngState;
        t = Math.imul(t ^ (t >>> 15), t | 1);
        t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
        return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
    };

    function errorText(e) {
        if (!e) return 'unknown error';
        var msg = e.message || String(e);
        if (e.stack) msg += '\n' + e.stack;
        return msg;
    }

    // Size rule used by plotly.js's own baseline images (test/image/
    // make_baseline.py): 700 x 500, unless layout.autosize is unset or false
    // and layout.width / layout.height are given.
    function defaultSize(layout) {
        var w = 700, h = 500;
        if (!layout.autosize) {
            if (typeof layout.width === 'number' && layout.width > 0) w = layout.width;
            if (typeof layout.height === 'number' && layout.height > 0) h = layout.height;
        }
        return { width: w, height: h };
    }

    // options: { width, height } in CSS px; either may be omitted.
    g.__plotkiln_start = function (figureJson, optionsJson) {
        var gen = ++generation;
        rngState = SEED;
        state = { done: false, svg: null, error: null };
        var fig, opts;
        try {
            fig = typeof figureJson === 'string' ? JSON.parse(figureJson) : figureJson;
            opts = optionsJson ? JSON.parse(optionsJson) : {};
        } catch (e) {
            state = { done: true, svg: null, error: 'invalid JSON: ' + errorText(e) };
            return;
        }
        if (!fig || typeof fig !== 'object') {
            state = { done: true, svg: null, error: 'figure must be a JSON object' };
            return;
        }
        var data = fig.data || [];
        var layout = fig.layout || {};
        var config = fig.config || {};
        var size = defaultSize(layout);
        try {
            g.Plotly.toImage({ data: data, layout: layout, config: config }, {
                format: 'svg',
                width: opts.width || size.width,
                height: opts.height || size.height,
                scale: 1,
                imageDataOnly: true
            }).then(function (svg) {
                if (gen === generation) state = { done: true, svg: svg, error: null };
            }, function (e) {
                if (gen === generation) state = { done: true, svg: null, error: errorText(e) };
            });
        } catch (e) {
            state = { done: true, svg: null, error: errorText(e) };
        }
    };

    // returns a JSON string: {"done":bool,"svg":string|null,"error":string|null}
    g.__plotkiln_poll = function () {
        return JSON.stringify(state);
    };

    // Clears document state between figures so one runtime can render many.
    g.__plotkiln_reset = function () {
        generation++;
        g.__plotkiln_resetTimers();
        if (g.__plotkiln_dom) g.__plotkiln_dom.resetPerRender();
        var body = g.document.body;
        while (body.childNodes.length) body.removeChild(body.childNodes[0]);
        var head = g.document.head;
        // plotly.js injects a <style> for its CSS rules once; keep it
        void head;
        state = { done: true, svg: null, error: null };
    };

    g.__plotkiln_version = function () {
        return g.Plotly && g.Plotly.version;
    };
})(globalThis);
