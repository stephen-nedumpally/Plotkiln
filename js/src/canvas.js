/*
 * Minimal 2D canvas for plotly.js inside QuickJS.
 *
 * plotly.js uses a canvas in two places in the SVG bundle:
 *   - heatmap: createImageData / putImageData, or fillStyle + fillRect bricks,
 *     then toDataURL('image/png') into an <image> element;
 *   - image trace: fillStyle + fillRect per pixel, drawImage of a decoded
 *     source image, getImageData, toDataURL.
 * So this canvas is an RGBA pixel buffer with axis-aligned rectangle fills
 * (source-over), pixel get/put, image draw at an offset, and PNG export.
 *
 * Host hooks (optional, provided by the Rust engine):
 *   __plotkiln_encode_png(width, height, Uint8Array rgba) -> base64 string
 *   __plotkiln_decode_image(dataUri) -> [width, height, Uint8Array rgba] | null
 * Without them a slower JavaScript PNG encoder is used and source images
 * cannot be decoded.
 */
(function (g) {
    'use strict';

    // ------------------------------------------------------------------
    // CSS colour parsing (rgb, rgba, hsl, hsla, #hex, a few names)
    // ------------------------------------------------------------------

    var NAMED = {
        black: [0, 0, 0, 1], white: [255, 255, 255, 1], red: [255, 0, 0, 1], green: [0, 128, 0, 1],
        blue: [0, 0, 255, 1], transparent: [0, 0, 0, 0], gray: [128, 128, 128, 1], grey: [128, 128, 128, 1]
    };

    function clamp(v, lo, hi) { return v < lo ? lo : v > hi ? hi : v; }

    function hslToRgb(h, s, l) {
        h = ((h % 360) + 360) % 360 / 360;
        if (s === 0) return [l * 255, l * 255, l * 255];
        var q = l < 0.5 ? l * (1 + s) : l + s - l * s;
        var p = 2 * l - q;
        function hue(t) {
            if (t < 0) t += 1;
            if (t > 1) t -= 1;
            if (t < 1 / 6) return p + (q - p) * 6 * t;
            if (t < 1 / 2) return q;
            if (t < 2 / 3) return p + (q - p) * (2 / 3 - t) * 6;
            return p;
        }
        return [hue(h + 1 / 3) * 255, hue(h) * 255, hue(h - 1 / 3) * 255];
    }

    var colorCache = new Map();

    // returns [r, g, b, a] with r, g, b in 0..255 and a in 0..1, or null
    function parseColor(str) {
        var s = String(str).trim().toLowerCase();
        var hit = colorCache.get(s);
        if (hit !== undefined) return hit;
        var out = null;
        var m;
        if (NAMED[s]) out = NAMED[s];
        else if ((m = /^#([0-9a-f]{3,8})$/.exec(s))) {
            var h = m[1];
            if (h.length === 3 || h.length === 4) h = h.split('').map(function (c) { return c + c; }).join('');
            if (h.length === 6 || h.length === 8) {
                out = [parseInt(h.slice(0, 2), 16), parseInt(h.slice(2, 4), 16), parseInt(h.slice(4, 6), 16),
                    h.length === 8 ? parseInt(h.slice(6, 8), 16) / 255 : 1];
            }
        } else if ((m = /^(rgba?|hsla?)\(([^)]*)\)$/.exec(s))) {
            var parts = m[2].split(/[\s,\/]+/).filter(Boolean);
            var nums = parts.map(function (p) { return parseFloat(p); });
            var alpha = parts.length > 3 ? (/%$/.test(parts[3]) ? nums[3] / 100 : nums[3]) : 1;
            if (m[1][0] === 'r') {
                var rgb = parts.slice(0, 3).map(function (p, i) { return /%$/.test(p) ? nums[i] * 2.55 : nums[i]; });
                out = [rgb[0], rgb[1], rgb[2], alpha];
            } else {
                var c = hslToRgb(nums[0], nums[1] / 100, nums[2] / 100);
                out = [c[0], c[1], c[2], alpha];
            }
            if (out.some(function (v) { return isNaN(v); })) out = null;
            else out = [clamp(Math.round(out[0]), 0, 255), clamp(Math.round(out[1]), 0, 255), clamp(Math.round(out[2]), 0, 255), clamp(out[3], 0, 1)];
        }
        if (colorCache.size > 100000) colorCache.clear();
        colorCache.set(s, out);
        return out;
    }

    // ------------------------------------------------------------------
    // PNG encoding (JavaScript fallback: zlib "stored" blocks, no compression)
    // ------------------------------------------------------------------

    var CRC_TABLE = (function () {
        var t = new Uint32Array(256);
        for (var n = 0; n < 256; n++) {
            var c = n;
            for (var k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
            t[n] = c >>> 0;
        }
        return t;
    })();

    function crc32(bytes, start, end) {
        var c = 0xffffffff;
        for (var i = start; i < end; i++) c = CRC_TABLE[(c ^ bytes[i]) & 0xff] ^ (c >>> 8);
        return (c ^ 0xffffffff) >>> 0;
    }

    function encodePngJs(w, h, rgba) {
        var rowLen = w * 4 + 1;
        var raw = new Uint8Array(rowLen * h);
        for (var y = 0; y < h; y++) {
            raw[y * rowLen] = 0; // filter: none
            raw.set(rgba.subarray(y * w * 4, (y + 1) * w * 4), y * rowLen + 1);
        }
        var nBlocks = Math.max(1, Math.ceil(raw.length / 65535));
        var zlen = 2 + raw.length + nBlocks * 5 + 4;
        var total = 8 + 25 + 12 + zlen + 12;
        var out = new Uint8Array(total);
        var p = 0;
        function u32(v) { out[p++] = v >>> 24 & 255; out[p++] = v >>> 16 & 255; out[p++] = v >>> 8 & 255; out[p++] = v & 255; }
        function bytes(arr) { for (var i = 0; i < arr.length; i++) out[p++] = arr[i]; }
        bytes([137, 80, 78, 71, 13, 10, 26, 10]);
        // IHDR
        u32(13);
        var s = p;
        bytes([73, 72, 68, 82]);
        u32(w); u32(h);
        bytes([8, 6, 0, 0, 0]);
        u32(crc32(out, s, p));
        // IDAT
        u32(zlen);
        s = p;
        bytes([73, 68, 65, 84]);
        out[p++] = 0x78; out[p++] = 0x01;
        var a = 1, b = 0;
        for (var i = 0; i < raw.length; i++) { a = (a + raw[i]) % 65521; b = (b + a) % 65521; }
        for (var k = 0; k < nBlocks; k++) {
            var from = k * 65535;
            var len = Math.min(65535, raw.length - from);
            out[p++] = k === nBlocks - 1 ? 1 : 0;
            out[p++] = len & 255; out[p++] = len >>> 8;
            out[p++] = ~len & 255; out[p++] = (~len >>> 8) & 255;
            out.set(raw.subarray(from, from + len), p);
            p += len;
        }
        u32(((b << 16) | a) >>> 0);
        u32(crc32(out, s, p));
        // IEND
        u32(0);
        s = p;
        bytes([73, 69, 78, 68]);
        u32(crc32(out, s, p));
        var bin = '';
        for (var j = 0; j < out.length; j += 8192) bin += String.fromCharCode.apply(null, out.subarray(j, j + 8192));
        return g.btoa(bin);
    }

    function encodePng(w, h, rgba) {
        if (w === 0 || h === 0) return 'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==';
        if (typeof g.__plotkiln_encode_png === 'function') return g.__plotkiln_encode_png(w, h, new Uint8Array(rgba.buffer, rgba.byteOffset, rgba.length));
        return encodePngJs(w, h, rgba);
    }

    // ------------------------------------------------------------------
    // ImageData and the 2D context
    // ------------------------------------------------------------------

    function ImageData(w, h, data) {
        this.width = w;
        this.height = h;
        this.data = data || new Uint8ClampedArray(w * h * 4);
    }

    function Context2D(canvas) {
        this.canvas = canvas;
        this.fillStyle = '#000000';
        this.strokeStyle = '#000000';
        this.globalAlpha = 1;
        this.imageSmoothingEnabled = true;
        this.lineWidth = 1;
        this.font = '10px sans-serif';
        this.globalCompositeOperation = 'source-over';
    }

    function pixels(canvas) {
        var need = canvas.width * canvas.height * 4;
        if (!canvas.__pixels || canvas.__pixels.length !== need) canvas.__pixels = new Uint8ClampedArray(need);
        return canvas.__pixels;
    }

    Context2D.prototype.fillRect = function (x, y, w, h) {
        if (w < 0) { x += w; w = -w; }
        if (h < 0) { y += h; h = -h; }
        var cw = this.canvas.width, ch = this.canvas.height;
        // pixels whose centre lies inside the rectangle
        var x0 = clamp(Math.round(x), 0, cw), x1 = clamp(Math.round(x + w), 0, cw);
        var y0 = clamp(Math.round(y), 0, ch), y1 = clamp(Math.round(y + h), 0, ch);
        if (x1 <= x0 || y1 <= y0) return;
        var c = parseColor(this.fillStyle);
        if (!c) return;
        var sa = c[3] * this.globalAlpha;
        var px = pixels(this.canvas);
        var copy = this.globalCompositeOperation === 'copy';
        for (var yy = y0; yy < y1; yy++) {
            var row = yy * cw * 4;
            for (var xx = x0; xx < x1; xx++) {
                var i = row + xx * 4;
                if (sa >= 1 || copy) {
                    px[i] = c[0]; px[i + 1] = c[1]; px[i + 2] = c[2]; px[i + 3] = Math.round(sa * 255);
                } else if (sa > 0) {
                    // source-over on non-premultiplied RGBA
                    var da = px[i + 3] / 255;
                    var oa = sa + da * (1 - sa);
                    px[i] = (c[0] * sa + px[i] * da * (1 - sa)) / oa;
                    px[i + 1] = (c[1] * sa + px[i + 1] * da * (1 - sa)) / oa;
                    px[i + 2] = (c[2] * sa + px[i + 2] * da * (1 - sa)) / oa;
                    px[i + 3] = Math.round(oa * 255);
                }
            }
        }
    };

    Context2D.prototype.clearRect = function (x, y, w, h) {
        var saved = [this.fillStyle, this.globalCompositeOperation];
        this.fillStyle = 'rgba(0,0,0,0)';
        this.globalCompositeOperation = 'copy';
        this.fillRect(x, y, w, h);
        this.fillStyle = saved[0];
        this.globalCompositeOperation = saved[1];
    };

    Context2D.prototype.createImageData = function (w, h) {
        if (w && typeof w === 'object') return new ImageData(w.width, w.height);
        return new ImageData(Math.abs(w | 0), Math.abs(h | 0));
    };

    Context2D.prototype.getImageData = function (sx, sy, sw, sh) {
        var out = new ImageData(sw, sh);
        var px = pixels(this.canvas), cw = this.canvas.width, ch = this.canvas.height;
        for (var y = 0; y < sh; y++) {
            var srcY = sy + y;
            if (srcY < 0 || srcY >= ch) continue;
            for (var x = 0; x < sw; x++) {
                var srcX = sx + x;
                if (srcX < 0 || srcX >= cw) continue;
                var s = (srcY * cw + srcX) * 4, d = (y * sw + x) * 4;
                out.data[d] = px[s]; out.data[d + 1] = px[s + 1]; out.data[d + 2] = px[s + 2]; out.data[d + 3] = px[s + 3];
            }
        }
        return out;
    };

    Context2D.prototype.putImageData = function (img, dx, dy) {
        var px = pixels(this.canvas), cw = this.canvas.width, ch = this.canvas.height;
        dx = dx | 0; dy = dy | 0;
        for (var y = 0; y < img.height; y++) {
            var ty = dy + y;
            if (ty < 0 || ty >= ch) continue;
            var x0 = Math.max(0, -dx), x1 = Math.min(img.width, cw - dx);
            if (x1 <= x0) continue;
            px.set(img.data.subarray((y * img.width + x0) * 4, (y * img.width + x1) * 4), (ty * cw + dx + x0) * 4);
        }
    };

    // drawImage(image, dx, dy): copies the source's pixels (another canvas or
    // a decoded Image) at an integer offset. Scaling forms are not used by
    // plotly.js's SVG traces.
    Context2D.prototype.drawImage = function (src, dx, dy) {
        var sp = src && (src.__pixels || null);
        if (!sp) return;
        this.putImageData(new ImageData(src.width, src.height, sp), dx || 0, dy || 0);
    };

    ['beginPath', 'closePath', 'moveTo', 'lineTo', 'rect', 'arc', 'fill', 'stroke', 'save', 'restore',
        'translate', 'scale', 'rotate', 'setTransform', 'resetTransform', 'clip', 'fillText', 'strokeText',
        'bezierCurveTo', 'quadraticCurveTo', 'setLineDash'].forEach(function (name) {
        Context2D.prototype[name] = function () {};
    });
    Context2D.prototype.measureText = function (text) {
        var m = /(\d+(?:\.\d+)?)px\s+(.*)$/.exec(this.font) || [0, 10, 'sans-serif'];
        var r = g.__plotkiln_dom.measure(String(text), { family: m[2], size: +m[1], weight: 400, style: 'normal' });
        return { width: r.width, actualBoundingBoxAscent: r.ascent, actualBoundingBoxDescent: r.descent };
    };

    // ------------------------------------------------------------------
    // Hook canvas and image creation into the DOM shim
    // ------------------------------------------------------------------

    function upgradeCanvas(el) {
        el.__pixels = null;
        var w = 300, h = 150;
        Object.defineProperty(el, 'width', {
            get: function () { return w; },
            set: function (v) { w = Math.max(0, v | 0); el.__pixels = null; el.setAttribute('width', w); }
        });
        Object.defineProperty(el, 'height', {
            get: function () { return h; },
            set: function (v) { h = Math.max(0, v | 0); el.__pixels = null; el.setAttribute('height', h); }
        });
        var ctx = null;
        el.getContext = function (kind) {
            if (kind !== '2d') return null;
            if (!ctx) ctx = new Context2D(el);
            return ctx;
        };
        el.toDataURL = function () {
            return 'data:image/png;base64,' + encodePng(w, h, pixels(el));
        };
        return el;
    }

    var doc = g.document;
    var createElement = doc.createElement;
    var createElementNS = doc.createElementNS;
    doc.createElement = function (tag) {
        var el = createElement.call(this, tag);
        return String(tag).toLowerCase() === 'canvas' ? upgradeCanvas(el) : el;
    };
    doc.createElementNS = function (ns, tag) {
        var el = createElementNS.call(this, ns, tag);
        return String(tag).toLowerCase() === 'canvas' && ns !== g.__plotkiln_dom.SVG_NS ? upgradeCanvas(el) : el;
    };

    // Image: decoding of a data URI is done by the host. onload fires on the
    // next timer tick, as in a browser.
    function Image() {
        this.width = 0;
        this.height = 0;
        this.naturalWidth = 0;
        this.naturalHeight = 0;
        this.complete = false;
        this.onload = null;
        this.onerror = null;
        this.__pixels = null;
        this._src = '';
    }
    Image.prototype.setAttribute = function (name, value) {
        if (name === 'src') this.src = value;
        else this[name] = value;
    };
    Object.defineProperty(Image.prototype, 'src', {
        get: function () { return this._src; },
        set: function (v) {
            var self = this;
            self._src = String(v);
            var res = typeof g.__plotkiln_decode_image === 'function' ? g.__plotkiln_decode_image(self._src) : null;
            g.setTimeout(function () {
                if (res) {
                    self.width = self.naturalWidth = res[0];
                    self.height = self.naturalHeight = res[1];
                    self.__pixels = new Uint8ClampedArray(res[2]);
                    self.complete = true;
                    if (self.onload) self.onload();
                } else if (self.onerror) self.onerror(new Error('image decode failed'));
            }, 0);
        }
    });
    Image.prototype.addEventListener = function (type, fn) {
        if (type === 'load') this.onload = fn;
        if (type === 'error') this.onerror = fn;
    };
    g.Image = Image;
    g.HTMLImageElement = Image;
    g.ImageData = ImageData;
    g.CanvasRenderingContext2D = Context2D;
    g.__plotkiln_canvas = { parseColor: parseColor, encodePngJs: encodePngJs };
})(globalThis);
