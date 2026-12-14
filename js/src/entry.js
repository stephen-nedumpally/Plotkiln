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
    // Inspect support: when a render is started with {inspect: true}, the
    // first SVG serialisation of the render (plotly.js's toSVG, which runs
    // just before toImage purges its graph div) also records plotly.js's
    // internal state. __plotkiln_inspect() returns it; reset clears it.
    var inspectArmed = false;
    var inspectDump = null;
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
        inspectArmed = false;
        inspectDump = null;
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
        inspectArmed = !!opts.inspect;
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
        inspectArmed = false;
        inspectDump = null;
    };

    // ---- inspect -------------------------------------------------------
    //
    // A dump of plotly.js internals (gd._fullLayout, gd._fullData) and of a
    // few DOM anchors, used as ground truth for the native renderer.
    // Read-only: nothing here changes the figure or the SVG.

    // Plain JSON copy with sorted keys. Keys starting with '_' are dropped
    // unless listed in `keep`; functions and DOM nodes are dropped;
    // non-finite numbers become null.
    function plain(v, keep, depth) {
        depth = depth || 0;
        if (v === null || v === undefined) return null;
        var t = typeof v;
        if (t === 'number') return isFinite(v) ? v : null;
        if (t === 'string' || t === 'boolean') return v;
        if (t !== 'object' || depth > 8) return null;
        if (v.nodeType || typeof v.node === 'function') return null;
        if (Array.isArray(v) || ArrayBuffer.isView(v)) {
            var arr = [];
            for (var i = 0; i < v.length; i++) arr.push(plain(v[i], null, depth + 1));
            return arr;
        }
        var out = {};
        Object.keys(v).sort().forEach(function (k) {
            if (k.charAt(0) === '_' && !(keep && keep.indexOf(k) !== -1)) return;
            var x = v[k];
            if (typeof x === 'function' || x === undefined) return;
            if (x && typeof x === 'object' && (x.nodeType || typeof x.node === 'function')) return;
            out[k] = plain(x, null, depth + 1);
        });
        return out;
    }

    // Picks keys (in sorted order) from an object; missing keys are left out.
    function pick(obj, keys) {
        var out = {};
        if (!obj) return out;
        keys.slice().sort().forEach(function (k) {
            if (obj[k] !== undefined && typeof obj[k] !== 'function') out[k] = plain(obj[k]);
        });
        return out;
    }

    function sortKeys(v) {
        if (Array.isArray(v)) return v.map(sortKeys);
        if (v && typeof v === 'object') {
            var out = {};
            Object.keys(v).sort().forEach(function (k) { out[k] = sortKeys(v[k]); });
            return out;
        }
        return v;
    }

    function hasClass(el, cls) {
        var c = el.getAttribute && el.getAttribute('class');
        return !!c && (' ' + c + ' ').indexOf(' ' + cls + ' ') !== -1;
    }

    // Elements under `root` (document order) with the tag and class given.
    function findAll(root, tag, cls) {
        var out = [];
        (function walk(n) {
            var kids = n.childNodes || [];
            for (var i = 0; i < kids.length; i++) {
                var c = kids[i];
                if (c.nodeType !== 1) continue;
                if ((!tag || c.localName === tag) && (!cls || hasClass(c, cls))) out.push(c);
                walk(c);
            }
        })(root);
        return out;
    }

    function numAttr(el, name) {
        var v = el.getAttribute(name);
        if (v === null || v === undefined || v === '') return null;
        var n = Number(v);
        return isFinite(n) ? n : v;
    }

    function strAttr(el, name) {
        var v = el.getAttribute(name);
        return v === null || v === undefined ? null : String(v);
    }

    // Where a <text> element was drawn: its own x, y, anchor and
    // transform as plotly.js set them (attribute values are parsed to
    // numbers when they are numbers; transforms stay strings).
    function textPos(el) {
        return {
            anchor: strAttr(el, 'text-anchor'),
            dy: strAttr(el, 'dy'),
            text: el.textContent,
            transform: strAttr(el, 'transform'),
            x: numAttr(el, 'x'),
            y: numAttr(el, 'y')
        };
    }

    var AXIS_KEYS = [
        '_id', 'type', 'range', 'autorange', 'rangemode', '_length', '_offset',
        '_m', '_b', '_rl', 'dtick', 'tick0', '_tickround', '_tickexponent',
        'nticks', 'tickmode', 'tickangle', 'autotickangles', 'ticklen',
        'tickwidth', 'tickcolor', 'ticks', 'ticklabelposition', 'showticklabels',
        'tickfont', 'tickprefix', 'ticksuffix', 'exponentformat', 'showexponent',
        'separatethousands', 'showgrid', 'gridcolor', 'gridwidth', 'zeroline',
        'zerolinecolor', 'zerolinewidth', 'showline', 'linecolor', 'linewidth',
        'mirror', 'automargin', 'side', 'anchor', 'domain', 'overlaying',
        'position', 'color', '_depth',
        // phase 3 (D10): categories, dates, explicit ranges
        '_categories', '_tmin', '_tmax', 'categoryorder', 'categoryarray',
        'calendar', 'tickformat', 'ticklabelmode', 'autotypenumbers', '_r',
        // phase 4 (D3): log axes
        'minorloglabels'
    ];

    function inspectAxis(ax, svgNode) {
        var out = pick(ax, AXIS_KEYS);
        var cls = ax._id + 'tick';
        // the angle fixLabelOverlaps settled on ('auto' resolved), saved by
        // axes.drawLabels in ax._tickAngles[axId + 'tick']
        out.tickangle_used = ax._tickAngles && ax._tickAngles[cls] !== undefined ?
            plain(ax._tickAngles[cls]) : null;
        out.title = ax.title ? pick(ax.title, ['text', 'font', 'standoff']) : null;
        // major ticks only: calcTicks returns minor ticks in the same list
        out.vals = (ax._vals || []).filter(function (d) { return !d.minor; }).map(function (d) {
            // phase 4 (D11): per-label font size and offsets (formatLog
            // sets them per label on log axes)
            return {
                dx: plain(d.dx), dy: plain(d.dy), fontSize: plain(d.fontSize),
                text: d.text === undefined ? null : String(d.text), x: plain(d.x)
            };
        });
        var letter = ax._id.charAt(0);
        // tick labels as drawn: <g class="xtick"><text .../></g>, in the
        // axis layers of this axis's subplots
        out.ticklabels = findAll(svgNode, 'g', cls).map(function (gEl) {
            var t = findAll(gEl, 'text')[0];
            if (!t) return null;
            var p = textPos(t);
            p.group_transform = strAttr(gEl, 'transform');
            // phase 4 (D11): the label's own font size (formatLog sets it
            // per label on log axes)
            var fs = t.style ? t.style.getPropertyValue('font-size') : '';
            p.font_size = fs ? parseFloat(fs) : null;
            return p;
        }).filter(function (p) { return p !== null; });
        var titleEl = findAll(svgNode, 'text', ax._id + 'title')[0] ||
            (ax._id.length === 1 ? findAll(svgNode, 'text', letter + 'title')[0] : null);
        out.title_drawn = titleEl ? textPos(titleEl) : null;
        return out;
    }

    function inspectLegend(fullLayout, svgNode) {
        var leg = fullLayout.legend;
        if (!leg) return null;
        var out = plain(leg, ['_width', '_height', '_effHeight']);
        var gEl = findAll(svgNode, 'g', 'legend')[0];
        if (!gEl) {
            out.drawn = null;
            return out;
        }
        var bg = findAll(gEl, 'rect', 'bg')[0];
        out.drawn = {
            transform: strAttr(gEl, 'transform'),
            bg: bg ? {
                height: numAttr(bg, 'height'), width: numAttr(bg, 'width'),
                x: numAttr(bg, 'x'), y: numAttr(bg, 'y')
            } : null,
            items: findAll(gEl, 'g', 'traces').map(function (item) {
                var t = findAll(item, 'text', 'legendtext')[0];
                return {
                    text: t ? textPos(t) : null,
                    transform: strAttr(item, 'transform')
                };
            })
        };
        return out;
    }

    var TRACE_KEYS = [
        'index', 'type', 'visible', 'mode', 'name', 'showlegend',
        'legendgroup', 'legendrank', 'opacity', 'connectgaps', 'xaxis',
        'yaxis', 'fill', 'cliponaxis', '_length',
        // phase 3 (D10): extremes, bars, stacking
        '_extremes', 'orientation', 'offset', 'width', 'base', 'offsetgroup',
        'alignmentgroup', 'stackgroup', 'stackgaps', 'groupnorm', 'fillcolor',
        // phase 4 (D11): histograms (keys only histogram traces have)
        'xbins', 'ybins', 'nbinsx', 'nbinsy', 'histfunc', 'histnorm',
        'cumulative', 'bingroup', '_xbingroup', '_ybingroup', 'autobinx',
        'autobiny'
    ];
    // phase 4 (D11): box traces only
    var BOX_TRACE_KEYS = ['boxpoints', 'boxmean', 'jitter', 'pointpos', 'notched',
        'notchwidth', 'whiskerwidth', 'quartilemethod', 'sdmultiple', 'sizemode',
        'showwhiskers', 'x0', 'y0', '_offsetIndex'];

    // At most this many calcdata points and drawn paths per trace, so a
    // 100,000-point figure still gives a small dump.
    var MAX_POINTS = 2000;

    var BAR_CD_KEYS = ['p', 's', 'b', 'p0', 'p1', 's0', 's1', 'w', 'isBlank'];
    // phase 4 (D11): histogram calcdata adds the hover span (ph0, ph1, as
    // crossTraceCalc leaves them), the input points of each bin (pts, at
    // most MAX_PTS per bin; npts is the full count), width1 of a single
    // bin and the colour merged from marker.color
    var HIST_CD_KEYS = BAR_CD_KEYS.concat(['ph0', 'ph1', 'width1', 'mc']);
    var MAX_PTS = 1000;
    var SCATTER_CD_KEYS = ['x', 'y', 'mrc', 'mx', 'mcc', 'mlw', 'mlcc', 'mo', 'gap'];
    var CD_T_KEYS = ['barwidth', 'poffset', 'bardelta', 'barlength', 'poffsetIsArray',
        'barwidthIsArray'];
    // phase 4 (D11): box calcdata (statistics per box, unrounded), the box
    // points drawn (pts2: value, input index, position after jitter as
    // plot.js left it in x and y, and the suspected-outlier flag), the
    // sample size (npts) and the offsets cross-trace calc and plot.js left
    // in t
    var BOX_CD_KEYS = ['pos', 'q1', 'med', 'q3', 'lf', 'uf', 'lo', 'uo', 'mean', 'sd',
        'ln', 'un', 'min', 'max'];
    var BOX_T_KEYS = ['num', 'dPos', 'bPos', 'bdPos', 'wdPos', 'wHover', 'empty'];

    // gd.calcdata[i]: the per-point values the drawing step reads, unrounded.
    function inspectCalcdata(cd, type) {
        if (!cd || !cd.length) return null;
        if (type === 'box') {
            return {
                n: cd.length,
                points: cd.slice(0, MAX_POINTS).map(function (d) {
                    var o = pick(d, BOX_CD_KEYS);
                    if (Array.isArray(d.pts)) o.npts = d.pts.length;
                    if (Array.isArray(d.pts2)) {
                        o.npts2 = d.pts2.length;
                        o.pts2 = d.pts2.length <= MAX_PTS ? d.pts2.map(function (p) {
                            return pick(p, ['v', 'i', 'x', 'y', 'so']);
                        }) : null;
                    }
                    return o;
                }),
                t: cd[0] && cd[0].t ? pick(cd[0].t, BOX_T_KEYS) : null
            };
        }
        var keys = type === 'histogram' ? HIST_CD_KEYS :
            type === 'bar' ? BAR_CD_KEYS : SCATTER_CD_KEYS;
        return {
            n: cd.length,
            points: cd.slice(0, MAX_POINTS).map(function (d) {
                var o = pick(d, keys);
                if (type === 'histogram' && Array.isArray(d.pts)) {
                    o.npts = d.pts.length;
                    o.pts = d.pts.length <= MAX_PTS ? plain(d.pts) : null;
                }
                return o;
            }),
            t: cd[0] && cd[0].t ? pick(cd[0].t, CD_T_KEYS) : null
        };
    }

    function inspectTrace(tr) {
        var out = pick(tr, tr.type === 'box' ? TRACE_KEYS.concat(BOX_TRACE_KEYS) : TRACE_KEYS);
        if (tr.marker) {
            var isBox = tr.type === 'box';
            out.marker = pick(tr.marker, ['size', 'color', 'opacity', 'symbol',
                'sizeref', 'sizemode', 'sizemin'].concat(isBox ? ['outliercolor', 'angle'] : []));
            out.marker.line = tr.marker.line ? pick(tr.marker.line, ['width', 'color']
                .concat(isBox ? ['outliercolor', 'outlierwidth'] : [])) : null;
        } else {
            out.marker = null;
        }
        out.line = tr.line ? pick(tr.line, ['color', 'width', 'dash', 'shape', 'simplify']) : null;
        return out;
    }

    // phase 4 (D11): colour scales. Per trace, null unless the trace's
    // marker or marker.line is coloured by a scale (Drawing.tryColorscale's
    // test): the resolved scale settings and every point's colour as drawn
    // (d.mcc, d.mlcc, which Drawing.singlePointStyle writes onto calcdata).
    // Absent from the dump when no trace has a scale.
    var SCALE_KEYS = ['colorscale', 'reversescale', 'autocolorscale', 'cauto',
        'cmin', 'cmax', 'cmid', 'coloraxis', 'showscale', '_colorAx'];

    function scaled(cont) {
        return !!(cont && (cont.colorscale || cont._colorAx) &&
            (Array.isArray(cont.color) || ArrayBuffer.isView(cont.color)));
    }

    function inspectScale(fl, cont) {
        var out = pick(cont, SCALE_KEYS.filter(function (k) { return k !== '_colorAx'; }));
        var ax = cont._colorAx;
        if (ax) {
            out.colorscale = plain(ax.colorscale);
            out.reversescale = ax.reversescale;
            out.cmin = plain(ax.cmin);
            out.cmax = plain(ax.cmax);
            out.cmid = plain(ax.cmid);
            out.cauto = ax.cauto;
            out.showscale = ax.showscale;
        }
        return out;
    }

    function inspectColorscales(gd) {
        var fl = gd._fullLayout;
        var any = false;
        var out = (gd._fullData || []).map(function (tr, i) {
            var m = tr.marker;
            if (!m || !(scaled(m) || scaled(m.line))) return null;
            any = true;
            var cd = (gd.calcdata || [])[i] || [];
            var pts = cd.slice(0, MAX_POINTS);
            return {
                marker: scaled(m) ? inspectScale(fl, m) : null,
                marker_line: scaled(m.line) ? inspectScale(fl, m.line) : null,
                mcc: scaled(m) ? pts.map(function (d) { return d.mcc === undefined ? null : d.mcc; }) : null,
                mlcc: scaled(m.line) ? pts.map(function (d) { return d.mlcc === undefined ? null : d.mlcc; }) : null
            };
        });
        return any ? out : undefined;
    }

    // phase 4 (D11): colour bars as drawn, in document order, absent when
    // none is: the options (with the resolved gradient and z range), the
    // hidden axis's ticks, the box (rect.cbbg), outline, fill rect and its
    // gradient stops, the group's transform and bounding box, and the title.
    function rectOf(el) {
        return el ? {
            height: numAttr(el, 'height'), width: numAttr(el, 'width'),
            x: numAttr(el, 'x'), y: numAttr(el, 'y'), style: strAttr(el, 'style')
        } : null;
    }

    function inspectColorbars(gd, svgNode) {
        var els = findAll(svgNode, 'g', 'colorbar');
        if (!els.length) return undefined;
        return els.map(function (el) {
            var opts = el.__data__ || {};
            var ax = opts._axis;
            var axOut = ax ? pick(ax, AXIS_KEYS) : null;
            var fill = findAll(el, 'rect', 'cbfill')[0];
            var gradId = null;
            var stops = null;
            if (fill) {
                var st = strAttr(fill, 'style') || '';
                var m = /url\(['"]?#([^'")]+)/.exec(st);
                gradId = m ? m[1] : null;
                if (gradId) {
                    var gEl = findAll(svgNode, 'linearGradient').filter(function (x) {
                        return strAttr(x, 'id') === gradId;
                    })[0];
                    if (gEl) {
                        stops = {
                            x1: strAttr(gEl, 'x1'), x2: strAttr(gEl, 'x2'),
                            y1: strAttr(gEl, 'y1'), y2: strAttr(gEl, 'y2'),
                            stops: findAll(gEl, 'stop').map(function (s) {
                                return {
                                    offset: strAttr(s, 'offset'),
                                    color: strAttr(s, 'stop-color'),
                                    opacity: strAttr(s, 'stop-opacity')
                                };
                            })
                        };
                    }
                }
            }
            var fills = findAll(el, 'g', 'cbfills')[0];
            var titleEl = findAll(el, 'text', null).filter(function (t) {
                return /title/.test(strAttr(t, 'class') || '');
            })[0];
            var bb = null;
            if (el.getBBox) {
                try {
                    var b = el.getBBox();
                    bb = { height: b.height, width: b.width, x: b.x, y: b.y };
                } catch (e) { bb = null; }
            }
            return {
                axis: axOut,
                bbox: bb,
                bg: rectOf(findAll(el, 'rect', 'cbbg')[0]),
                class: strAttr(el, 'class'),
                fill: rectOf(fill),
                fills_transform: fills ? strAttr(fills, 'transform') : null,
                gradient: stops,
                opts: pick(opts, ['len', 'lenmode', 'thickness', 'thicknessmode',
                    'orientation', 'x', 'y', 'xanchor', 'yanchor', 'xref', 'yref',
                    'xpad', 'ypad', 'outlinewidth', 'outlinecolor', 'borderwidth',
                    'bordercolor', 'bgcolor', 'ticks', 'ticklen', 'tickwidth',
                    'ticklabelposition', 'title', '_fillgradient', '_zrange',
                    '_lenFrac', '_thickFrac', '_uFrac', '_vFrac']),
                outline: rectOf(findAll(el, 'rect', 'cboutline')[0]),
                ticklabels: findAll(el, 'text').filter(function (t) {
                    return /tick$/.test(strAttr(t.parentNode, 'class') || '');
                }).map(function (t) {
                    var p = textPos(t);
                    p.group_transform = strAttr(t.parentNode, 'transform');
                    return p;
                }),
                title: titleEl ? textPos(titleEl) : null,
                transform: strAttr(el, 'transform')
            };
        });
    }

    function inspect(gd, svgNode) {
        var fl = gd._fullLayout;
        var fig = pick(fl, ['width', 'height', '_size', 'margin', 'paper_bgcolor',
            'plot_bgcolor', 'font', 'colorway', 'separators', 'showlegend',
            'barmode', 'bargap', 'bargroupgap', 'barnorm', 'hovermode',
            'boxmode', 'boxgap', 'boxgroupgap']);
        if (fl._numBoxes) fig._numBoxes = fl._numBoxes;
        fig.title = fl.title ? pick(fl.title, ['text', 'x', 'y', 'xref', 'yref',
            'xanchor', 'yanchor', 'pad', 'font', 'automargin']) : null;
        // phase 4 (D11): the histogram bin groups crossTraceDefaults and
        // calc left (fullLayout._histogramBinOpts), traces by index
        if (fl._histogramBinOpts) {
            var hb = {};
            Object.keys(fl._histogramBinOpts).forEach(function (k) {
                var o = fl._histogramBinOpts[k];
                var e = pick(o, ['axType', 'calendar', 'dirs', 'start', 'end', 'size',
                    'nbins', 'startFound', 'endFound', 'sizeFound', 'nbinsFound']);
                e.traces = (o.traces || []).map(function (t) { return t.index; });
                hb[k] = e;
            });
            fig.histogram_bin_opts = hb;
        }
        var gt = findAll(svgNode, 'text', 'gtitle')[0];
        fig.title_drawn = gt ? textPos(gt) : null;

        var axisNames = Object.keys(fl).filter(function (k) {
            return /^[xy]axis\d*$/.test(k) && fl[k] && fl[k]._id;
        }).sort();
        var axes = {};
        axisNames.forEach(function (k) { axes[fl[k]._id] = inspectAxis(fl[k], svgNode); });

        var plot = null;
        var cart = (fl._subplots && fl._subplots.cartesian) || [];
        var plots = {};
        cart.forEach(function (id) {
            var p = fl._plots && fl._plots[id];
            if (!p || !p.xaxis || !p.yaxis) return;
            plots[id] = {
                h: p.yaxis._length, w: p.xaxis._length,
                x: p.xaxis._offset, y: p.yaxis._offset
            };
        });
        if (cart.length) plot = plots;

        // trace groups as drawn, in document order: <g class="trace scatter
        // traceUID"> with its marker paths and line paths, and (phase 3, D10)
        // the drawn geometry: d and transform of points (markers and bars),
        // lines and fills, at most MAX_POINTS of each
        function geom(p) {
            return { d: strAttr(p, 'd'), transform: strAttr(p, 'transform') };
        }
        function paths(gEl, cls) {
            return findAll(gEl, 'path', cls).slice(0, MAX_POINTS).map(geom);
        }
        // markers are <path class="point">; bars are <g class="point"><path>
        function points(gEl) {
            var out = [];
            findAll(gEl, null, 'point').forEach(function (el) {
                if (out.length >= MAX_POINTS) return;
                if (el.localName === 'path') out.push(geom(el));
                else findAll(el, 'path').forEach(function (p) { out.push(geom(p)); });
            });
            return out.slice(0, MAX_POINTS);
        }
        var drawnTraces = findAll(svgNode, 'g', 'trace').map(function (gEl) {
            var cls = (gEl.getAttribute('class') || '').split(/\s+/);
            var geometry = {
                fills: paths(gEl, 'js-fill'),
                lines: paths(gEl, 'js-line'),
                points: points(gEl)
            };
            // phase 4 (D11): a box trace group's box and mean paths
            if (cls[1] === 'boxes') {
                geometry.boxes = paths(gEl, 'box');
                geometry.means = paths(gEl, 'mean');
            }
            return {
                geometry: geometry,
                lines: findAll(gEl, 'path', 'js-line').length,
                points: findAll(gEl, 'path', 'point').length,
                type: cls[1] || null
            };
        });

        // trace layers of each subplot in drawing order: the children of
        // <g class="overplot"><g class="xy"> ("barlayer mlayer",
        // "scatterlayer mlayer", ...), keyed by subplot id
        function kidsOf(el) {
            var out = [];
            var kids = el.childNodes || [];
            for (var i = 0; i < kids.length; i++) if (kids[i].nodeType === 1) out.push(kids[i]);
            return out;
        }
        var layers = {};
        findAll(svgNode, 'g', 'overplot').forEach(function (op) {
            kidsOf(op).forEach(function (sp) {
                layers[strAttr(sp, 'class')] = kidsOf(sp).map(function (l) { return strAttr(l, 'class'); });
            });
        });

        var calcdata = (gd.calcdata || []).map(function (cd, i) {
            var tr = gd._fullData && gd._fullData[i];
            return inspectCalcdata(cd, tr && tr.type);
        });

        return sortKeys({
            axes: axes,
            calcdata: calcdata,
            colorbars: inspectColorbars(gd, svgNode),
            colorscales: inspectColorscales(gd),
            drawn_traces: drawnTraces,
            layers: layers,
            figure: fig,
            legend: inspectLegend(fl, svgNode),
            plotly_version: g.Plotly.version,
            subplots: plot,
            traces: (gd._fullData || []).map(inspectTrace)
        });
    }

    // Hook plotly.js's single call to XMLSerializer in toSVG: at that point
    // the plot is complete and gd still has its _fullLayout.
    var serialize = g.XMLSerializer.prototype.serializeToString;
    g.XMLSerializer.prototype.serializeToString = function (node) {
        if (inspectArmed) {
            inspectArmed = false;
            try {
                var gd = node;
                while (gd && !gd._fullLayout) gd = gd.parentNode;
                inspectDump = gd ? JSON.stringify(inspect(gd, node)) :
                    JSON.stringify({ error: 'graph div not found' });
            } catch (e) {
                inspectDump = JSON.stringify({ error: 'inspect failed: ' + errorText(e) });
            }
        }
        return serialize.call(this, node);
    };

    // Returns the inspect dump (a JSON string) of the last render started
    // with {inspect: true}, or null. Call after __plotkiln_poll() reports
    // done and before __plotkiln_reset().
    g.__plotkiln_inspect = function () {
        return inspectDump;
    };

    g.__plotkiln_version = function () {
        return g.Plotly && g.Plotly.version;
    };
})(globalThis);
