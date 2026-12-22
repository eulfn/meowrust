// Find in page (D605): runs in the page. Looks for `text` and selects one match, `step` counted from what is selected now: 1 the
// next, -1 the one before, 0 the first from there on. Gives which match that is and how many there are, `most` at the most.
(text, step, most) => {
    const root = document.body ?? document.documentElement, selection = getSelection();
    if (!root || !selection) return [0, 0];

    // All the text of the page as one, and where each text node begins in it. A match may go over the edge of an element, but not
    // from one block or line into the next.
    const texts = [], starts = [], blocks = new Map([[root, root]]), hidden = new Set();
    const walker = document.createTreeWalker(root, NodeFilter.SHOW_ELEMENT | NodeFilter.SHOW_TEXT, node => {
        if (node.nodeType === Node.TEXT_NODE)
            return hidden.has(node.parentNode) ? NodeFilter.FILTER_REJECT : NodeFilter.FILTER_ACCEPT;
        const { display, visibility } = getComputedStyle(node);
        if (display === 'none') return NodeFilter.FILTER_REJECT;
        if (visibility !== 'visible') hidden.add(node);
        blocks.set(node, /^(inline|contents|ruby)/.test(display) ? blocks.get(node.parentNode) : node);
        return NodeFilter.FILTER_ACCEPT;
    });
    let all = '', block = null;
    for (let node; (node = walker.nextNode());) {
        if (node.nodeType !== Node.TEXT_NODE) {
            if (blocks.get(node) === node || node.localName === 'br') block = null;
            continue;
        }
        if (block !== blocks.get(node.parentNode)) all += '\0';
        block = blocks.get(node.parentNode);
        texts.push(node), starts.push(all.length);
        all += node.data;
    }

    // What has no box is not on the page: the text of a script, or what stands in a <textarea> in the source.
    const range = document.createRange(), boxes = [];
    const boxesOf = index => {
        if (!boxes[index]) range.selectNodeContents(texts[index]), boxes[index] = range.getClientRects();
        return boxes[index];
    };
    const words = text.replace(/[\\^$.*+?()[\]{}|/]/g, '\\$&').replace(/\s+/g, '\\s+');
    const pattern = new RegExp(words, 'giu'), found = [];
    for (let match, index = 0; found.length < most && (match = pattern.exec(all));) {
        while (starts[index + 1] <= match.index) index++;
        if (boxesOf(index).length) found.push({ index, start: match.index, end: pattern.lastIndex });
    }

    if (!found.length) {
        if (selection.rangeCount) selection.collapseToStart();
        return [0, 0];
    }
    const now = selection.rangeCount ? selection.getRangeAt(0) : null, node = now ? texts.indexOf(now.startContainer) : -1;
    const from = node < 0 ? null : starts[node] + now.startOffset;
    const isAhead = ({ index, start }) => {
        if (from !== null) return start >= from + step;
        const lines = boxesOf(index); // nothing is selected: from the top of the window on
        return lines[lines.length - 1].bottom > 0;
    };
    let chosen = step < 0 ? found.findLastIndex(({ start }) => start < from) : found.findIndex(isAhead);
    if (chosen < 0) chosen = step < 0 ? found.length - 1 : 0;

    const { index, start, end } = found[chosen];
    let last = index;
    while (starts[last + 1] < end) last++;
    range.setStart(texts[index], start - starts[index]), range.setEnd(texts[last], end - starts[last]);
    selection.setBaseAndExtent(range.startContainer, range.startOffset, range.endContainer, range.endOffset);

    // Into view, and away from the upper and lower edge, where pages lay their own rows over the text.
    const off = (from, to, low, high, edge) => (from < low + edge || to > high - edge ? (from + to - low - high) / 2 : 0);
    for (let box = texts[index].parentElement; box; box = box.parentElement) {
        const isPage = box === document.scrollingElement;
        const view = isPage ? new DOMRect(0, 0, innerWidth, innerHeight) : box.getBoundingClientRect();
        const here = range.getBoundingClientRect();
        if (box.scrollHeight > box.clientHeight) box.scrollTop += off(here.top, here.bottom, view.top, view.bottom, view.height / 8);
        if (box.scrollWidth > box.clientWidth) box.scrollLeft += off(here.left, here.right, view.left, view.right, 0);
        if (getComputedStyle(box).position === 'fixed') break;
    }
    return [chosen + 1, found.length];
}
