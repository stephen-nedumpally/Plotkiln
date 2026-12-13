/*
 * Array.prototype.sort with the same algorithm as V8 (Chrome, Node).
 *
 * Why: plotly.js's image baselines are made in Chrome. Where plotly.js sorts
 * with a comparator that is not a consistent total order (sankey's circular
 * link layout does), the result depends on the order in which the sort
 * compares elements, so QuickJS's own sort lays some figures out differently
 * (sankey_circular_large). Using V8's algorithm makes the same comparisons
 * in the same order and so gives the same result.
 *
 * This is an independent implementation of the algorithm that V8 documents
 * in third_party/v8/builtins/array-sort.tq, which is TimSort as described
 * in CPython's Objects/listsort.txt: runs found by CountAndMakeRun, short
 * runs extended by binary insertion sort to minrun, the run-stack
 * invariants of MergeCollapse, and galloping merges with min_gallop = 7.
 *
 * Like V8, it copies the elements to a work array, leaves holes out, moves
 * undefined to the end without calling the comparator on it, sorts, and
 * writes the result back. Only Array.prototype.sort is replaced; typed
 * arrays keep the engine's sort (their sort has no comparator-order
 * dependence for numbers, and plotly.js passes none that differ).
 */
(function (g) {
    'use strict';

    var MIN_GALLOP = 7;

    function defaultCompare(x, y) {
        // both numbers that are small integers compare as numbers in V8's
        // fast path; the result is the same as comparing their strings only
        // in sign, so compare strings as the spec says
        var a = String(x), b = String(y);
        return a < b ? -1 : a > b ? 1 : 0;
    }

    function sortWork(a, cmp) {
        var n = a.length;
        if (n < 2) return;

        function compare(x, y) {
            var v = +cmp(x, y);
            return v !== v ? 0 : v; // NaN counts as equal
        }

        // ---- run stack ----
        var runBase = [], runLen = [];
        var minGallop = MIN_GALLOP;

        function minRunLength(len) {
            var r = 0;
            while (len >= 64) { r |= len & 1; len >>= 1; }
            return len + r;
        }

        function reverse(from, to) {
            to--;
            while (from < to) { var t = a[from]; a[from] = a[to]; a[to] = t; from++; to--; }
        }

        function countAndMakeRun(lowArg, high) {
            var low = lowArg + 1;
            if (low === high) return 1;
            var runLength = 2;
            var elementLow = a[low];
            var order = compare(elementLow, a[low - 1]);
            var descending = order < 0;
            var previous = elementLow;
            for (var idx = low + 1; idx < high; idx++) {
                var current = a[idx];
                order = compare(current, previous);
                if (descending) { if (order >= 0) break; } else if (order < 0) break;
                previous = current;
                runLength++;
            }
            if (descending) reverse(lowArg, lowArg + runLength);
            return runLength;
        }

        function binaryInsertionSort(low, startArg, high) {
            var start = low === startArg ? startArg + 1 : startArg;
            for (; start < high; start++) {
                var left = low, right = start;
                var pivot = a[start];
                while (left < right) {
                    var mid = left + ((right - left) >> 1);
                    if (compare(pivot, a[mid]) < 0) right = mid; else left = mid + 1;
                }
                for (var p = start; p > left; p--) a[p] = a[p - 1];
                a[left] = pivot;
            }
        }

        // copy that is safe when source and destination overlap
        function copy(src, srcPos, dst, dstPos, len) {
            var i;
            if (src === dst && srcPos < dstPos) {
                for (i = len - 1; i >= 0; i--) dst[dstPos + i] = src[srcPos + i];
            } else {
                for (i = 0; i < len; i++) dst[dstPos + i] = src[srcPos + i];
            }
        }

        // leftmost position in arr[base, base+length) where key belongs
        function gallopLeft(arr, key, base, length, hint) {
            var lastOfs = 0, offset = 1, maxOfs, order, tmp;
            order = compare(arr[base + hint], key);
            if (order < 0) {
                maxOfs = length - hint;
                while (offset < maxOfs) {
                    order = compare(arr[base + hint + offset], key);
                    if (order >= 0) break;
                    lastOfs = offset;
                    offset = (offset << 1) + 1;
                    if (offset <= 0) offset = maxOfs;
                }
                if (offset > maxOfs) offset = maxOfs;
                lastOfs += hint;
                offset += hint;
            } else {
                maxOfs = hint + 1;
                while (offset < maxOfs) {
                    order = compare(arr[base + hint - offset], key);
                    if (order < 0) break;
                    lastOfs = offset;
                    offset = (offset << 1) + 1;
                    if (offset <= 0) offset = maxOfs;
                }
                if (offset > maxOfs) offset = maxOfs;
                tmp = lastOfs;
                lastOfs = hint - offset;
                offset = hint - tmp;
            }
            lastOfs++;
            while (lastOfs < offset) {
                var m = lastOfs + ((offset - lastOfs) >> 1);
                if (compare(arr[base + m], key) < 0) lastOfs = m + 1; else offset = m;
            }
            return offset;
        }

        // rightmost position in arr[base, base+length) where key belongs
        function gallopRight(arr, key, base, length, hint) {
            var lastOfs = 0, offset = 1, maxOfs, order, tmp;
            order = compare(key, arr[base + hint]);
            if (order < 0) {
                maxOfs = hint + 1;
                while (offset < maxOfs) {
                    order = compare(key, arr[base + hint - offset]);
                    if (order >= 0) break;
                    lastOfs = offset;
                    offset = (offset << 1) + 1;
                    if (offset <= 0) offset = maxOfs;
                }
                if (offset > maxOfs) offset = maxOfs;
                tmp = lastOfs;
                lastOfs = hint - offset;
                offset = hint - tmp;
            } else {
                maxOfs = length - hint;
                while (offset < maxOfs) {
                    order = compare(key, arr[base + hint + offset]);
                    if (order < 0) break;
                    lastOfs = offset;
                    offset = (offset << 1) + 1;
                    if (offset <= 0) offset = maxOfs;
                }
                if (offset > maxOfs) offset = maxOfs;
                lastOfs += hint;
                offset += hint;
            }
            lastOfs++;
            while (lastOfs < offset) {
                var m = lastOfs + ((offset - lastOfs) >> 1);
                if (compare(key, arr[base + m]) < 0) offset = m; else lastOfs = m + 1;
            }
            return offset;
        }

        function mergeLow(baseA, lengthA, baseB, lengthB) {
            var temp = a.slice(baseA, baseA + lengthA);
            var dest = baseA, cursorTemp = 0, cursorB = baseB;
            var winsA, winsB, first;
            a[dest++] = a[cursorB++];
            if (--lengthB === 0) { copy(temp, cursorTemp, a, dest, lengthA); return; }
            if (lengthA === 1) { copy(a, cursorB, a, dest, lengthB); a[dest + lengthB] = temp[cursorTemp]; return; }
            for (;;) {
                winsA = 0; winsB = 0;
                for (;;) {
                    if (compare(a[cursorB], temp[cursorTemp]) < 0) {
                        a[dest++] = a[cursorB++];
                        winsB++; lengthB--; winsA = 0;
                        if (lengthB === 0) { copy(temp, cursorTemp, a, dest, lengthA); return; }
                        if (winsB >= minGallop) break;
                    } else {
                        a[dest++] = temp[cursorTemp++];
                        winsA++; lengthA--; winsB = 0;
                        if (lengthA === 1) { copy(a, cursorB, a, dest, lengthB); a[dest + lengthB] = temp[cursorTemp]; return; }
                        if (winsA >= minGallop) break;
                    }
                }
                minGallop++;
                first = true;
                while (winsA >= MIN_GALLOP || winsB >= MIN_GALLOP || first) {
                    first = false;
                    minGallop = Math.max(1, minGallop - 1);
                    winsA = gallopRight(temp, a[cursorB], cursorTemp, lengthA, 0);
                    if (winsA > 0) {
                        copy(temp, cursorTemp, a, dest, winsA);
                        dest += winsA; cursorTemp += winsA; lengthA -= winsA;
                        if (lengthA === 1) { copy(a, cursorB, a, dest, lengthB); a[dest + lengthB] = temp[cursorTemp]; return; }
                        if (lengthA === 0) return;
                    }
                    a[dest++] = a[cursorB++];
                    if (--lengthB === 0) { copy(temp, cursorTemp, a, dest, lengthA); return; }
                    winsB = gallopLeft(a, temp[cursorTemp], cursorB, lengthB, 0);
                    if (winsB > 0) {
                        copy(a, cursorB, a, dest, winsB);
                        dest += winsB; cursorB += winsB; lengthB -= winsB;
                        if (lengthB === 0) { copy(temp, cursorTemp, a, dest, lengthA); return; }
                    }
                    a[dest++] = temp[cursorTemp++];
                    if (--lengthA === 1) { copy(a, cursorB, a, dest, lengthB); a[dest + lengthB] = temp[cursorTemp]; return; }
                }
                minGallop++;
            }
        }

        function mergeHigh(baseA, lengthA, baseB, lengthB) {
            var temp = a.slice(baseB, baseB + lengthB);
            var dest = baseB + lengthB - 1, cursorTemp = lengthB - 1, cursorA = baseA + lengthA - 1;
            var winsA, winsB, first, k;
            function copyA() {
                dest -= lengthA; cursorA -= lengthA;
                copy(a, cursorA + 1, a, dest + 1, lengthA);
                a[dest] = temp[cursorTemp];
            }
            function succeed() {
                if (lengthB > 0) copy(temp, 0, a, dest - (lengthB - 1), lengthB);
            }
            a[dest--] = a[cursorA--];
            if (--lengthA === 0) { succeed(); return; }
            if (lengthB === 1) { copyA(); return; }
            for (;;) {
                winsA = 0; winsB = 0;
                for (;;) {
                    if (compare(temp[cursorTemp], a[cursorA]) < 0) {
                        a[dest--] = a[cursorA--];
                        winsA++; lengthA--; winsB = 0;
                        if (lengthA === 0) { succeed(); return; }
                        if (winsA >= minGallop) break;
                    } else {
                        a[dest--] = temp[cursorTemp--];
                        winsB++; lengthB--; winsA = 0;
                        if (lengthB === 1) { copyA(); return; }
                        if (winsB >= minGallop) break;
                    }
                }
                minGallop++;
                first = true;
                while (winsA >= MIN_GALLOP || winsB >= MIN_GALLOP || first) {
                    first = false;
                    minGallop = Math.max(1, minGallop - 1);
                    k = gallopRight(a, temp[cursorTemp], baseA, lengthA, lengthA - 1);
                    winsA = lengthA - k;
                    if (winsA > 0) {
                        dest -= winsA; cursorA -= winsA;
                        copy(a, cursorA + 1, a, dest + 1, winsA);
                        lengthA -= winsA;
                        if (lengthA === 0) { succeed(); return; }
                    }
                    a[dest--] = temp[cursorTemp--];
                    if (--lengthB === 1) { copyA(); return; }
                    k = gallopLeft(temp, a[cursorA], 0, lengthB, lengthB - 1);
                    winsB = lengthB - k;
                    if (winsB > 0) {
                        dest -= winsB; cursorTemp -= winsB;
                        copy(temp, cursorTemp + 1, a, dest + 1, winsB);
                        lengthB -= winsB;
                        if (lengthB === 1) { copyA(); return; }
                        if (lengthB === 0) { succeed(); return; }
                    }
                    a[dest--] = a[cursorA--];
                    if (--lengthA === 0) { succeed(); return; }
                }
                minGallop++;
            }
        }

        function mergeAt(i) {
            var baseA = runBase[i], lengthA = runLen[i];
            var baseB = runBase[i + 1], lengthB = runLen[i + 1];
            runLen[i] = lengthA + lengthB;
            if (i === runBase.length - 3) { runBase[i + 1] = runBase[i + 2]; runLen[i + 1] = runLen[i + 2]; }
            runBase.pop(); runLen.pop();
            var k = gallopRight(a, a[baseB], baseA, lengthA, 0);
            baseA += k; lengthA -= k;
            if (lengthA === 0) return;
            lengthB = gallopLeft(a, a[baseA + lengthA - 1], baseB, lengthB, lengthB - 1);
            if (lengthB === 0) return;
            if (lengthA <= lengthB) mergeLow(baseA, lengthA, baseB, lengthB);
            else mergeHigh(baseA, lengthA, baseB, lengthB);
        }

        function invariantHolds(k) {
            if (k < 2) return true;
            return runLen[k - 2] > runLen[k - 1] + runLen[k];
        }

        function mergeCollapse() {
            while (runBase.length > 1) {
                var k = runBase.length - 2;
                if (!invariantHolds(k + 1) || !invariantHolds(k)) {
                    if (runLen[k - 1] < runLen[k + 1]) k--;
                    mergeAt(k);
                } else if (runLen[k] <= runLen[k + 1]) {
                    mergeAt(k);
                } else {
                    break;
                }
            }
        }

        function mergeForceCollapse() {
            while (runBase.length > 1) {
                var k = runBase.length - 2;
                if (k > 0 && runLen[k - 1] < runLen[k + 1]) k--;
                mergeAt(k);
            }
        }

        var low = 0, remaining = n;
        var minRun = minRunLength(n);
        while (remaining !== 0) {
            var run = countAndMakeRun(low, low + remaining);
            if (run < minRun) {
                var forced = Math.min(minRun, remaining);
                binaryInsertionSort(low, low + run, low + forced);
                run = forced;
            }
            runBase.push(low);
            runLen.push(run);
            mergeCollapse();
            low += run;
            remaining -= run;
        }
        mergeForceCollapse();
    }

    function sort(comparefn) {
        if (comparefn !== undefined && typeof comparefn !== 'function') {
            throw new TypeError('The comparison function must be either a function or undefined');
        }
        var obj = Object(this);
        var len = Math.min(Math.max(0, Math.floor(+obj.length) || 0), 4294967295);
        // compact: values, then undefined, then holes (as V8 does)
        var work = [];
        var undefinedCount = 0;
        for (var i = 0; i < len; i++) {
            if (!(i in obj)) continue;
            var v = obj[i];
            if (v === undefined) undefinedCount++;
            else work.push(v);
        }
        sortWork(work, comparefn === undefined ? defaultCompare : comparefn);
        var k = 0;
        for (; k < work.length; k++) obj[k] = work[k];
        for (var u = 0; u < undefinedCount; u++, k++) obj[k] = undefined;
        for (; k < len; k++) delete obj[k];
        return obj;
    }

    Object.defineProperty(Array.prototype, 'sort', {
        value: sort, writable: true, configurable: true, enumerable: false
    });

    // exposed for tests
    g.__plotkiln_sortWork = sortWork;
})(globalThis);
