/*
 * Headless DOM for running plotly.js inside QuickJS.
 *
 * Scope: only what plotly.js 2D and its d3 v3 fork call while drawing a
 * static plot. Not a general DOM. Geometry (getBBox, getBoundingClientRect,
 * getComputedTextLength, getTotalLength) is computed here from attributes,
 * and every text width comes from the Rust host through
 * globalThis.__plotkiln_measure, so layout and the final PNG use the same
 * fonts.
 *
 * Coordinate model: CSS positioning is ignored. getBoundingClientRect returns
 * the element's box mapped through its own transform and every ancestor's
 * transform, i.e. in the root's user space. That matches how plotly.js uses
 * it (Drawing.bBox subtracts a reference point measured the same way).
 */
(function (g) {
    'use strict';

    var SVG_NS = 'http://www.w3.org/2000/svg';
    var XHTML_NS = 'http://www.w3.org/1999/xhtml';
    var XLINK_NS = 'http://www.w3.org/1999/xlink';
    var XML_NS = 'http://www.w3.org/XML/1998/namespace';
    var XMLNS_NS = 'http://www.w3.org/2000/xmlns/';

    // ------------------------------------------------------------------
    // Text measurement (host bridge)
    // ------------------------------------------------------------------

    var measureCache = new Map();

    // Returns {width, ascent, descent} in px for one run of text.
    function measure(text, font) {
        var key = font.family + '|' + font.size + '|' + font.weight + '|' + font.style + '|' + text;
        var hit = measureCache.get(key);
        if (hit) return hit;
        var out;
        if (typeof g.__plotkiln_measure === 'function') {
            // host returns [width, ascent, descent]
            var r = g.__plotkiln_measure(text, font.family, font.size, String(font.weight), font.style);
            out = { width: r[0], ascent: r[1], descent: r[2] };
        } else {
            // fallback used only when the host is missing (tests of the shim)
            out = { width: text.length * font.size * 0.6, ascent: font.size * 0.9, descent: font.size * 0.25 };
        }
        if (measureCache.size > 50000) measureCache.clear();
        measureCache.set(key, out);
        return out;
    }

    // ------------------------------------------------------------------
    // CSS style declaration
    // ------------------------------------------------------------------

    function dashed(name) {
        if (name.indexOf('-') !== -1 || name === name.toLowerCase()) return name;
        return name.replace(/[A-Z]/g, function (m) { return '-' + m.toLowerCase(); });
    }

    function StyleStore() {
        this.props = new Map();
    }

    var GENERIC_FAMILIES = { serif: 1, 'sans-serif': 1, monospace: 1, cursive: 1, fantasy: 1, 'system-ui': 1, inherit: 1, initial: 1 };

    // Browsers re-serialise font-family the CSSOM way: each family name that
    // is not a plain identifier comes back in double quotes. plotly.js's SVG
    // export relies on that (it swaps the quotes for a marker and back), so
    // we normalise the same way.
    function normalizeFontFamily(v) {
        var out = [];
        var cur = '';
        var quote = null;
        for (var i = 0; i < v.length; i++) {
            var c = v[i];
            if (quote) {
                if (c === quote) quote = null; else cur += c;
            } else if (c === '"' || c === "'") quote = c;
            else if (c === ',') { out.push(cur); cur = ''; }
            else cur += c;
        }
        out.push(cur);
        return out.map(function (name) {
            name = name.trim().replace(/\s+/g, ' ');
            if (!name) return null;
            // A name with a semicolon, backslash or control character is no
            // installed font, and usvg's style parser ends the declaration
            // at a semicolon even inside quotes, so such a name could set
            // other properties (review, phase 2). A browser would skip it as
            // an unknown family; dropping it has the same effect.
            if (/[;\\\u0000-\u001f\u007f]/.test(name)) return null;
            if (GENERIC_FAMILIES[name.toLowerCase()]) return name.toLowerCase();
            return /^[A-Za-z_-][\w-]*$/.test(name) ? name : '"' + name.replace(/\\/g, '\\\\').replace(/"/g, '\\"') + '"';
        }).filter(Boolean).join(', ');
    }

    StyleStore.prototype.set = function (name, value) {
        name = dashed(String(name)).trim();
        if (value === null || value === undefined || value === '') { this.props.delete(name); return; }
        value = String(value).trim();
        if (name === 'font-family') {
            value = normalizeFontFamily(value);
            if (!value) { this.props.delete(name); return; }
        }
        this.props.set(name, value);
    };
    StyleStore.prototype.get = function (name) {
        var v = this.props.get(dashed(String(name)));
        return v === undefined ? '' : v;
    };
    StyleStore.prototype.text = function () {
        var out = [];
        this.props.forEach(function (v, k) { out.push(k + ': ' + v + ';'); });
        return out.join(' ');
    };
    StyleStore.prototype.parse = function (s) {
        this.props.clear();
        if (!s) return;
        var self = this;
        String(s).split(';').forEach(function (decl) {
            var i = decl.indexOf(':');
            if (i < 0) return;
            var k = decl.slice(0, i).trim();
            var v = decl.slice(i + 1).trim();
            if (k) self.set(k, v);
        });
    };

    var STYLE_METHODS = {
        setProperty: function (store) {
            return function (name, value) { store.set(name, value); };
        },
        getPropertyValue: function (store) {
            return function (name) { return store.get(name); };
        },
        removeProperty: function (store) {
            return function (name) {
                var old = store.get(name);
                store.set(name, null);
                return old;
            };
        },
        getPropertyPriority: function () {
            return function () { return ''; };
        },
        item: function (store) {
            return function (i) { return Array.from(store.props.keys())[i] || ''; };
        }
    };

    function CSSStyleDeclaration() {}

    // A Proxy so that both style.setProperty('font-size', ..) and
    // style.fontSize = .. work, as d3 and plotly.js use both.
    function makeStyle(store) {
        var target = new CSSStyleDeclaration();
        return new Proxy(target, {
            get: function (t, prop) {
                if (typeof prop !== 'string') return t[prop];
                if (STYLE_METHODS[prop]) return STYLE_METHODS[prop](store);
                if (prop === 'cssText') return store.text();
                if (prop === 'length') return store.props.size;
                if (prop === 'constructor') return CSSStyleDeclaration;
                return store.get(prop);
            },
            set: function (t, prop, value) {
                if (typeof prop !== 'string') { t[prop] = value; return true; }
                if (prop === 'cssText') store.parse(value);
                else store.set(prop, value);
                return true;
            },
            has: function (t, prop) {
                return typeof prop === 'string';
            }
        });
    }

    // ------------------------------------------------------------------
    // Nodes
    // ------------------------------------------------------------------

    function Node() {}
    Node.ELEMENT_NODE = 1;
    Node.TEXT_NODE = 3;
    Node.COMMENT_NODE = 8;
    Node.DOCUMENT_NODE = 9;
    Node.DOCUMENT_FRAGMENT_NODE = 11;

    function initNode(node, type, doc) {
        node.nodeType = type;
        node.parentNode = null;
        node.childNodes = [];
        node.ownerDocument = doc;
    }

    Object.defineProperties(Node.prototype, {
        firstChild: { get: function () { return this.childNodes[0] || null; } },
        lastChild: { get: function () { return this.childNodes[this.childNodes.length - 1] || null; } },
        parentElement: {
            get: function () {
                var p = this.parentNode;
                return p && p.nodeType === 1 ? p : null;
            }
        },
        nextSibling: {
            get: function () {
                var p = this.parentNode;
                if (!p) return null;
                var i = p.childNodes.indexOf(this);
                return p.childNodes[i + 1] || null;
            }
        },
        previousSibling: {
            get: function () {
                var p = this.parentNode;
                if (!p) return null;
                var i = p.childNodes.indexOf(this);
                return i > 0 ? p.childNodes[i - 1] : null;
            }
        },
        isConnected: {
            get: function () {
                var n = this;
                while (n.parentNode) n = n.parentNode;
                return n.nodeType === 9;
            }
        },
        textContent: {
            get: function () {
                if (this.nodeType === 3 || this.nodeType === 8) return this.data;
                var out = '';
                for (var i = 0; i < this.childNodes.length; i++) {
                    var c = this.childNodes[i];
                    if (c.nodeType !== 8) out += c.textContent;
                }
                return out;
            },
            set: function (v) {
                if (this.nodeType === 3 || this.nodeType === 8) { this.data = String(v); return; }
                while (this.childNodes.length) this.removeChild(this.childNodes[0]);
                if (v !== null && v !== undefined && v !== '') {
                    this.appendChild(this.ownerDocument.createTextNode(String(v)));
                }
            }
        },
        nodeValue: {
            get: function () { return this.nodeType === 3 || this.nodeType === 8 ? this.data : null; },
            set: function (v) { if (this.nodeType === 3 || this.nodeType === 8) this.data = String(v); }
        }
    });

    function detach(child) {
        var p = child.parentNode;
        if (p) {
            var i = p.childNodes.indexOf(child);
            if (i >= 0) p.childNodes.splice(i, 1);
            child.parentNode = null;
        }
    }

    function adoptList(child) {
        // a fragment inserts its children, not itself
        if (child.nodeType === 11) {
            var kids = child.childNodes.slice();
            kids.forEach(detach);
            return kids;
        }
        detach(child);
        return [child];
    }

    Node.prototype.appendChild = function (child) {
        var list = adoptList(child);
        for (var i = 0; i < list.length; i++) {
            list[i].parentNode = this;
            this.childNodes.push(list[i]);
        }
        return child;
    };

    Node.prototype.insertBefore = function (child, ref) {
        if (ref === child) ref = child.nextSibling;
        if (ref === null || ref === undefined) return this.appendChild(child);
        var list = adoptList(child);
        var i = this.childNodes.indexOf(ref);
        if (i < 0) throw new Error('insertBefore: reference node is not a child');
        for (var k = 0; k < list.length; k++) list[k].parentNode = this;
        Array.prototype.splice.apply(this.childNodes, [i, 0].concat(list));
        return child;
    };

    Node.prototype.removeChild = function (child) {
        var i = this.childNodes.indexOf(child);
        if (i < 0) throw new Error('removeChild: not a child');
        this.childNodes.splice(i, 1);
        child.parentNode = null;
        return child;
    };

    Node.prototype.replaceChild = function (newChild, oldChild) {
        this.insertBefore(newChild, oldChild);
        return this.removeChild(oldChild);
    };

    Node.prototype.remove = function () { detach(this); };

    Node.prototype.hasChildNodes = function () { return this.childNodes.length > 0; };

    Node.prototype.contains = function (other) {
        for (var n = other; n; n = n.parentNode) if (n === this) return true;
        return false;
    };

    Node.prototype.cloneNode = function (deep) {
        var copy;
        if (this.nodeType === 3) return this.ownerDocument.createTextNode(this.data);
        if (this.nodeType === 8) return this.ownerDocument.createComment(this.data);
        if (this.nodeType === 11) copy = this.ownerDocument.createDocumentFragment();
        else {
            copy = this.ownerDocument.createElementNS(this.namespaceURI, this.tagName);
            var self = this;
            this._attrs.forEach(function (v, k) { copy._attrs.set(k, v); });
            this._style.props.forEach(function (v, k) { copy._style.props.set(k, v); });
            // keep bound d3 data the way browsers do not, but plotly reads
            // __data__ only from originals; nothing to copy
            void self;
        }
        if (deep) {
            for (var i = 0; i < this.childNodes.length; i++) copy.appendChild(this.childNodes[i].cloneNode(true));
        }
        return copy;
    };

    Node.prototype.addEventListener = function () {};
    Node.prototype.removeEventListener = function () {};
    Node.prototype.dispatchEvent = function () { return true; };

    // ---- Text / Comment ----

    function Text(doc, data) {
        initNode(this, 3, doc);
        this.data = String(data);
        this.nodeName = '#text';
    }
    Text.prototype = Object.create(Node.prototype);
    Text.prototype.constructor = Text;
    Object.defineProperty(Text.prototype, 'length', { get: function () { return this.data.length; } });

    function Comment(doc, data) {
        initNode(this, 8, doc);
        this.data = String(data);
        this.nodeName = '#comment';
    }
    Comment.prototype = Object.create(Node.prototype);
    Comment.prototype.constructor = Comment;

    function DocumentFragment(doc) {
        initNode(this, 11, doc);
        this.nodeName = '#document-fragment';
    }
    DocumentFragment.prototype = Object.create(Node.prototype);
    DocumentFragment.prototype.constructor = DocumentFragment;

    // ------------------------------------------------------------------
    // Elements
    // ------------------------------------------------------------------

    function qualifiedAttrName(ns, name) {
        if (!ns) return name;
        var local = name.indexOf(':') >= 0 ? name.slice(name.indexOf(':') + 1) : name;
        if (ns === XLINK_NS) return 'xlink:' + local;
        if (ns === XML_NS) return 'xml:' + local;
        if (ns === XMLNS_NS) return local === 'xmlns' ? 'xmlns' : 'xmlns:' + local;
        return name;
    }

    function Element(doc, ns, tag) {
        initNode(this, 1, doc);
        this.namespaceURI = ns;
        // SVG keeps case (e.g. clipPath); HTML tag names are upper-case
        this.tagName = ns === SVG_NS ? tag : String(tag).toUpperCase();
        this.localName = ns === SVG_NS ? tag : String(tag).toLowerCase();
        this.nodeName = this.tagName;
        this._attrs = new Map();
        this._style = new StyleStore();
        this.style = makeStyle(this._style);
        this.__classList = null;
    }
    Element.prototype = Object.create(Node.prototype);
    Element.prototype.constructor = Element;

    Element.prototype.setAttribute = function (name, value) {
        name = String(name);
        if (name === 'style') { this._style.parse(value); return; }
        this._attrs.set(name, String(value));
    };
    Element.prototype.getAttribute = function (name) {
        if (name === 'style') return this._style.props.size ? this._style.text() : null;
        var v = this._attrs.get(name);
        return v === undefined ? null : v;
    };
    Element.prototype.hasAttribute = function (name) {
        if (name === 'style') return this._style.props.size > 0;
        return this._attrs.has(name);
    };
    Element.prototype.removeAttribute = function (name) {
        if (name === 'style') { this._style.props.clear(); return; }
        this._attrs.delete(name);
    };
    Element.prototype.setAttributeNS = function (ns, name, value) {
        this.setAttribute(qualifiedAttrName(ns, name), value);
    };
    Element.prototype.getAttributeNS = function (ns, name) {
        return this.getAttribute(qualifiedAttrName(ns, name));
    };
    Element.prototype.hasAttributeNS = function (ns, name) {
        return this.hasAttribute(qualifiedAttrName(ns, name));
    };
    Element.prototype.removeAttributeNS = function (ns, name) {
        this.removeAttribute(qualifiedAttrName(ns, name));
    };

    Object.defineProperties(Element.prototype, {
        attributes: {
            get: function () {
                var out = [];
                this._attrs.forEach(function (v, k) { out.push({ name: k, value: v, nodeName: k, nodeValue: v }); });
                if (this._style.props.size) out.push({ name: 'style', value: this._style.text() });
                return out;
            }
        },
        id: {
            get: function () { return this.getAttribute('id') || ''; },
            set: function (v) { this.setAttribute('id', v); }
        },
        className: {
            get: function () {
                var v = this.getAttribute('class') || '';
                // SVG elements expose className as an SVGAnimatedString
                return this.namespaceURI === SVG_NS ? { baseVal: v, animVal: v } : v;
            },
            set: function (v) { this.setAttribute('class', v); }
        },
        classList: {
            get: function () {
                if (!this.__classList) this.__classList = new ClassList(this);
                return this.__classList;
            }
        },
        children: {
            get: function () { return this.childNodes.filter(function (c) { return c.nodeType === 1; }); }
        },
        childElementCount: { get: function () { return this.children.length; } },
        firstElementChild: { get: function () { return this.children[0] || null; } },
        lastElementChild: {
            get: function () {
                var c = this.children;
                return c[c.length - 1] || null;
            }
        },
        innerHTML: {
            get: function () { return this.childNodes.map(serialize).join(''); },
            set: function (v) {
                while (this.childNodes.length) this.removeChild(this.childNodes[0]);
                var s = String(v === null || v === undefined ? '' : v);
                if (!s) return;
                parseInto(this, s);
            }
        },
        outerHTML: { get: function () { return serialize(this); } },
        // HTML layout properties: only meaningful for the plot div, whose
        // size the host sets before plotting
        clientWidth: { get: function () { return htmlSize(this, 'width'); } },
        clientHeight: { get: function () { return htmlSize(this, 'height'); } },
        offsetWidth: { get: function () { return htmlSize(this, 'width'); } },
        offsetHeight: { get: function () { return htmlSize(this, 'height'); } },
        // URL parts of an <a>. plotly.js's sanitizeHref only lets a link
        // through when a.protocol is http:, https:, mailto: or relative, so
        // protocol must be parsed the way a browser's URL parser does: tabs
        // and newlines anywhere are removed, leading and trailing controls
        // and spaces are trimmed, and the scheme is lower-cased.
        href: {
            get: function () { var v = this.getAttribute('href'); return v === null ? '' : v; },
            set: function (v) { this.setAttribute('href', v); }
        },
        protocol: {
            get: function () { return urlProtocol(this.getAttribute('href')); }
        },
        // SVG transform list, used by the table trace (baseVal.consolidate)
        transform: {
            get: function () {
                var el = this;
                return {
                    baseVal: {
                        consolidate: function () {
                            // an empty transform list consolidates to null,
                            // which plotly.js's table trace relies on
                            var t = el.getAttribute('transform');
                            if (!t || !String(t).trim()) return null;
                            var m = parseTransform(t);
                            return { matrix: { a: m[0], b: m[1], c: m[2], d: m[3], e: m[4], f: m[5] } };
                        },
                        get numberOfItems() { return el.getAttribute('transform') ? 1 : 0; }
                    }
                };
            }
        }
    });

    function urlProtocol(href) {
        if (href === null || href === undefined) return ':';
        var s = String(href).replace(/[\t\n\r]/g, '').replace(/^[\u0000-\u0020]+|[\u0000-\u0020]+$/g, '');
        var m = /^([a-zA-Z][a-zA-Z0-9+.-]*):/.exec(s);
        // a relative URL against about:blank does not parse; browsers then
        // report ':' as the protocol
        return m ? m[1].toLowerCase() + ':' : ':';
    }

    function htmlSize(el, dim) {
        var v = parseFloat(el._style.get(dim));
        if (!isNaN(v)) return v;
        v = parseFloat(el.getAttribute(dim));
        return isNaN(v) ? 0 : v;
    }

    function ClassList(el) { this._el = el; }
    ClassList.prototype._get = function () {
        var s = this._el.getAttribute('class');
        return s ? s.split(/\s+/).filter(Boolean) : [];
    };
    ClassList.prototype._set = function (list) { this._el.setAttribute('class', list.join(' ')); };
    ClassList.prototype.add = function () {
        var list = this._get();
        for (var i = 0; i < arguments.length; i++) if (list.indexOf(arguments[i]) < 0) list.push(arguments[i]);
        this._set(list);
    };
    ClassList.prototype.remove = function () {
        var rm = Array.prototype.slice.call(arguments);
        this._set(this._get().filter(function (c) { return rm.indexOf(c) < 0; }));
    };
    ClassList.prototype.contains = function (c) { return this._get().indexOf(c) >= 0; };
    ClassList.prototype.toggle = function (c, force) {
        var has = this.contains(c);
        var want = force === undefined ? !has : !!force;
        if (want && !has) this.add(c);
        if (!want && has) this.remove(c);
        return want;
    };
    Object.defineProperty(ClassList.prototype, 'length', { get: function () { return this._get().length; } });

    // ------------------------------------------------------------------
    // Selectors: compound selectors with descendant and child combinators,
    // and selector lists. Enough for d3 and plotly.js.
    // ------------------------------------------------------------------

    var selectorCache = new Map();

    function parseCompound(s) {
        var c = { tag: null, id: null, classes: [], attrs: [], nots: [] };
        var re = /(^[a-zA-Z*][\w-]*)|#([\w-]+)|\.([\w-]+)|\[([^\]=~^$*|]+)(?:([~^$*|]?=)["']?([^"'\]]*)["']?)?\]|:not\(([^)]*)\)|:([\w-]+)/g;
        var m;
        var last = 0;
        while ((m = re.exec(s)) !== null) {
            if (m.index !== last) throw new Error('unsupported selector: ' + s);
            last = re.lastIndex;
            if (m[1]) c.tag = m[1] === '*' ? null : m[1];
            else if (m[2]) c.id = m[2];
            else if (m[3]) c.classes.push(m[3]);
            else if (m[4]) c.attrs.push({ name: m[4].trim(), op: m[5] || null, value: m[6] });
            else if (m[7] !== undefined) c.nots.push(parseCompound(m[7].trim()));
            else if (m[8]) c.pseudo = m[8];
        }
        if (last !== s.length) throw new Error('unsupported selector: ' + s);
        return c;
    }

    function parseSelector(sel) {
        var hit = selectorCache.get(sel);
        if (hit) return hit;
        var groups = String(sel).split(',').map(function (part) {
            // tokens: compound selectors joined by ' ' or '>'
            var tokens = part.trim().replace(/\s*>\s*/g, ' > ').split(/\s+/);
            var steps = [];
            var comb = ' ';
            tokens.forEach(function (t) {
                if (t === '>') { comb = '>'; return; }
                steps.push({ comb: comb, c: parseCompound(t) });
                comb = ' ';
            });
            return steps;
        });
        if (selectorCache.size >= 2000) selectorCache.clear();
        selectorCache.set(sel, groups);
        return groups;
    }

    function matchCompound(el, c) {
        if (el.nodeType !== 1) return false;
        if (c.tag && el.localName !== c.tag && el.tagName !== c.tag && el.localName !== c.tag.toLowerCase()) return false;
        if (c.id && el.getAttribute('id') !== c.id) return false;
        if (c.classes.length) {
            var cls = (el.getAttribute('class') || '').split(/\s+/);
            for (var i = 0; i < c.classes.length; i++) if (cls.indexOf(c.classes[i]) < 0) return false;
        }
        for (var j = 0; j < c.attrs.length; j++) {
            var a = c.attrs[j];
            var v = el.getAttribute(a.name);
            if (v === null) return false;
            if (a.op === '=' && v !== a.value) return false;
            if (a.op === '^=' && v.indexOf(a.value) !== 0) return false;
            if (a.op === '$=' && v.slice(-a.value.length) !== a.value) return false;
            if (a.op === '*=' && v.indexOf(a.value) < 0) return false;
            if (a.op === '~=' && v.split(/\s+/).indexOf(a.value) < 0) return false;
        }
        for (var k = 0; k < c.nots.length; k++) if (matchCompound(el, c.nots[k])) return false;
        if (c.pseudo === 'first-child' && el.parentNode && el.parentNode.children[0] !== el) return false;
        if (c.pseudo === 'last-child' && el.parentNode) {
            var sib = el.parentNode.children;
            if (sib[sib.length - 1] !== el) return false;
        }
        return true;
    }

    // match steps right to left
    function matchSteps(el, steps, idx, scope) {
        var step = steps[idx];
        if (!matchCompound(el, step.c)) return false;
        if (idx === 0) return true;
        var p = el.parentNode;
        if (step.comb === '>') {
            return !!p && p !== scope && p.nodeType === 1 && matchSteps(p, steps, idx - 1, scope);
        }
        for (; p && p !== scope && p.nodeType === 1; p = p.parentNode) {
            if (matchSteps(p, steps, idx - 1, scope)) return true;
        }
        return false;
    }

    function matches(el, sel, scope) {
        var groups = parseSelector(sel);
        for (var i = 0; i < groups.length; i++) {
            if (matchSteps(el, groups[i], groups[i].length - 1, scope)) return true;
        }
        return false;
    }

    function walk(root, fn) {
        var kids = root.childNodes;
        for (var i = 0; i < kids.length; i++) {
            var c = kids[i];
            if (c.nodeType === 1) {
                if (fn(c) === false) return false;
                if (walk(c, fn) === false) return false;
            }
        }
        return true;
    }

    function queryAll(root, sel) {
        var out = [];
        // scope: matches are relative to the whole document as in browsers;
        // ancestors above root may satisfy the left part of the selector
        walk(root, function (el) { if (matches(el, sel, null)) out.push(el); });
        return out;
    }

    function queryOne(root, sel) {
        var found = null;
        walk(root, function (el) {
            if (matches(el, sel, null)) { found = el; return false; }
            return true;
        });
        return found;
    }

    Element.prototype.matches = function (sel) { return matches(this, sel, null); };
    Element.prototype.webkitMatchesSelector = Element.prototype.matches;
    Element.prototype.msMatchesSelector = Element.prototype.matches;
    Element.prototype.closest = function (sel) {
        for (var n = this; n && n.nodeType === 1; n = n.parentNode) if (matches(n, sel, null)) return n;
        return null;
    };
    Element.prototype.querySelectorAll = function (sel) { return queryAll(this, sel); };
    Element.prototype.querySelector = function (sel) { return queryOne(this, sel); };
    Element.prototype.getElementsByTagName = function (tag) {
        var out = [];
        walk(this, function (el) { if (tag === '*' || el.localName === tag || el.tagName === tag) out.push(el); });
        return out;
    };
    Element.prototype.getElementsByClassName = function (cls) { return queryAll(this, '.' + cls.trim().split(/\s+/).join('.')); };
    DocumentFragment.prototype.querySelectorAll = Element.prototype.querySelectorAll;
    DocumentFragment.prototype.querySelector = Element.prototype.querySelector;

    Element.prototype.focus = function () {};
    Element.prototype.blur = function () {};
    Element.prototype.click = function () {};

    // ------------------------------------------------------------------
    // Geometry
    // ------------------------------------------------------------------

    function num(v, dflt) {
        var n = parseFloat(v);
        return isNaN(n) ? dflt : n;
    }

    // [a, b, c, d, e, f] as in SVG matrix(a b c d e f)
    var IDENTITY = [1, 0, 0, 1, 0, 0];

    function mul(m, n) {
        return [
            m[0] * n[0] + m[2] * n[1],
            m[1] * n[0] + m[3] * n[1],
            m[0] * n[2] + m[2] * n[3],
            m[1] * n[2] + m[3] * n[3],
            m[0] * n[4] + m[2] * n[5] + m[4],
            m[1] * n[4] + m[3] * n[5] + m[5]
        ];
    }

    var transformCache = new Map();

    function parseTransform(t) {
        if (!t) return IDENTITY;
        var hit = transformCache.get(t);
        if (hit) return hit;
        var m = IDENTITY;
        var re = /(matrix|translate|scale|rotate|skewX|skewY)\s*\(([^)]*)\)/g;
        var f;
        while ((f = re.exec(t)) !== null) {
            var a = f[2].trim().split(/[\s,]+/).filter(Boolean).map(Number);
            var n;
            switch (f[1]) {
                case 'matrix': n = a.length === 6 ? a : IDENTITY; break;
                case 'translate': n = [1, 0, 0, 1, a[0] || 0, a[1] || 0]; break;
                case 'scale': n = [a[0], 0, 0, a.length > 1 ? a[1] : a[0], 0, 0]; break;
                case 'rotate': {
                    var r = (a[0] || 0) * Math.PI / 180;
                    var cs = Math.cos(r), sn = Math.sin(r);
                    n = [cs, sn, -sn, cs, 0, 0];
                    if (a.length >= 3) n = mul(mul([1, 0, 0, 1, a[1], a[2]], n), [1, 0, 0, 1, -a[1], -a[2]]);
                    break;
                }
                case 'skewX': n = [1, 0, Math.tan((a[0] || 0) * Math.PI / 180), 1, 0, 0]; break;
                case 'skewY': n = [1, Math.tan((a[0] || 0) * Math.PI / 180), 0, 1, 0, 0]; break;
            }
            if (n.some(function (x) { return isNaN(x); })) n = IDENTITY;
            m = mul(m, n);
        }
        if (transformCache.size > 20000) transformCache.clear();
        transformCache.set(t, m);
        return m;
    }

    function ownMatrix(el) {
        var m = parseTransform(el.getAttribute('transform'));
        // a nested <svg> establishes a viewport at its x, y
        if (el.localName === 'svg' && el.parentNode && el.parentNode.nodeType === 1 && el.parentNode.namespaceURI === SVG_NS) {
            m = mul([1, 0, 0, 1, num(el.getAttribute('x'), 0), num(el.getAttribute('y'), 0)], m);
        }
        return m;
    }

    // own transform composed with every ancestor's (root last)
    function screenMatrix(el) {
        var m = ownMatrix(el);
        for (var p = el.parentNode; p && p.nodeType === 1; p = p.parentNode) m = mul(ownMatrix(p), m);
        return m;
    }

    function emptyBox() { return { x1: Infinity, y1: Infinity, x2: -Infinity, y2: -Infinity }; }
    function isEmpty(b) { return !(b.x1 <= b.x2 && b.y1 <= b.y2); }
    function addPoint(b, x, y) {
        if (x < b.x1) b.x1 = x;
        if (x > b.x2) b.x2 = x;
        if (y < b.y1) b.y1 = y;
        if (y > b.y2) b.y2 = y;
    }
    function addBox(b, o, m) {
        if (isEmpty(o)) return;
        if (!m) { addPoint(b, o.x1, o.y1); addPoint(b, o.x2, o.y2); return; }
        var xs = [o.x1, o.x2], ys = [o.y1, o.y2];
        for (var i = 0; i < 2; i++) {
            for (var j = 0; j < 2; j++) {
                addPoint(b, m[0] * xs[i] + m[2] * ys[j] + m[4], m[1] * xs[i] + m[3] * ys[j] + m[5]);
            }
        }
    }

    // ---- path data ----

    var pathCache = new Map();

    // Flatten an SVG path into subpaths of points. Curves are sampled; the
    // result serves bounding boxes and length queries.
    function flattenPath(d) {
        var hit = pathCache.get(d);
        if (hit) return hit;
        var subs = [];
        var cur = null;
        var x = 0, y = 0, sx = 0, sy = 0;
        var lastCtrl = null, lastCmd = '';
        var tokens = String(d || '').match(/[a-df-zA-DF-Z]|[-+]?(?:\d+\.?\d*|\.\d+)(?:[eE][-+]?\d+)?/g) || [];
        var i = 0;
        var cmd = '';
        function next() { return Number(tokens[i++]); }
        // arc flags are single digits and may run together ("A5 5 0 015 5")
        function nextFlag() {
            var t = tokens[i];
            if (t && t.length > 1 && (t[0] === '0' || t[0] === '1')) {
                tokens[i] = t.slice(1);
                return Number(t[0]);
            }
            i++;
            return Number(t);
        }
        function hasNum() { return i < tokens.length && !/[a-df-zA-DF-Z]/.test(tokens[i]); }
        function start(px, py) { cur = [[px, py]]; subs.push(cur); }
        function line(px, py) { if (!cur) start(x, y); cur.push([px, py]); }
        function cubic(x1, y1, x2, y2, x3, y3) {
            var N = 12;
            for (var k = 1; k <= N; k++) {
                var t = k / N, mt = 1 - t;
                line(mt * mt * mt * x + 3 * mt * mt * t * x1 + 3 * mt * t * t * x2 + t * t * t * x3,
                    mt * mt * mt * y + 3 * mt * mt * t * y1 + 3 * mt * t * t * y2 + t * t * t * y3);
            }
        }
        function quad(x1, y1, x2, y2) {
            var N = 10;
            for (var k = 1; k <= N; k++) {
                var t = k / N, mt = 1 - t;
                line(mt * mt * x + 2 * mt * t * x1 + t * t * x2, mt * mt * y + 2 * mt * t * y1 + t * t * y2);
            }
        }
        function arc(rx, ry, phi, large, sweep, x2, y2) {
            // endpoint to centre parameterisation (SVG spec F.6.5)
            if (rx === 0 || ry === 0) { line(x2, y2); return; }
            rx = Math.abs(rx); ry = Math.abs(ry);
            var p = phi * Math.PI / 180, cp = Math.cos(p), sp = Math.sin(p);
            var dx = (x - x2) / 2, dy = (y - y2) / 2;
            var x1p = cp * dx + sp * dy, y1p = -sp * dx + cp * dy;
            var lam = (x1p * x1p) / (rx * rx) + (y1p * y1p) / (ry * ry);
            if (lam > 1) { rx *= Math.sqrt(lam); ry *= Math.sqrt(lam); }
            var num2 = rx * rx * ry * ry - rx * rx * y1p * y1p - ry * ry * x1p * x1p;
            var den = rx * rx * y1p * y1p + ry * ry * x1p * x1p;
            var co = Math.sqrt(Math.max(0, num2 / den)) * (large === sweep ? -1 : 1);
            var cxp = co * rx * y1p / ry, cyp = -co * ry * x1p / rx;
            var cx = cp * cxp - sp * cyp + (x + x2) / 2, cy = sp * cxp + cp * cyp + (y + y2) / 2;
            function ang(ux, uy, vx, vy) {
                var a = Math.atan2(ux * vy - uy * vx, ux * vx + uy * vy);
                return a;
            }
            var t1 = ang(1, 0, (x1p - cxp) / rx, (y1p - cyp) / ry);
            var dt = ang((x1p - cxp) / rx, (y1p - cyp) / ry, (-x1p - cxp) / rx, (-y1p - cyp) / ry);
            if (!sweep && dt > 0) dt -= 2 * Math.PI;
            if (sweep && dt < 0) dt += 2 * Math.PI;
            var N = Math.max(4, Math.ceil(Math.abs(dt) / (Math.PI / 12)));
            for (var k = 1; k <= N; k++) {
                var t = t1 + dt * k / N;
                line(cx + rx * Math.cos(t) * cp - ry * Math.sin(t) * sp, cy + rx * Math.cos(t) * sp + ry * Math.sin(t) * cp);
            }
        }
        while (i < tokens.length) {
            if (!hasNum()) cmd = tokens[i++];
            else if (cmd === 'M') cmd = 'L';
            else if (cmd === 'm') cmd = 'l';
            var rel = cmd === cmd.toLowerCase();
            var C = cmd.toUpperCase();
            var ox = rel ? x : 0, oy = rel ? y : 0;
            var x1, y1, x2, y2, x3, y3;
            switch (C) {
                case 'M': x = ox + next(); y = oy + next(); sx = x; sy = y; start(x, y); lastCtrl = null; break;
                case 'L': x = ox + next(); y = oy + next(); line(x, y); lastCtrl = null; break;
                case 'H': x = ox + next(); line(x, y); lastCtrl = null; break;
                case 'V': y = oy + next(); line(x, y); lastCtrl = null; break;
                case 'C':
                    x1 = ox + next(); y1 = oy + next(); x2 = ox + next(); y2 = oy + next(); x3 = ox + next(); y3 = oy + next();
                    cubic(x1, y1, x2, y2, x3, y3); x = x3; y = y3; lastCtrl = [x2, y2]; break;
                case 'S':
                    x1 = (lastCtrl && /[CS]/i.test(lastCmd)) ? 2 * x - lastCtrl[0] : x;
                    y1 = (lastCtrl && /[CS]/i.test(lastCmd)) ? 2 * y - lastCtrl[1] : y;
                    x2 = ox + next(); y2 = oy + next(); x3 = ox + next(); y3 = oy + next();
                    cubic(x1, y1, x2, y2, x3, y3); x = x3; y = y3; lastCtrl = [x2, y2]; break;
                case 'Q':
                    x1 = ox + next(); y1 = oy + next(); x2 = ox + next(); y2 = oy + next();
                    quad(x1, y1, x2, y2); x = x2; y = y2; lastCtrl = [x1, y1]; break;
                case 'T':
                    x1 = (lastCtrl && /[QT]/i.test(lastCmd)) ? 2 * x - lastCtrl[0] : x;
                    y1 = (lastCtrl && /[QT]/i.test(lastCmd)) ? 2 * y - lastCtrl[1] : y;
                    x2 = ox + next(); y2 = oy + next();
                    quad(x1, y1, x2, y2); x = x2; y = y2; lastCtrl = [x1, y1]; break;
                case 'A': {
                    var rx = next(), ry = next(), ph = next(), la = nextFlag(), sw = nextFlag();
                    x2 = ox + next(); y2 = oy + next();
                    arc(rx, ry, ph, la ? 1 : 0, sw ? 1 : 0, x2, y2); x = x2; y = y2; lastCtrl = null; break;
                }
                case 'Z': line(sx, sy); x = sx; y = sy; cur = null; lastCtrl = null; break;
                default: i = tokens.length; // unknown command: stop
            }
            lastCmd = C;
            if (C === 'Z' && hasNum()) cmd = 'L';
        }
        if (pathCache.size > 20000) pathCache.clear();
        pathCache.set(d, subs);
        return subs;
    }

    function polyPoints(s) {
        var n = String(s || '').trim().split(/[\s,]+/).map(Number);
        var pts = [];
        for (var i = 0; i + 1 < n.length; i += 2) pts.push([n[i], n[i + 1]]);
        return pts;
    }

    function isHidden(el) {
        return el._style.get('display') === 'none' || el.getAttribute('display') === 'none';
    }

    // ---- fonts and text ----

    var FONT_PROPS = ['font-family', 'font-size', 'font-weight', 'font-style', 'text-anchor'];

    function inheritedProp(el, prop) {
        for (var n = el; n && n.nodeType === 1; n = n.parentNode) {
            var v = n._style.get(prop);
            if (v) return v;
            v = n.getAttribute(prop);
            if (v !== null && v !== '') return v;
        }
        return '';
    }
    void FONT_PROPS;

    // Font size in px. A relative size (em, %) is relative to the size of
    // the parent of the element that declares it, not of el, so nested
    // elements that only inherit it do not compound it.
    function fontSizeOf(el) {
        for (var n = el; n && n.nodeType === 1; n = n.parentNode) {
            var v = n._style.get('font-size');
            if (!v) {
                v = n.getAttribute('font-size');
                if (v === null || v === '') continue;
            }
            var px = parseFloat(v);
            if (isNaN(px)) return 16;
            if (/em$/.test(v) || /%$/.test(v)) {
                var base = n.parentNode && n.parentNode.nodeType === 1 ? fontSizeOf(n.parentNode) : 16;
                return /%$/.test(v) ? px / 100 * base : px * base;
            }
            return px;
        }
        return 16;
    }

    function fontOf(el) {
        var px = fontSizeOf(el);
        var weight = inheritedProp(el, 'font-weight') || 'normal';
        return {
            family: inheritedProp(el, 'font-family') || 'sans-serif',
            size: px,
            weight: weight === 'normal' ? 400 : weight === 'bold' ? 700 : (parseInt(weight, 10) || 400),
            style: inheritedProp(el, 'font-style') || 'normal'
        };
    }

    // Text as it is laid out: runs of white space collapse to one space
    // unless white-space keeps them (plotly.js sets white-space:pre).
    function textForMeasure(data, el) {
        return keepsSpaces(el) ? String(data).replace(/[\t\n\r]/g, ' ') : String(data).replace(/\s+/g, ' ');
    }

    // length that may be in em (relative to the font size of el)
    function lengthAttr(v, font) {
        if (v === null || v === undefined || v === '') return null;
        var s = String(v).trim().split(/[\s,]+/)[0];
        var n = parseFloat(s);
        if (isNaN(n)) return null;
        if (/em$/.test(s)) return n * font.size;
        return n;
    }

    // Lay out a <text> element: returns runs with absolute boxes in the
    // element's own user space.
    function layoutText(textEl) {
        var runs = [];
        var chunks = [];
        var pos = { x: 0, y: 0 };
        var chunk = null;

        function newChunk(anchor) {
            chunk = { anchor: anchor, runs: [], x0: pos.x };
            chunks.push(chunk);
        }

        function visit(el, isRoot) {
            var font = fontOf(el);
            var anchor = inheritedProp(el, 'text-anchor') || 'start';
            var ax = lengthAttr(el.getAttribute('x'), font);
            var ay = lengthAttr(el.getAttribute('y'), font);
            var dx = lengthAttr(el.getAttribute('dx'), font);
            var dy = lengthAttr(el.getAttribute('dy'), font);
            if (ax !== null) pos.x = ax;
            if (ay !== null) pos.y = ay;
            if (isRoot || ax !== null || !chunk) newChunk(anchor);
            if (dx !== null) pos.x += dx;
            if (dy !== null) pos.y += dy;
            var shift = baselineShift(el, font);
            for (var i = 0; i < el.childNodes.length; i++) {
                var c = el.childNodes[i];
                if (c.nodeType === 3) {
                    if (!c.data) continue;
                    var m = measure(textForMeasure(c.data, el), font);
                    var run = { x: pos.x, y: pos.y + shift, w: m.width, a: m.ascent, d: m.descent };
                    chunk.runs.push(run);
                    runs.push(run);
                    pos.x += m.width;
                } else if (c.nodeType === 1 && !isHidden(c) && (c.localName === 'tspan' || c.localName === 'a' || c.localName === 'textPath')) {
                    visit(c, false);
                }
            }
        }

        visit(textEl, true);
        chunks.forEach(function (ch) {
            if (!ch.runs.length) return;
            var end = ch.runs[ch.runs.length - 1];
            var w = end.x + end.w - ch.runs[0].x;
            var off = ch.anchor === 'middle' ? -w / 2 : ch.anchor === 'end' ? -w : 0;
            if (off) ch.runs.forEach(function (r) { r.x += off; });
        });
        return runs;
    }

    function baselineShift(el, font) {
        var b = el.getAttribute('baseline-shift') || el._style.get('baseline-shift');
        if (!b) return 0;
        if (b === 'super') return -font.size * 0.33;
        if (b === 'sub') return font.size * 0.2;
        var n = parseFloat(b);
        return isNaN(n) ? 0 : -n;
    }

    function textBox(el) {
        var b = emptyBox();
        var runs = layoutText(el);
        runs.forEach(function (r) {
            addPoint(b, r.x, r.y - r.a);
            addPoint(b, r.x + r.w, r.y + r.d);
        });
        return b;
    }

    // Bounding box of el in its own user space (no own transform),
    // children's transforms applied.
    function localBox(el) {
        var b = emptyBox();
        if (el.nodeType !== 1 || isHidden(el)) return b;
        var tag = el.localName;
        switch (tag) {
            case 'path': {
                var subs = flattenPath(el.getAttribute('d'));
                subs.forEach(function (s) { s.forEach(function (p) { addPoint(b, p[0], p[1]); }); });
                return b;
            }
            case 'rect': case 'image': case 'foreignObject': {
                var x = num(el.getAttribute('x'), 0), y = num(el.getAttribute('y'), 0);
                var w = num(el.getAttribute('width'), 0), h = num(el.getAttribute('height'), 0);
                addPoint(b, x, y); addPoint(b, x + w, y + h);
                return b;
            }
            case 'circle': {
                var cx = num(el.getAttribute('cx'), 0), cy = num(el.getAttribute('cy'), 0), r = num(el.getAttribute('r'), 0);
                addPoint(b, cx - r, cy - r); addPoint(b, cx + r, cy + r);
                return b;
            }
            case 'ellipse': {
                var ex = num(el.getAttribute('cx'), 0), ey = num(el.getAttribute('cy'), 0);
                var rx = num(el.getAttribute('rx'), 0), ry = num(el.getAttribute('ry'), 0);
                addPoint(b, ex - rx, ey - ry); addPoint(b, ex + rx, ey + ry);
                return b;
            }
            case 'line':
                addPoint(b, num(el.getAttribute('x1'), 0), num(el.getAttribute('y1'), 0));
                addPoint(b, num(el.getAttribute('x2'), 0), num(el.getAttribute('y2'), 0));
                return b;
            case 'polygon': case 'polyline':
                polyPoints(el.getAttribute('points')).forEach(function (p) { addPoint(b, p[0], p[1]); });
                return b;
            case 'text':
                return textBox(el);
            case 'tspan':
                return textBox(closestText(el) || el);
            case 'svg':
                if (el.parentNode && el.parentNode.nodeType === 1 && el.parentNode.namespaceURI === SVG_NS) {
                    // nested viewport: children only (its own x, y is in ownMatrix)
                    break;
                }
                break;
            case 'defs': case 'clipPath': case 'mask': case 'pattern': case 'linearGradient':
            case 'radialGradient': case 'style': case 'title': case 'desc': case 'metadata': case 'symbol':
            case 'marker': case 'filter':
                return b;
        }
        // containers: g, svg, a, switch, unknown
        for (var i = 0; i < el.childNodes.length; i++) {
            var c = el.childNodes[i];
            if (c.nodeType !== 1 || c.namespaceURI !== SVG_NS) continue;
            addBox(b, localBox(c), ownMatrix(c));
        }
        return b;
    }

    function closestText(el) {
        for (var n = el; n && n.nodeType === 1; n = n.parentNode) if (n.localName === 'text') return n;
        return null;
    }

    function toRect(b) {
        if (isEmpty(b)) return { x: 0, y: 0, width: 0, height: 0, left: 0, top: 0, right: 0, bottom: 0 };
        return { x: b.x1, y: b.y1, width: b.x2 - b.x1, height: b.y2 - b.y1, left: b.x1, top: b.y1, right: b.x2, bottom: b.y2 };
    }

    Element.prototype.getBBox = function () {
        var r = toRect(localBox(this));
        return { x: r.x, y: r.y, width: r.width, height: r.height };
    };

    Element.prototype.getBoundingClientRect = function () {
        if (this.namespaceURI !== SVG_NS) {
            var w = htmlSize(this, 'width'), h = htmlSize(this, 'height');
            return { x: 0, y: 0, width: w, height: h, left: 0, top: 0, right: w, bottom: h };
        }
        if (this.localName === 'svg' && !(this.parentNode && this.parentNode.namespaceURI === SVG_NS)) {
            // outermost svg: its viewport
            var sw = num(this.getAttribute('width'), htmlSize(this, 'width'));
            var sh = num(this.getAttribute('height'), htmlSize(this, 'height'));
            return { x: 0, y: 0, width: sw, height: sh, left: 0, top: 0, right: sw, bottom: sh };
        }
        var parentM = IDENTITY;
        for (var p = this.parentNode; p && p.nodeType === 1; p = p.parentNode) parentM = mul(ownMatrix(p), parentM);
        var b = emptyBox();
        addBox(b, localBox(this), mul(parentM, ownMatrix(this)));
        return toRect(b);
    };

    Element.prototype.getClientRects = function () { return [this.getBoundingClientRect()]; };

    Element.prototype.getComputedTextLength = function () {
        if (this.localName === 'tspan') {
            // only this tspan's own text
            var w = 0;
            var font = fontOf(this);
            for (var i = 0; i < this.childNodes.length; i++) {
                var c = this.childNodes[i];
                if (c.nodeType === 3) w += measure(textForMeasure(c.data, this), font).width;
                else if (c.nodeType === 1) w += c.getComputedTextLength();
            }
            return w;
        }
        var runs = layoutText(closestText(this) || this);
        return runs.reduce(function (s, r) { return s + r.w; }, 0);
    };

    Element.prototype.getNumberOfChars = function () { return this.textContent.length; };

    function pathLength(subs) {
        var L = 0;
        subs.forEach(function (s) {
            for (var i = 1; i < s.length; i++) L += Math.hypot(s[i][0] - s[i - 1][0], s[i][1] - s[i - 1][1]);
        });
        return L;
    }

    Element.prototype.getTotalLength = function () {
        return pathLength(flattenPath(this.getAttribute('d')));
    };

    Element.prototype.getPointAtLength = function (len) {
        var subs = flattenPath(this.getAttribute('d'));
        var acc = 0;
        var last = { x: 0, y: 0 };
        for (var k = 0; k < subs.length; k++) {
            var s = subs[k];
            if (s.length) last = { x: s[0][0], y: s[0][1] };
            if (len <= 0 && s.length) return last;
            for (var i = 1; i < s.length; i++) {
                var seg = Math.hypot(s[i][0] - s[i - 1][0], s[i][1] - s[i - 1][1]);
                if (acc + seg >= len && seg > 0) {
                    var t = (len - acc) / seg;
                    return { x: s[i - 1][0] + (s[i][0] - s[i - 1][0]) * t, y: s[i - 1][1] + (s[i][1] - s[i - 1][1]) * t };
                }
                acc += seg;
                last = { x: s[i][0], y: s[i][1] };
            }
        }
        return last;
    };

    function matrixObject(m) {
        return {
            a: m[0], b: m[1], c: m[2], d: m[3], e: m[4], f: m[5],
            inverse: function () {
                var det = m[0] * m[3] - m[1] * m[2] || 1;
                return matrixObject([m[3] / det, -m[1] / det, -m[2] / det, m[0] / det,
                    (m[2] * m[5] - m[3] * m[4]) / det, (m[1] * m[4] - m[0] * m[5]) / det]);
            },
            multiply: function (o) { return matrixObject(mul(m, [o.a, o.b, o.c, o.d, o.e, o.f])); }
        };
    }
    Element.prototype.getCTM = function () { return matrixObject(screenMatrix(this)); };
    Element.prototype.getScreenCTM = Element.prototype.getCTM;
    Element.prototype.createSVGPoint = function () {
        return {
            x: 0, y: 0,
            matrixTransform: function (mo) {
                return { x: mo.a * this.x + mo.c * this.y + mo.e, y: mo.b * this.x + mo.d * this.y + mo.f };
            }
        };
    };
    Element.prototype.createSVGMatrix = function () { return matrixObject(IDENTITY); };

    // ------------------------------------------------------------------
    // Serialisation and a small markup parser
    // ------------------------------------------------------------------

    // Characters XML 1.0 does not allow (C0 controls other than tab, LF and
    // CR, U+FFFE/U+FFFF and unpaired surrogates). A browser's serializer
    // writes them anyway; the resulting SVG is then rejected by XML parsers,
    // usvg included, so they are dropped here.
    var MAYBE_INVALID_XML = /[\u0000-\u0008\u000B\u000C\u000E-\u001F\uD800-\uDFFF\uFFFE\uFFFF]/;
    function xmlSafe(s) {
        s = String(s);
        if (!MAYBE_INVALID_XML.test(s)) return s;
        var out = '';
        for (var i = 0; i < s.length; i++) {
            var c = s.charCodeAt(i);
            if (c >= 0xD800 && c <= 0xDBFF) {
                var d = s.charCodeAt(i + 1);
                if (d >= 0xDC00 && d <= 0xDFFF) { out += s[i] + s[i + 1]; i++; }
                continue;
            }
            if (c >= 0xDC00 && c <= 0xDFFF) continue;
            if ((c < 0x20 && c !== 0x09 && c !== 0x0A && c !== 0x0D) || c === 0xFFFE || c === 0xFFFF) continue;
            out += s[i];
        }
        return out;
    }
    function escText(s) { return xmlSafe(s).replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;'); }
    function escAttr(s) { return xmlSafe(s).replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/"/g, '&quot;'); }

    // style="" text for serialisation. usvg reads the text-decoration
    // shorthand but not text-decoration-line, which plotly.js >= 3 writes
    // for font.lineposition, so the shorthand is added when missing.
    function styleText(store) {
        var t = store.text();
        var line = store.get('text-decoration-line');
        if (line && !store.get('text-decoration')) t += ' text-decoration: ' + line + ';';
        return t;
    }

    function whiteSpaceOf(el) {
        for (var n = el; n && n.nodeType === 1; n = n.parentNode) {
            var v = n._style.get('white-space');
            if (v) return v;
            var x = n.getAttribute('xml:space');
            if (x === 'preserve') return 'pre';
            if (x === 'default') return 'normal';
        }
        return 'normal';
    }
    function keepsSpaces(el) { return /^(pre|pre-wrap|break-spaces)$/.test(whiteSpaceOf(el)); }

    var VOID_HTML = { br: 1, img: 1, input: 1, meta: 1, link: 1, hr: 1 };

    function serialize(node, isRoot) {
        if (node.nodeType === 3) return escText(node.data);
        if (node.nodeType === 8) return '<!--' + node.data + '-->';
        if (node.nodeType === 11) return node.childNodes.map(function (c) { return serialize(c); }).join('');
        if (node.nodeType !== 1) return '';
        var tag = node.namespaceURI === SVG_NS ? node.tagName : node.localName;
        var out = '<' + tag;
        var hasXmlns = node._attrs.has('xmlns');
        if (isRoot && !hasXmlns && node.namespaceURI) out += ' xmlns="' + node.namespaceURI + '"';
        node._attrs.forEach(function (v, k) { out += ' ' + k + '="' + escAttr(v) + '"'; });
        // plotly.js keeps spaces in labels with style white-space:pre, which
        // SVG renderers outside a browser ignore; xml:space says the same
        // thing in a form they read
        if (node.namespaceURI === SVG_NS && node.localName === 'text' && !node._attrs.has('xml:space') && keepsSpaces(node)) {
            out += ' xml:space="preserve"';
        }
        if (node._style.props.size) out += ' style="' + escAttr(styleText(node._style)) + '"';
        if (!node.childNodes.length) {
            if (node.namespaceURI === SVG_NS || (node.namespaceURI !== XHTML_NS && node.namespaceURI)) return out + '/>';
            if (VOID_HTML[node.localName]) return out + '>';
        }
        out += '>';
        for (var i = 0; i < node.childNodes.length; i++) out += serialize(node.childNodes[i]);
        return out + '</' + tag + '>';
    }

    var ENTITIES = {
        amp: '&', lt: '<', gt: '>', quot: '"', apos: "'", nbsp: ' ', times: '×', divide: '÷',
        mdash: '—', ndash: '–', hellip: '…', deg: '°', plusmn: '±', micro: 'µ',
        copy: '©', reg: '®', trade: '™', laquo: '«', raquo: '»', middot: '·',
        larr: '←', rarr: '→', uarr: '↑', darr: '↓', harr: '↔', le: '≤', ge: '≥',
        ne: '≠', minus: '−', infin: '∞', sum: '∑', prod: '∏', radic: '√',
        alpha: 'α', beta: 'β', gamma: 'γ', delta: 'δ', epsilon: 'ε', zeta: 'ζ',
        eta: 'η', theta: 'θ', iota: 'ι', kappa: 'κ', lambda: 'λ', mu: 'μ',
        nu: 'ν', xi: 'ξ', omicron: 'ο', pi: 'π', rho: 'ρ', sigma: 'σ',
        tau: 'τ', upsilon: 'υ', phi: 'φ', chi: 'χ', psi: 'ψ', omega: 'ω',
        Alpha: 'Α', Beta: 'Β', Gamma: 'Γ', Delta: 'Δ', Theta: 'Θ', Lambda: 'Λ',
        Pi: 'Π', Sigma: 'Σ', Phi: 'Φ', Psi: 'Ψ', Omega: 'Ω', euro: '€',
        pound: '£', yen: '¥', cent: '¢', sect: '§', para: '¶', bull: '•',
        prime: '′', Prime: '″', sup2: '²', sup3: '³', frac12: '½', frac14: '¼',
        frac34: '¾', ensp: ' ', emsp: ' ', thinsp: ' ', zwj: '‍', zwnj: '‌'
    };

    function decodeEntities(s) {
        return String(s).replace(/&(#x[0-9a-fA-F]+|#\d+|[a-zA-Z][a-zA-Z0-9]*);/g, function (m, e) {
            if (e[0] === '#') {
                var code = e[1] === 'x' || e[1] === 'X' ? parseInt(e.slice(2), 16) : parseInt(e.slice(1), 10);
                return isNaN(code) ? m : String.fromCodePoint(code);
            }
            return Object.prototype.hasOwnProperty.call(ENTITIES, e) ? ENTITIES[e] : m;
        });
    }

    // Minimal markup parser for innerHTML / DOMParser: elements, attributes,
    // text, comments. Namespace follows the parent unless <svg> starts one.
    function parseInto(parent, src) {
        var doc = parent.ownerDocument || parent;
        var stack = [parent];
        var re = /<!--([\s\S]*?)-->|<\/([\w:-]+)\s*>|<([\w:-]+)((?:\s+[\w:.-]+(?:\s*=\s*(?:"[^"]*"|'[^']*'|[^\s>]+))?)*)\s*(\/?)>|([^<]+)|(<)/g;
        var m;
        while ((m = re.exec(src)) !== null) {
            var top = stack[stack.length - 1];
            if (m[1] !== undefined) top.appendChild(doc.createComment(m[1]));
            else if (m[2]) {
                for (var k = stack.length - 1; k > 0; k--) {
                    if ((stack[k].localName || '').toLowerCase() === m[2].toLowerCase()) { stack.length = k; break; }
                }
            } else if (m[3]) {
                var ns = m[3] === 'svg' ? SVG_NS : (top.namespaceURI || XHTML_NS);
                var el = doc.createElementNS(ns, m[3]);
                var attrRe = /([\w:.-]+)(?:\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s>]+)))?/g;
                var a;
                while ((a = attrRe.exec(m[4] || '')) !== null) {
                    var v = a[2] !== undefined ? a[2] : a[3] !== undefined ? a[3] : a[4] !== undefined ? a[4] : '';
                    el.setAttribute(a[1], decodeEntities(v));
                }
                top.appendChild(el);
                if (!m[5] && !(ns === XHTML_NS && VOID_HTML[m[3].toLowerCase()])) stack.push(el);
            } else if (m[6] !== undefined) top.appendChild(doc.createTextNode(decodeEntities(m[6])));
            else if (m[7]) top.appendChild(doc.createTextNode('<'));
        }
    }

    // ------------------------------------------------------------------
    // Document and window
    // ------------------------------------------------------------------

    function Document() {
        initNode(this, 9, this);
        this.nodeName = '#document';
        this.documentElement = this.createElementNS(XHTML_NS, 'html');
        this.head = this.createElementNS(XHTML_NS, 'head');
        this.body = this.createElementNS(XHTML_NS, 'body');
        this.documentElement.appendChild(this.head);
        this.documentElement.appendChild(this.body);
        this.childNodes.push(this.documentElement);
        this.documentElement.parentNode = this;
        this.readyState = 'complete';
        this.defaultView = g;
    }
    Document.prototype = Object.create(Node.prototype);
    Document.prototype.constructor = Document;
    Document.prototype.createElement = function (tag) { return new Element(this, XHTML_NS, String(tag)); };
    Document.prototype.createElementNS = function (ns, tag) {
        var name = String(tag);
        if (name.indexOf(':') >= 0) name = name.slice(name.indexOf(':') + 1);
        return new Element(this, ns || XHTML_NS, name);
    };
    Document.prototype.createTextNode = function (s) { return new Text(this, s); };
    Document.prototype.createComment = function (s) { return new Comment(this, s); };
    Document.prototype.createDocumentFragment = function () { return new DocumentFragment(this); };
    Document.prototype.getElementById = function (id) {
        id = String(id);
        var stack = [this];
        while (stack.length) {
            var n = stack.pop();
            if (n.nodeType === 1 && n._attrs.get('id') === id) return n;
            for (var i = n.childNodes.length - 1; i >= 0; i--) {
                if (n.childNodes[i].nodeType === 1 || n.childNodes[i].nodeType === 11) stack.push(n.childNodes[i]);
            }
        }
        return null;
    };
    Document.prototype.querySelector = function (s) { return queryOne(this, s); };
    Document.prototype.querySelectorAll = function (s) { return queryAll(this, s); };
    Document.prototype.getElementsByTagName = Element.prototype.getElementsByTagName;
    Document.prototype.getElementsByClassName = Element.prototype.getElementsByClassName;
    Document.prototype.createEvent = function () {
        return { initEvent: function () {}, initMouseEvent: function () {}, initCustomEvent: function () {} };
    };
    Document.prototype.hasFocus = function () { return false; };
    Object.defineProperty(Document.prototype, 'activeElement', { get: function () { return this.body; } });

    var document = new Document();

    // ---- timers: a virtual clock drained by the host ----

    var timerQueue = [];
    var timerSeq = 0;
    var clockMs = 0;

    function addTimer(fn, ms, args, repeat) {
        var id = ++timerSeq;
        if (typeof fn !== 'function') return id;
        var delay = Math.max(0, +ms || 0);
        timerQueue.push({ id: id, at: clockMs + delay, seq: id, fn: fn, args: args, every: repeat ? Math.max(1, delay) : 0 });
        return id;
    }
    function clearTimer(id) {
        for (var i = 0; i < timerQueue.length; i++) {
            if (timerQueue[i].id === id) { timerQueue.splice(i, 1); return; }
        }
    }

    // Runs due timers in time order. Returns how many ran.
    g.__plotkiln_runTimers = function (limit) {
        var ran = 0;
        limit = limit || 10000;
        while (timerQueue.length && ran < limit) {
            timerQueue.sort(function (a, b) { return a.at - b.at || a.seq - b.seq; });
            var t = timerQueue.shift();
            clockMs = Math.max(clockMs, t.at);
            ran++;
            if (t.every) {
                // an interval keeps its id; clearInterval inside fn removes it
                t.at = clockMs + t.every;
                t.seq = ++timerSeq;
                timerQueue.push(t);
            }
            t.fn.apply(g, t.args || []);
        }
        return ran;
    };
    g.__plotkiln_pendingTimers = function () { return timerQueue.length; };
    g.__plotkiln_resetTimers = function () { timerQueue.length = 0; clockMs = 0; };

    g.setTimeout = function (fn, ms) { return addTimer(fn, ms, Array.prototype.slice.call(arguments, 2)); };
    g.clearTimeout = clearTimer;
    g.setInterval = function (fn, ms) { return addTimer(fn, ms, Array.prototype.slice.call(arguments, 2), true); };
    g.clearInterval = clearTimer;
    g.requestAnimationFrame = function (fn) { return addTimer(function () { fn(clockMs); }, 16); };
    g.cancelAnimationFrame = clearTimer;
    g.setImmediate = function (fn) { return addTimer(fn, 0, Array.prototype.slice.call(arguments, 1)); };

    // ---- console: kept in a bounded buffer the host can read ----

    var logs = [];
    function logger(level) {
        return function () {
            if (logs.length >= 200) logs.shift();
            logs.push(level + ': ' + Array.prototype.map.call(arguments, String).join(' '));
        };
    }
    if (!g.console) {
        g.console = {
            log: logger('log'), info: logger('info'), warn: logger('warn'), error: logger('error'),
            debug: logger('debug'), trace: logger('trace'), time: function () {}, timeEnd: function () {}
        };
    }
    g.__plotkiln_takeLogs = function () { var out = logs; logs = []; return out; };

    // ---- window ----

    g.window = g;
    g.self = g;
    g.document = document;
    g.Node = Node;
    g.Element = Element;
    g.HTMLElement = Element;
    g.SVGElement = Element;
    g.Text = Text;
    g.Document = Document;
    g.DocumentFragment = DocumentFragment;
    g.CSSStyleDeclaration = CSSStyleDeclaration;
    g.navigator = { userAgent: 'plotkiln (QuickJS)', platform: 'headless', language: 'en-US', languages: ['en-US'] };
    g.location = { href: 'about:blank', protocol: 'about:', host: '', hostname: '', pathname: 'blank', search: '', hash: '' };
    g.devicePixelRatio = 1;
    g.innerWidth = 1920;
    g.innerHeight = 1080;
    g.screen = { width: 1920, height: 1080 };
    g.performance = g.performance || { now: function () { return clockMs; } };
    g.getComputedStyle = function (el) {
        var store = el && el._style ? el._style : new StyleStore();
        return {
            getPropertyValue: function (name) {
                var v = store.get(name);
                if (v) return v;
                if (name === 'display') return 'block';
                if (name === 'transform') return 'none';
                if (name === 'visibility') return 'visible';
                return '';
            },
            get display() { return store.get('display') || 'block'; },
            get cursor() { return store.get('cursor') || 'auto'; },
            get transform() { return store.get('transform') || 'none'; },
            get imageRendering() { return store.get('image-rendering') || 'auto'; }
        };
    };
    g.matchMedia = function () { return { matches: false, addListener: function () {}, removeListener: function () {} }; };
    g.addEventListener = function () {};
    g.removeEventListener = function () {};
    g.dispatchEvent = function () { return true; };
    g.getSelection = function () { return { removeAllRanges: function () {}, addRange: function () {} }; };
    g.scrollTo = function () {};
    g.open = function () { return null; };
    g.alert = function () {};
    g.Event = function Event(type) { this.type = type; };
    g.CustomEvent = g.Event;
    g.MouseEvent = g.Event;
    g.Image = function Image() { this.width = 0; this.height = 0; this.onload = null; this.src = ''; };

    g.XMLSerializer = function XMLSerializer() {};
    g.XMLSerializer.prototype.serializeToString = function (node) { return serialize(node, true); };

    g.DOMParser = function DOMParser() {};
    g.DOMParser.prototype.parseFromString = function (str, mime) {
        var d = new Document();
        var host = /svg/.test(mime || '') ? d.createElementNS(SVG_NS, 'g') : d.body;
        parseInto(host, str);
        if (host !== d.body) {
            var root = host.firstElementChild;
            if (root) {
                d.documentElement = root;
                root.parentNode = d;
                d.childNodes = [root];
            }
        }
        return d;
    };

    if (!g.btoa) {
        var B64 = 'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/';
        g.btoa = function (s) {
            s = String(s);
            var out = '';
            for (var i = 0; i < s.length; i += 3) {
                var a = s.charCodeAt(i), b = s.charCodeAt(i + 1), c = s.charCodeAt(i + 2);
                var n = (a << 16) | ((b || 0) << 8) | (c || 0);
                out += B64[(n >> 18) & 63] + B64[(n >> 12) & 63] + (isNaN(b) ? '=' : B64[(n >> 6) & 63]) + (isNaN(c) ? '=' : B64[n & 63]);
            }
            return out;
        };
    }

    g.__plotkiln_dom = {
        serialize: serialize,
        decodeEntities: decodeEntities,
        measure: measure,
        flattenPath: flattenPath,
        parseTransform: parseTransform,
        layoutText: layoutText,
        SVG_NS: SVG_NS,
        // per-render state that should not outlive one figure; the measure,
        // path and transform caches are kept across figures on purpose
        resetPerRender: function () {
            selectorCache.clear();
        },
        resetCaches: function () {
            measureCache.clear();
            pathCache.clear();
            transformCache.clear();
            selectorCache.clear();
        }
    };
})(globalThis);
