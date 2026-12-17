// The design's one script. It makes a board a canvas, as a design tool has one: the whole board is a single surface that a
// transform moves and scales, so nothing stops at an edge and the text scales with the frames. A list of the board's flows
// and frames, which this script builds from the markup, flies the view to a place. A reviewer pins comments on the screens,
// and the comments are kept in a file in git. A click on an element of a screen selects it, and the server remembers which, so that a
// coding agent can be told "this one". A frame grows to the height of its page, so that no frame scrolls. Without this file a
// board still scrolls, its switches work, and a frame takes clicks.
"use strict";
{
  const board = document.querySelector(".board");
  const canvas = board.querySelector(".board-canvas");
  const radios = [...document.querySelectorAll('input[name="zoom"]')];
  const MIN = 0.05;
  const MAX = 4;
  const STEP = 1.25; // one press of + or -
  const SLOP = 4; // pixels a press moves before it is a drag, so that a click with a shaky hand is still a click
  const AIR = 48; // pixels round what a fit shows
  const FLIGHT = 260; // milliseconds a fly takes
  const OVERLAY = ".board-panel, .board-toolbar, .board-comments, .board-composer, .board-pin, .board-restore"; // they sit on the board and are not part of the surface
  const ROOM = 1100; // the narrowest board that has room for the list of screens and the list of comments side by side
  const TYPING = 'textarea, select, [contenteditable]:not([contenteditable="false"]), input:not([type="radio"], [type="checkbox"], [type="button"], [type="submit"], [type="reset"], [type="range"], [type="color"], [type="file"], [type="image"])';
  const HELP =
    "Ctrl or Cmd with the wheel, or a pinch, zooms. The wheel pans. Hold Space and drag, or drag with the middle button, to pan. + and - zoom, 0 is 100%, 1 fits the board. [ and ], and the left and right arrow keys, step through the states in reading order, and the up and down arrow keys go to the state above or below. C adds comments to the screens, and Esc leaves that. A click on an element of a screen selects it for the coding agent, and Esc, or a click on the ground, clears it. Ctrl+\\ or Cmd+\\ hides or shows the UI.";

  // The one state of the canvas. A point of the board's layout, in the world, is drawn at (x + wx * zoom, y + wy * zoom)
  // from the top left of the board's box. Everything that moves the view goes through setView or fly, and apply draws it. `fit` is
  // the rectangle that the view was last fitted to, or null once a person has moved it, which is what a frame that grows needs to know.
  const view = { x: 0, y: 0, zoom: 1, fit: null };
  // What a plain press and a drag does. Another mode sets it to something else. Space and the middle button pan in every mode.
  const mode = { drag: "pan" };

  const clamp = (n, lo, hi) => Math.min(hi, Math.max(lo, n));
  const plain = (address) => {
    try {
      return decodeURIComponent(address);
    } catch {
      return address;
    }
  };
  const box = () => board.getBoundingClientRect();
  const middle = () => ({ x: box().width / 2, y: box().height / 2 });
  const toWorld = (p) => ({ x: (p.x - view.x) / view.zoom, y: (p.y - view.y) / view.zoom }); // a place in the board's box, in the layout
  const local = (e) => {
    const r = box();
    return { x: e.clientX - r.left, y: e.clientY - r.top };
  };

  // The layout's rectangle round some elements, which the transform does not touch. The canvas is the offset parent of every flow and
  // frame. The rectangle remembers its elements, so that it can be taken again when they have grown.
  const bounds = (els) => {
    const x = Math.min(...els.map((el) => el.offsetLeft));
    const y = Math.min(...els.map((el) => el.offsetTop));
    return {
      x,
      y,
      width: Math.max(...els.map((el) => el.offsetLeft + el.offsetWidth)) - x,
      height: Math.max(...els.map((el) => el.offsetTop + el.offsetHeight)) - y,
      els,
    };
  };

  // What the board holds, read from its markup: a flow has an id and a title, and a frame has a name and a size. The size is what the
  // author wrote, and `sizeEl` and `listed`, its caption and its row in the list, show what the frame measures once it has grown.
  const text = (el, fallback = "") => (el ? el.textContent.replace(/\s+/g, " ").trim() : fallback);
  const flows = [...canvas.querySelectorAll(".board-flow")].map((section) => {
    const head = section.querySelector(".board-flow__head") ?? section;
    const frames = [...section.querySelectorAll(".board-frame")].map((figure) => ({
      figure,
      stage: figure.querySelector(".board-frame__stage") ?? figure,
      // a frame is drawn in each theme, and the theme in force shows one of them
      screens: [...figure.querySelectorAll("iframe")].map((iframe) => ({
        iframe,
        file: (iframe.getAttribute("src") ?? "").split("#")[0].split("/").at(-1),
        path: plain(new URL(iframe.getAttribute("src") ?? "", location.href).pathname), // the address of the screen's file
        width: Number(iframe.getAttribute("width")),
        theme: iframe.dataset.pin ?? null,
        copy: null, // the iframe that is loading to take this one's place
        sized: null, // the page whose height the iframe was last given
      })),
      name: text(figure.querySelector(".board-frame__name"), "Frame"),
      size: text(figure.querySelector(".board-frame__size")),
      sizeEl: figure.querySelector(".board-frame__size"),
      listed: null,
    }));
    return { id: section.id, section, head, title: text(head.querySelector("h2"), section.id), frames, rect: () => bounds([head, ...frames.map((f) => f.figure)]) };
  });
  for (const frame of flows.flatMap((flow) => flow.frames)) for (const screen of frame.screens) screen.frame = frame;

  // The view, drawn and moved.
  let queued = false;
  let flight = null; // a fly in progress: where it began, where it ends, and when it began
  let current = -1; // the flow nearest the middle of the view
  let aim = -1; // the flow that a fly in progress is going to

  const schedule = () => {
    if (!queued) requestAnimationFrame(tick);
    queued = true;
  };
  function setView(to) {
    flight = null;
    Object.assign(view, { fit: null }, to);
    schedule();
  }
  function fly(to) {
    if (matchMedia("(prefers-reduced-motion: reduce)").matches) return setView(to);
    flight = { from: { ...view }, to, start: performance.now() };
    view.fit = to.fit ?? null;
    schedule();
  }
  function tick(now) {
    queued = false;
    if (flight) {
      const t = clamp((now - flight.start) / FLIGHT, 0, 1);
      const ease = 1 - (1 - t) ** 3;
      const { from, to } = flight;
      view.x = from.x + (to.x - from.x) * ease;
      view.y = from.y + (to.y - from.y) * ease;
      view.zoom = from.zoom * (to.zoom / from.zoom) ** ease;
      if (t < 1) schedule();
      else flight = null;
    }
    apply();
  }
  function apply() {
    const here = nearest(); // reads the layout, so before the write
    canvas.style.transform = `translate(${view.x}px, ${view.y}px) scale(${view.zoom})`;
    // The ground draws its grid from the same view. board.css holds the colors and the fade, so the script writes only numbers.
    board.style.setProperty("--board-pan-x", `${view.x}px`);
    board.style.setProperty("--board-pan-y", `${view.y}px`);
    board.style.setProperty("--board-scale", String(view.zoom));
    const percent = Math.round(view.zoom * 100);
    if (readout.textContent !== `${percent}%`) readout.textContent = `${percent}%`;
    for (const radio of radios) radio.checked = percent === level(radio);
    if (here !== current) {
      current = here;
      rows.forEach((row, i) => (i === here ? row.setAttribute("aria-current", "true") : row.removeAttribute("aria-current")));
      rows[here]?.scrollIntoView({ block: "nearest" });
    }
    placeNotes();
  }

  // The part of the board's box that the two lists leave free, and the flow whose rectangle is nearest its middle.
  const uiHidden = () => document.body.dataset.ui === "hidden";
  function free() {
    const { width, height } = box();
    if (uiHidden()) return { left: 0, width, height };
    const left = panel.dataset.open === "true" ? panel.offsetLeft + panel.offsetWidth : 0;
    const right = commentsPanel.dataset.open === "true" ? width - commentsPanel.offsetLeft : 0;
    return { left, width: width - left - right, height };
  }
  function nearest() {
    const a = free();
    const m = toWorld({ x: a.left + a.width / 2, y: a.height / 2 });
    const gaps = flows.map((flow) => {
      const r = flow.rect();
      return Math.hypot(Math.max(r.x - m.x, 0, m.x - r.x - r.width), Math.max(r.y - m.y, 0, m.y - r.y - r.height));
    });
    return gaps.indexOf(Math.min(...gaps));
  }

  // The view that shows the layout's rectangle r, centered in the free part of the box, and no larger than 100%.
  function fitting(r) {
    const a = free();
    const zoom = clamp(Math.min((a.width - 2 * AIR) / r.width, (a.height - 2 * AIR) / r.height), MIN, 1);
    return { x: a.left + (a.width - r.width * zoom) / 2 - r.x * zoom, y: (a.height - r.height * zoom) / 2 - r.y * zoom, zoom, fit: r };
  }
  // A zoom that keeps the point p of the box on the same place of the layout.
  function zoomAt(p, zoom) {
    const next = clamp(zoom, MIN, MAX);
    const w = toWorld(p);
    setView({ x: p.x - w.x * next, y: p.y - w.y * next, zoom: next });
  }
  const zoomBy = (factor) => zoomAt(middle(), view.zoom * factor);
  const panBy = (dx, dy) => setView({ x: view.x + dx, y: view.y + dy, zoom: view.zoom });
  const fitBoard = () => fly(fitting(bounds([canvas])));

  // A place in the address is a flow's id. A click on a flow or on a frame sets it, so that the address is a link to where the person is.
  const place = () => flows.find((flow) => `#${flow.id}` === location.hash);
  function goFlow(flow) {
    fly(fitting(flow.rect()));
    aim = flows.indexOf(flow);
    remember(flow);
  }
  function goFrame(frame, flow) {
    fly(fitting(bounds([frame.figure])));
    aim = flows.indexOf(flow);
    remember(flow);
  }
  function remember(flow) {
    try {
      history.replaceState(null, "", `#${flow.id}`);
    } catch {
      // an address that cannot change is no loss
    }
  }
  // The flow that a step goes on from: where a fly in progress ends, or else the one nearest the middle of the view as it is now. current is
  // only as new as the last frame drawn, and a jump with reduced motion has moved the view before the next one.
  const stepFrom = () => (flight ? aim : nearest());
  function step(by) {
    const flow = flows[clamp(stepFrom() + by, 0, flows.length - 1)];
    if (flow) goFlow(flow);
  }

  // The state above or below, in the grid as it is laid out: in the next line, the one whose left edge is nearest, which is the one in the
  // same column unless that line is shorter. A state starts at the top of its line, so the lines are the different tops. They are read when
  // a key is pressed, and there is nothing beyond the first line or the last.
  function stepLine(by) {
    const from = flows[stepFrom()];
    if (!from) return;
    const tops = [...new Set(flows.map((flow) => flow.section.offsetTop))].sort((a, b) => a - b);
    const top = tops[tops.indexOf(from.section.offsetTop) + by];
    if (top === undefined) return;
    const off = (flow) => Math.abs(flow.section.offsetLeft - from.section.offsetLeft);
    const line = flows.filter((flow) => flow.section.offsetTop === top);
    goFlow(line.reduce((a, b) => (off(b) < off(a) ? b : a)));
  }

  // The elements the script adds: the panel of flows and frames at the left, and the toolbar at the top right.
  const make = (tag, className, label = "") => Object.assign(document.createElement(tag), { className, textContent: label });
  function button(className, label, hint, onclick) {
    const el = make("button", className, label);
    el.type = "button";
    el.title = hint;
    el.setAttribute("aria-label", hint);
    el.addEventListener("click", onclick);
    return el;
  }

  // Another board. The header of a board lists the boards of the product as plain links, which a page with no script has. Here that list is
  // taken out of the page, and a picker for it goes at the top of the panel: a button with the title of this board, and under it a
  // link to every board. A choice is an ordinary navigation to the board's page, so Back returns.
  const boardNav = document.querySelector(".board-boards");
  const boardLinks = boardNav ? [...boardNav.querySelectorAll("a[href]")] : [];
  boardNav?.remove();
  function makePicker(links) {
    const wrap = make("div", "board-panel__boards");
    const name = text(links.find((a) => a.getAttribute("aria-current") === "page"), "Boards");
    const trigger = button("board-panel__picker ub-text-label-m", "", `Board: ${name}. Choose another board`, () => setBoardsOpen(menu.hidden));
    trigger.append(make("span", "board-panel__kind ub-text-label-s", "Board"), make("span", "board-panel__name", name));
    trigger.setAttribute("aria-controls", "board-panel-boards");
    trigger.setAttribute("aria-expanded", "false");
    const menu = make("ul", "board-panel__menu");
    menu.id = "board-panel-boards";
    menu.hidden = true;
    menu.setAttribute("aria-label", "Boards");
    for (const link of links) {
      link.className = "board-panel__board ub-text-label-m"; // the link of the header, as it is: its address, its title and its mark
      // This board is a link that goes nowhere, so it only closes the list, and the focus stays where it can be found.
      if (link.getAttribute("aria-current") === "page") {
        link.addEventListener("click", (e) => {
          e.preventDefault();
          setBoardsOpen(false, true);
        });
      }
      const item = make("li", "board-panel__item");
      item.append(link);
      menu.append(item);
    }
    wrap.append(trigger, menu);
    // The arrows move between the boards. They do not reach the keys below, where the arrows step between flows.
    wrap.addEventListener("keydown", (e) => {
      if ((e.key !== "ArrowDown" && e.key !== "ArrowUp") || e.ctrlKey || e.metaKey || e.altKey) return;
      const at = links.indexOf(e.target);
      const next = e.key === "ArrowDown" ? (at + 1) % links.length : at < 0 ? links.length - 1 : (at + links.length - 1) % links.length;
      setBoardsOpen(true);
      links[next].focus();
      e.preventDefault();
      e.stopPropagation();
    });
    // Tab out of the list closes it. A press elsewhere does too, and a click on a link inside is not one.
    wrap.addEventListener("focusout", (e) => {
      if (e.relatedTarget && !wrap.contains(e.relatedTarget)) setBoardsOpen(false);
    });
    addEventListener("pointerdown", (e) => {
      if (!wrap.contains(e.target)) setBoardsOpen(false);
    });
    return { wrap, trigger, menu };
  }
  const picker = boardLinks.length > 1 ? makePicker(boardLinks) : null;
  function setBoardsOpen(open, refocus = false) {
    if (!picker) return;
    picker.menu.hidden = !open;
    picker.trigger.setAttribute("aria-expanded", String(open));
    if (!open && refocus) picker.trigger.focus();
  }

  const panel = make("aside", "board-panel");
  panel.setAttribute("aria-label", "Screens");
  const setOpen = (open) => {
    panel.dataset.open = String(open);
    toggle.setAttribute("aria-expanded", String(open));
    if (!open) setBoardsOpen(false); // the picker closes with the panel
  };
  const toggle = button("board-panel__toggle ub-text-label-m", "Screens", "Collapse or open the list of screens", () => {
    const open = panel.dataset.open !== "true";
    setOpen(open);
    if (open && crowded()) setCommentsOpen(false);
  });
  const list = make("ol", "board-panel__list");
  const rows = flows.map((flow) => {
    const item = make("li", "board-panel__item");
    const row = button("board-panel__flow ub-text-label-m", flow.title, `Go to ${flow.title}`, () => goFlow(flow));
    const frames = make("ol", "board-panel__frames");
    for (const f of flow.frames) {
      const go = button("board-panel__frame ub-text-body-s", f.name, `Go to ${f.name} of ${flow.title}`, () => goFrame(f, flow));
      f.listed = make("span", "board-panel__size ub-text-mono-s", f.size);
      go.append(f.listed);
      const li = make("li", "board-panel__item");
      li.append(go);
      frames.append(li);
    }
    item.append(row, frames);
    list.append(item);
    return row;
  });
  panel.append(toggle, list);
  if (picker) panel.prepend(picker.wrap);

  const commentButton = button("board-toolbar__button", "Comment", "", () => setMode(mode.drag !== "comment"));
  commentButton.setAttribute("aria-pressed", "false");
  const readout = make("span", "board-toolbar__zoom ub-text-label-m");
  const help = make("span", "board-toolbar__help ub-text-label-m", "?");
  help.title = HELP;
  help.setAttribute("role", "img");
  help.setAttribute("aria-label", HELP);
  const bar = make("div", "board-toolbar ub-text-label-m");
  bar.append(
    button("board-toolbar__button", "−", "Zoom out", () => zoomBy(1 / STEP)),
    readout,
    button("board-toolbar__button", "+", "Zoom in", () => zoomBy(STEP)),
    button("board-toolbar__button", "Fit", "Fit the whole board in the window", fitBoard),
    commentButton,
    help,
  );
  const restoreKey = make("kbd", "board-restore__key", "Ctrl+\\");
  const restoreButton = button("board-restore ub-text-label-s", "", "Show the UI (Ctrl+\\)", () => setUiHidden(false));
  restoreButton.hidden = true;
  restoreButton.append(restoreKey, " to show UI");

  function setUiHidden(hidden, shortcut = "Ctrl+\\") {
    const hide = Boolean(hidden);
    if (hide === uiHidden()) return;
    const before = box();
    if (hide) {
      restoreKey.textContent = shortcut;
      restoreButton.title = `Show the UI (${shortcut})`;
      restoreButton.setAttribute("aria-label", `Show the UI (${shortcut})`);
      setBoardsOpen(false);
      setMode(false);
      if (document.activeElement?.closest(`.site-header, ${OVERLAY}`)) document.activeElement.blur();
    } else if (document.activeElement === restoreButton) {
      restoreButton.blur();
    }
    if (hide) document.body.dataset.ui = "hidden";
    else delete document.body.dataset.ui;
    restoreButton.hidden = !hide;
    const after = box();
    const dy = before.top - after.top;
    view.y += dy;
    if (flight) {
      flight.from.y += dy;
      flight.to.y += dy;
    }
    if (press) press.vy += dy;
    apply();
  }

  // The zoom switch's option as a percent, from its radio's id, and a press on it zooms about the middle of the board.
  const level = (radio) => Number(radio.id.replace("zoom-", ""));
  for (const radio of radios) radio.addEventListener("change", () => zoomAt(middle(), level(radio) / 100));

  // The wheel. A pinch is a wheel with ctrlKey, and the browser would zoom the page. Over the panel a plain wheel scrolls its list.
  board.addEventListener(
    "wheel",
    (e) => {
      const unit = e.deltaMode === 1 ? 16 : e.deltaMode === 2 ? box().height : 1;
      if (e.ctrlKey || e.metaKey) {
        e.preventDefault();
        zoomAt(local(e), view.zoom * Math.exp(-clamp(e.deltaY * unit, -20, 20) * 0.01));
      } else if (!e.target.closest(".board-panel, .board-comments, .board-composer")) {
        e.preventDefault();
        const sideways = e.shiftKey && !e.deltaX; // Shift with a wheel that only turns up and down pans sideways
        panBy(-(sideways ? e.deltaY : e.deltaX) * unit, sideways ? 0 : -e.deltaY * unit);
      }
    },
    { passive: false },
  );

  // A press that pans: the middle button in every mode, the main button while Space is held, and the main button alone
  // when mode.drag is "pan". It moves nothing until it has travelled SLOP, and a click that follows a drag is swallowed.
  let space = false;
  let press = null; // the pointer that went down, where it was, and where the view was
  let dragged = false;
  const cursor = () => (board.dataset.canvas = press && dragged ? "drag" : space ? "space" : "");
  const panning = (e) => e.button === 1 || (e.button === 0 && (space || mode.drag === "pan"));
  function release() {
    press = null;
    cursor();
    setTimeout(() => (dragged = false)); // after the click that this release may cause
  }

  board.addEventListener("mousedown", (e) => {
    // No autoscroll, text selection or link drag, but a double click still selects a word.
    if (!e.target.closest(OVERLAY) && panning(e) && (e.button === 1 || e.detail < 2)) e.preventDefault();
  });
  board.addEventListener("pointerdown", (e) => {
    if (e.target.closest(OVERLAY) || !panning(e)) return;
    flight = null;
    view.fit = null; // a press that stops a fly leaves the view where it is, and it stays there when a frame grows
    press = { id: e.pointerId, x: e.clientX, y: e.clientY, vx: view.x, vy: view.y };
  });
  addEventListener("pointermove", (e) => {
    if (!press || e.pointerId !== press.id) return;
    if (!e.buttons) return release(); // the button went up where this page could not see
    const dx = e.clientX - press.x;
    const dy = e.clientY - press.y;
    if (!dragged) {
      if (Math.hypot(dx, dy) < SLOP) return;
      dragged = true;
      cursor();
    }
    setView({ x: press.vx + dx, y: press.vy + dy, zoom: view.zoom });
  });
  addEventListener("pointerup", release);
  addEventListener("pointercancel", release);
  board.addEventListener(
    "click",
    (e) => {
      if (dragged) {
        e.preventDefault();
        e.stopPropagation();
      }
    },
    true,
  );

  // The keys. None acts with Ctrl, Cmd or Alt held, which the browser keeps. Space is held and not pressed once, and on the board it keeps the
  // page from scrolling. A key that the focused element acts on is left to the element, as the browser has it: a text field takes every key,
  // Space presses a button, checks a radio or a box and opens or closes a summary, and the arrows move a radio or a slider. A link does nothing
  // with Space but scroll the page, so there the board keeps it.
  const OWN = [
    [TYPING, () => true],
    ["button, input, summary", (key) => key === " "],
    ['input[type="radio"], input[type="range"]', (key) => key.startsWith("Arrow")],
  ];
  const owned = (e) => OWN.some(([selector, takes]) => takes(e.key) && e.target.matches?.(selector));
  const KEYS = {
    "+": () => zoomBy(STEP),
    "=": () => zoomBy(STEP),
    "-": () => zoomBy(1 / STEP),
    "0": () => zoomAt(middle(), 1),
    "1": fitBoard,
    c: () => setMode(mode.drag !== "comment"),
    C: () => setMode(mode.drag !== "comment"),
    Escape: () => {
      if (uiHidden()) return;
      if (picker && !picker.menu.hidden) setBoardsOpen(false, true);
      else if (composer) closeComposer();
      else if (mode.drag === "comment") setMode(false);
      else if (chosen) unchoose();
      else select(0);
    },
    "[": () => step(-1),
    "]": () => step(1),
    ArrowUp: () => stepLine(-1),
    ArrowLeft: () => step(-1),
    ArrowDown: () => stepLine(1),
    ArrowRight: () => step(1),
  };
  function uiToggleKey(e) {
    if (e.altKey || e.ctrlKey === e.metaKey) return null;
    if (e.key !== "\\" && (e.shiftKey || e.code !== "Backslash")) return null;
    return e.metaKey ? "Cmd+\\" : "Ctrl+\\";
  }
  addEventListener("keydown", (e) => {
    const toggleKey = uiToggleKey(e);
    if (toggleKey) {
      if (owned(e)) return;
      e.preventDefault();
      if (!e.repeat) setUiHidden(!uiHidden(), toggleKey);
      return;
    }
    if (e.ctrlKey || e.metaKey || e.altKey || owned(e)) return;
    if (e.key === " ") {
      space = true;
      cursor();
      e.preventDefault();
    } else if (KEYS[e.key]) {
      KEYS[e.key]();
      e.preventDefault();
    }
  });
  addEventListener("keyup", (e) => {
    if (e.key !== " " || !space) return;
    space = false;
    cursor();
    e.preventDefault();
  });
  addEventListener("blur", () => {
    space = false;
    cursor();
  });
  addEventListener("hashchange", () => {
    const flow = place();
    const note = fromAddress();
    if (flow) fly(fitting(flow.rect()));
    else if (note) select(note.id, true);
  });

  // Comments. A reviewer pins a note on a screen, and the note is one line of a file in git, <product>/comments/<board>.jsonl, which an
  // agent reads, acts on and answers. What a comment holds was typed by a person or written by a tool, so it reaches the page as text
  // and never as markup. This script asks the server that serves it by the four addresses below, and by no other. The fourth is where
  // it tells the server which element is selected, and the server keeps that in its memory and not in the folder.
  const ADDRESS = { probe: "/__comments/", read: "../comments/", write: "/__comments/", selection: "/__selection" };
  const NAME = /^[a-z0-9][a-z0-9-]*$/;
  const [product = "", folder = "", page = ""] = location.pathname.split("/").slice(-3);
  const boardName = page.replace(/\.html$/, "");
  const commentable = folder === "boards" && NAME.test(product) && NAME.test(boardName);

  const review = {
    list: [], // every comment of the board, in the order of their numbers
    spots: new Map(), // a comment's number, and what whereIs makes of it on this board
    save: null, // null until the server has been asked, then whether it saves
    limits: { text: 4000, target: 200, target_text: 120, matches: 100000 },
    filter: "open",
    selected: 0, // the number of the comment whose entry is open, or 0
    form: null, // the form open in that entry: { id, kind, text }
    busy: false, // a write is on its way, and a second one waits for it
  };
  let behind = false; // the file changed while a form was open, so the list is older than the file
  let composer = null; // the form that adds a comment: { draft, el, area, pin }
  let drawn = []; // the pins of the comments: { id, el, spot }

  // A comment as the file holds it, or null. The file is written by tools and by hand, so each field is checked as it comes in.
  function clean(raw) {
    if (!raw || typeof raw !== "object" || !Number.isInteger(raw.id)) return null;
    const str = (v) => (typeof v === "string" ? v : "");
    const whole = (v) => (Number.isFinite(v) ? Math.round(v) : 0);
    return {
      id: raw.id,
      status: raw.status === "resolved" ? "resolved" : "open",
      flow: str(raw.flow),
      screen: typeof raw.screen === "string" ? raw.screen : null,
      width: Number.isInteger(raw.width) ? raw.width : null,
      theme: raw.theme === "light" || raw.theme === "dark" ? raw.theme : null,
      x: whole(raw.x),
      y: whole(raw.y),
      target: str(raw.target),
      target_text: str(raw.target_text),
      text: str(raw.text),
      at: str(raw.at),
      replies: (Array.isArray(raw.replies) ? raw.replies : [])
        .filter((r) => r && typeof r === "object")
        .map((r) => ({ at: str(r.at), by: r.by === "agent" ? "agent" : "reviewer", text: str(r.text) })),
    };
  }

  async function probe() {
    try {
      const response = await fetch(ADDRESS.probe);
      const answer = response.ok ? await response.json() : null;
      return answer?.save === true ? answer : null;
    } catch {
      return null; // a server that is not this one, or none: the comments can be read and not changed
    }
  }

  // The comments in the file, [] for a board that has none, and null when the file could not be read.
  async function readFile() {
    try {
      const response = await fetch(ADDRESS.read + boardName + ".jsonl");
      if (response.status === 404) return [];
      if (!response.ok) return null;
      const lines = (await response.text()).split("\n").filter(Boolean);
      return lines.map((line) => {
        try {
          return clean(JSON.parse(line));
        } catch {
          return null;
        }
      }).filter(Boolean); // the last line may be {"deleted":N}, which has no number
    } catch {
      return null;
    }
  }

  // One write. The server answers with the whole file after the change, which replaces the list. A refusal is the server's own sentence.
  async function send(body) {
    let response;
    try {
      response = await fetch(ADDRESS.write + product + "/" + boardName, {
        method: "POST",
        headers: { "Content-Type": "application/json", "X-Design-Comments": "1" },
        body: JSON.stringify(body),
      });
    } catch {
      throw new Error("The design server did not answer. Is `unbuilt serve` still running?");
    }
    let answer = null;
    try {
      answer = await response.json();
    } catch {
      // not JSON: the status says what happened
    }
    if (!response.ok || !Array.isArray(answer?.comments)) {
      throw new Error(typeof answer?.error === "string" && answer.error ? answer.error : `The design server answered ${response.status}.`);
    }
    review.list = answer.comments.map(clean).filter(Boolean);
  }

  // Where a comment's pin is on this board, or why it is nowhere. `at` is the pin's spot in the layout of the canvas, which the view
  // turns into a place on the board's box, and `shown` is false while the theme in force hides the frame that the pin is on.
  function whereIs(c) {
    const flow = flows.find((f) => f.id === c.flow);
    if (!flow) return { lost: `The state ${c.flow} is not on this board any more.` };
    if (c.screen === null) {
      const { section } = flow;
      return { flow, at: () => ({ x: section.offsetLeft + c.x, y: section.offsetTop + c.y }), shown: () => true, fit: () => flow.rect() };
    }
    for (const frame of flow.frames) {
      const shows = frame.screens.find((s) => s.file === c.screen && s.width === c.width && s.theme === c.theme);
      if (!shows) continue;
      const { stage } = frame;
      return {
        flow,
        shows,
        at: () => ({ x: stage.offsetLeft + stage.clientLeft + c.x, y: stage.offsetTop + stage.clientTop + c.y }),
        shown: () => shows.iframe.offsetParent !== null,
        fit: () => bounds([frame.figure]),
      };
    }
    return { flow, lost: `${c.screen} at ${c.width} pixels in the ${c.theme} theme is not in the state ${flow.title} any more.` };
  }

  // What the elements are called in a comment, so that an agent can find one in a screen's markup: the tag with its id and its
  // classes, climbing to the nearest element that has any when the one under the pointer has none. A type style, text-* or
  // ub-text-*, names nothing, so it is left out. A selector is short and often names many elements, so a pin on a screen also
  // says which one: how many elements of the screen's document the selector matches, and the place of this one among them.
  function describe(el, limits, numbered = false) {
    const call = (e, classes) => {
      const named = [...e.classList].filter((c) => !/^(ub-)?text-/.test(c)).slice(0, classes);
      return e.id || named.length ? e.localName + (e.id ? `#${CSS.escape(e.id)}` : "") + named.map((c) => `.${CSS.escape(c)}`).join("") : "";
    };
    const path = (classes) => {
      const names = [];
      for (let at = el, depth = 0; at && depth < 4; at = at.parentElement, depth++) {
        const own = call(at, classes);
        names.unshift(own || at.localName);
        if (own) break;
      }
      return names.join(" > ");
    };
    // a selector that is cut is no selector, so one that is too long is written with fewer classes, or with none
    const target = [2, 1, 0].map(path).find((p) => p.length <= limits.target) ?? "";
    const own = (el.innerText ?? el.textContent ?? "").replace(/\s+/g, " ").trim();
    const found = { target, target_text: own.slice(0, limits.target_text), target_nth: null, target_of: null };
    if (!numbered || !target) return found;
    try {
      const all = [...el.ownerDocument.querySelectorAll(target)];
      const at = all.indexOf(el);
      if (at >= 0 && all.length <= limits.matches) Object.assign(found, { target_nth: at + 1, target_of: all.length });
    } catch {
      // a selector that this browser does not read names no place
    }
    return found;
  }

  // What a pointer is over: a state of the board and, in it, either a screen, with the point in the screen's own pixels and the element there,
  // or the state alone, with the element of the board under the pointer. `at` is a pointer event, or an object with its target and place. The
  // pointer's place is measured against the box of the iframe or the state on the page, which the canvas has scaled, and so it comes out in the
  // pixels of the screen's own window. A click records what this finds and the pointer's outline draws the same, so that the element that
  // is outlined is the element that is recorded.
  function overWhat(at) {
    const row = at.target.closest(".board-flow");
    const flow = row && flows.find((f) => f.section === row);
    if (!flow) return null;
    const measure = (el) => {
      const r = el.getBoundingClientRect();
      const k = r.width / el.offsetWidth || 1;
      return { x: Math.round((at.clientX - r.left) / k), y: Math.round((at.clientY - r.top) / k) };
    };
    const stage = at.target.closest(".board-frame__stage");
    if (!stage) {
      const bare = at.target === row || at.target.matches(".board-flow__frames, .board-frame");
      return { flow, shows: null, ...measure(row), el: bare ? null : at.target };
    }
    const shows = flow.frames.find((f) => f.stage === stage)?.screens.find((s) => s.iframe.offsetParent !== null);
    if (!shows) return null;
    const { iframe } = shows;
    const p = measure(iframe);
    const x = clamp(p.x, 0, iframe.offsetWidth - 1);
    const y = clamp(p.y, 0, iframe.offsetHeight - 1);
    let el = null;
    try {
      el = iframe.contentDocument?.elementFromPoint(x, y) ?? null;
    } catch {
      // a screen of another origin cannot be read, and the comment keeps its point
    }
    return { flow, shows, x, y, el };
  }

  // What a click on the board points at: a point in a screen, or a point on the state.
  function pointedAt(e) {
    const over = overWhat(e);
    if (!over) return null;
    const { flow, shows, x, y, el } = over;
    const named = el ? describe(el, review.limits, shows !== null) : { target: "", target_text: "" };
    return shows ? { flow: flow.id, screen: shows.file, width: shows.width, theme: shows.theme, x, y, ...named } : { flow: flow.id, screen: null, width: null, theme: null, x, y, ...named };
  }

  // The pins and the composer are on the board and not on the surface, so they keep their size at every zoom. Each frame the layout
  // says where a spot is on the canvas, and the view says where that is on the board's box.
  function placeNotes() {
    const pins = composer ? [...drawn, composer.pin] : drawn;
    const marks = pins.map((p) => ({ at: p.spot.at(), shown: p.spot.shown() })); // all reads before any write
    pins.forEach((p, i) => {
      const hide = !marks[i].shown;
      if (p.el.hidden !== hide) p.el.hidden = hide;
      p.el.style.transform = `translate(${view.x + marks[i].at.x * view.zoom}px, ${view.y + marks[i].at.y * view.zoom}px)`;
    });
    paintTarget();
    paintChosen();
    if (!composer) return;
    const a = free();
    const w = composer.el.offsetWidth;
    const h = composer.el.offsetHeight;
    const sx = view.x + marks[marks.length - 1].at.x * view.zoom;
    const sy = view.y + marks[marks.length - 1].at.y * view.zoom;
    const x = sx + 36 + w > a.left + a.width - 8 ? sx - w - 12 : sx + 36; // right of the pin, and left of it when that is cut off
    composer.el.style.transform = `translate(${clamp(x, a.left + 8, Math.max(a.left + 8, a.left + a.width - w - 8))}px, ${clamp(sy - 28, 8, Math.max(8, a.height - h - 8))}px)`;
  }

  const pinLayer = make("div", "board-pins");

  // In comment mode the board outlines the element under the pointer, so that the reviewer sees what a click will record before it does.
  // The outline is a box of the board's own, laid over the surface, and nothing in the screen's document is touched, so the screen's
  // styles cannot fight it and leaving comment mode leaves no trace in a screen. It follows the pointer, and the view moving under it.
  const marker = make("div", "board-target");
  marker.hidden = true;
  pinLayer.append(marker);
  // The box of an element of a screen on the board, in the board's pixels: the part of the element inside the screen's window, in the
  // window's pixels, then on the board. It is null when none of the element is inside the window.
  function boxOf(el, { iframe }) {
    const b = box();
    const r = el.getBoundingClientRect();
    const f = iframe.getBoundingClientRect();
    const k = f.width / iframe.offsetWidth || 1;
    const [left, top] = [Math.max(0, r.left), Math.max(0, r.top)];
    const [right, bottom] = [Math.min(iframe.offsetWidth, r.right), Math.min(iframe.offsetHeight, r.bottom)];
    return right > left && bottom > top ? { left: f.left - b.left + left * k, top: f.top - b.top + top * k, width: (right - left) * k, height: (bottom - top) * k } : null;
  }
  let pointer = null; // where the pointer last was over the board, in the window's pixels
  let paintQueued = false;
  function paintTarget() {
    const live = pointer && mode.drag === "comment" && !space && board.dataset.canvas !== "drag";
    const under = live ? document.elementFromPoint(pointer.x, pointer.y) : null;
    const over = under && !under.closest(OVERLAY) ? overWhat({ target: under, clientX: pointer.x, clientY: pointer.y }) : null;
    let rect = null;
    if (over?.el) {
      const b = box();
      const r = over.el.getBoundingClientRect();
      rect = over.shows ? boxOf(over.el, over.shows) : { left: r.left - b.left, top: r.top - b.top, width: r.width, height: r.height };
    }
    if (!rect && marker.hidden) return;
    marker.hidden = !rect;
    if (rect) {
      marker.style.transform = `translate(${rect.left}px, ${rect.top}px)`;
      marker.style.width = `${rect.width}px`;
      marker.style.height = `${rect.height}px`;
    }
  }
  board.addEventListener("pointermove", (e) => {
    pointer = { x: e.clientX, y: e.clientY };
    if (mode.drag !== "comment" || paintQueued) return;
    paintQueued = true;
    requestAnimationFrame(() => {
      paintQueued = false;
      paintTarget();
    });
  });
  board.addEventListener("pointerleave", () => {
    pointer = null;
    paintTarget();
  });

  // The element a click selected. A plain click on an element of a screen selects it, with no mode to enter, and a press that moved is a
  // drag, which pans, and is no click. The reviewer says "this one" to a coding agent, and the agent asks the server which, so the board
  // tells the server each time the selection changes. It is drawn as a box of the board's own, as the outline in comment mode is, so
  // that nothing is written into the screen's document. The box holds an element and follows it: through the view, a frame that grows,
  // a switch of theme, which shows the same element in the other theme's page, and a screen that is drawn again, when the element is
  // found again in the new page. When it cannot be found, the selection ends.
  const chosenBox = make("div", "board-chosen");
  const chosenLabel = make("span", "board-chosen__label ub-text-mono-s");
  chosenBox.append(chosenLabel);
  chosenBox.hidden = true;
  pinLayer.append(chosenBox);
  let chosen = null; // { screen, flow, el, target, target_text, target_nth, target_of }: the screen is the one of its theme that shows
  const own = `?product=${product}&board=${boardName}`; // what a clear says about who sends it
  let told = ""; // what the server was last sent, as the JSON of a selection, or "" when it was told there is none
  let telling = false;
  const selectable = () => commentable && review.save === true;

  // What the server is told: the same fields that a comment records for the element, and the board that the element is on.
  const asked = () =>
    chosen && selectable()
      ? JSON.stringify({
          product,
          board: boardName,
          flow: chosen.flow,
          screen: chosen.screen.file,
          width: chosen.screen.width,
          theme: chosen.screen.theme,
          target: chosen.target,
          target_text: chosen.target_text,
          target_nth: chosen.target_nth,
          target_of: chosen.target_of,
        })
      : "";
  // One request at a time, so that two changes in a row arrive in order, and the one that is newest when a request is done is the one sent.
  async function tell() {
    if (telling) return;
    telling = true;
    try {
      for (let now = asked(); now !== told; now = asked()) {
        told = now;
        await fetch(ADDRESS.selection + (now ? "" : own), { method: now ? "PUT" : "DELETE", headers: { "Content-Type": "application/json", "X-Design-Selection": "1" }, body: now || undefined });
      }
    } catch {
      // a server that keeps no selection: the box is still drawn, and nothing is told
    } finally {
      telling = false;
    }
  }
  // A board that is closed or reloaded has no selection any more, and the server is told so. The server holds one selection for every board
  // that is open, so a clear names the board that sends it, and the server clears the selection only when that board made it.
  addEventListener("pagehide", () => {
    if (told) fetch(ADDRESS.selection + own, { method: "DELETE", headers: { "X-Design-Selection": "1" }, keepalive: true }).catch(() => {});
  });

  function choose(over) {
    const named = over?.shows && over.el ? describe(over.el, review.limits, true) : null;
    if (!named?.target) return unchoose();
    chosen = { screen: over.shows, flow: over.flow.id, el: over.el, ...named };
    told = ""; // a click is always said, as another board may have selected since the last one and the server holds that one now
    paintChosen();
    tell();
  }
  function unchoose() {
    if (!chosen) return;
    chosen = null;
    paintChosen();
    tell();
  }

  // The element that the selection names, in a document, found as `unbuilt selection` finds it in the source. When the page has as many
  // matches as it had, the one at its place is the element, whatever it says now, unless it says other than it did and another one says
  // what it did. When the number has changed, the element is the one that says what it did, and with many of those, the one nearest to
  // its place if it is nearer than the rest and within as many places as the number changed by. Null when none of these is left.
  function refind(doc, c) {
    let all = [];
    try {
      all = [...doc.querySelectorAll(c.target)];
    } catch {
      return null;
    }
    const says = (el) => (el.innerText ?? el.textContent ?? "").replace(/\s+/g, " ").trim().slice(0, c.target_text.length) === c.target_text;
    const same = all.filter(says);
    if (c.target_nth === null) return same.length === 1 ? same[0] : all.length === 1 ? all[0] : null;
    const place = c.target_nth - 1;
    if (all.length === c.target_of) return same.includes(all[place]) || same.length !== 1 ? all[place] : same[0];
    if (same.length === 1) return same[0];
    const [near, next] = same.map((el) => [el, Math.abs(all.indexOf(el) - place)]).sort((a, b) => a[1] - b[1]);
    return near && near[1] <= Math.abs(all.length - c.target_of) && near[1] !== next?.[1] ? near[0] : null;
  }

  // The element of the selection in the page that shows its frame, or null while that page is on its way. The page of a screen goes when
  // the screen is drawn again, and after a switch of theme the frame shows the other theme's page, so the element is found again there.
  // A selection whose element is not in the page any more ends here.
  function follow() {
    if (!chosen) return null;
    const { screen } = chosen;
    const shown = screen.frame.screens.find((s) => s.file === screen.file && s.width === screen.width && s.iframe.offsetParent !== null);
    const doc = shown && pageOf(shown.iframe);
    if (!doc) return null;
    if (shown === screen && chosen.el.isConnected && chosen.el.ownerDocument === doc) return chosen.el;
    const el = refind(doc, chosen);
    if (!el) {
      chosen = null;
      tell();
      return null;
    }
    Object.assign(chosen, { screen: shown, el }, describe(el, review.limits, true));
    tell();
    return el;
  }

  function paintChosen() {
    const el = follow();
    const rect = el ? boxOf(el, chosen.screen) : null;
    if (!rect) {
      if (!chosenBox.hidden) chosenBox.hidden = true;
      return;
    }
    chosenBox.hidden = false;
    if (chosenLabel.textContent !== chosen.target) chosenLabel.textContent = chosen.target;
    chosenBox.dataset.edge = String(rect.top < 28); // the label is above the box, and inside it where the board ends there
    chosenBox.style.transform = `translate(${rect.left}px, ${rect.top}px)`;
    chosenBox.style.width = `${rect.width}px`;
    chosenBox.style.height = `${rect.height}px`;
  }
  board.addEventListener("click", (e) => {
    if (uiHidden() || mode.drag !== "pan" || space || e.button !== 0 || !selectable() || e.target.closest(`${OVERLAY}, a, button`)) return;
    choose(overWhat(e));
  });
  // A frame that grows moves what is below it while the view stays, so no tick is coming to say that the box is somewhere else. A page
  // that has loaded may move its element too. The observer looks at the canvas and at each frame, as a growth that another frame makes
  // up for leaves the canvas as it was.
  const growth = new ResizeObserver(() => placeNotes());
  for (const el of [canvas, ...flows.flatMap((flow) => flow.frames.map((frame) => frame.figure))]) growth.observe(el);
  canvas.addEventListener("load", schedule, true);
  function pin(label, className, onclick) {
    const el = make("button", `board-pin ub-text-label-s ${className}`, label);
    el.type = "button";
    if (onclick) el.addEventListener("click", onclick);
    pinLayer.append(el);
    return el;
  }

  // The form of one text field that the composer and every action of an entry share. A write that fails shows the server's
  // sentence under the field and keeps what was typed.
  function textForm({ value = "", hint, label, optional = false, run, cancel, keep }) {
    const form = make("form", "board-form");
    const area = make("textarea", "board-form__text ub-text-body-s");
    Object.assign(area, { name: "comment", value, rows: 3, maxLength: review.limits.text, placeholder: hint });
    area.setAttribute("aria-label", hint);
    const error = make("p", "board-form__error ub-text-label-s");
    error.setAttribute("role", "alert");
    error.hidden = true;
    const save = make("button", "board-form__save ub-text-label-m", label);
    save.type = "submit";
    const row = make("div", "board-form__row");
    row.append(save, control("board-form__cancel ub-text-label-m", "Cancel", cancel));
    form.append(area, error, row);
    const say = (sentence) => {
      error.textContent = sentence;
      error.hidden = !sentence;
    };
    async function submit() {
      const body = area.value.trim();
      if (!body && !optional) return say("Write something first.");
      if (review.busy) return;
      review.busy = true;
      save.disabled = true;
      say("");
      try {
        await run(body);
      } catch (err) {
        say(err.message);
        save.disabled = false;
      } finally {
        review.busy = false;
      }
    }
    form.addEventListener("submit", (e) => {
      e.preventDefault();
      submit();
    });
    area.addEventListener("keydown", (e) => {
      if ((e.metaKey || e.ctrlKey) && e.key === "Enter") {
        e.preventDefault();
        submit();
      } else if (e.key === "Escape") {
        e.preventDefault();
        cancel();
      }
    });
    area.addEventListener("input", () => keep?.(area.value));
    return { form, area };
  }
  function control(className, label, onclick) {
    const el = make("button", className, label);
    el.type = "button";
    el.addEventListener("click", onclick);
    return el;
  }

  // The composer is the form that adds a comment at a point. A click elsewhere in comment mode moves it and keeps what was typed.
  function openComposer(draft) {
    const kept = composer ? composer.area.value : "";
    closeComposer();
    const spot = whereIs(draft);
    const { form, area } = textForm({
      value: kept,
      hint: "What should change here?",
      label: "Save",
      run: async (body) => {
        await send({ op: "add", ...draft, text: body });
        closeComposer();
        select(review.list.at(-1)?.id ?? 0);
      },
      cancel: closeComposer,
    });
    const el = make("div", "board-composer");
    el.setAttribute("role", "dialog");
    el.setAttribute("aria-label", "New comment");
    const context = draft.screen ? `${draft.screen}, ${draft.width} pixels, ${draft.theme}` : "On the board";
    el.append(make("p", "board-composer__where ub-text-label-s", context));
    if (draft.target) el.append(make("p", "board-composer__target ub-text-mono-s", draft.target_text ? `${draft.target} "${draft.target_text}"` : draft.target));
    el.append(form, make("p", "board-composer__hint ub-text-label-s", "Cmd or Ctrl and Enter saves. Esc drops it."));
    board.append(el);
    composer = { draft, el, area, pin: { el: pin("+", "board-pin--draft"), spot } };
    schedule();
    area.focus();
  }
  function closeComposer() {
    if (!composer) return;
    composer.el.remove();
    composer.pin.el.remove();
    composer = null;
    schedule();
    catchUp();
  }

  // The mode in which a plain click adds a comment. Space and the middle button still pan, and the wheel and the keys still zoom.
  function setMode(on) {
    if (on && (!review.save || uiHidden())) return;
    mode.drag = on ? "comment" : "pan";
    board.dataset.mode = on ? "comment" : "";
    commentButton.setAttribute("aria-pressed", String(on));
    if (!on) closeComposer();
    paintTarget();
  }
  board.addEventListener("click", (e) => {
    if (mode.drag !== "comment" || space || e.button !== 0 || e.target.closest(`${OVERLAY}, a, button`)) return;
    const draft = pointedAt(e);
    if (draft) openComposer(draft);
  });

  // The list of comments, at the right of the board under the toolbar.
  const commentsPanel = make("aside", "board-comments");
  commentsPanel.setAttribute("aria-label", "Comments");
  const commentsCount = make("span", "board-comments__count ub-text-mono-s", "0");
  const commentsToggle = control("board-comments__toggle ub-text-label-m", "", () => {
    const open = commentsPanel.dataset.open !== "true";
    setCommentsOpen(open);
    if (open && crowded()) setOpen(false);
  });
  commentsToggle.append(make("span", "board-comments__label", "Comments"), commentsCount);
  const commentsNote = make("p", "board-comments__note ub-text-body-s");
  const commentsFilters = make("div", "board-comments__filters");
  commentsFilters.setAttribute("role", "group");
  commentsFilters.setAttribute("aria-label", "Show");
  const commentsList = make("ol", "board-comments__list");
  const commentsEmpty = make("p", "board-comments__empty ub-text-body-s");
  const commentsBody = make("div", "board-comments__body");
  commentsBody.append(commentsNote, commentsFilters, commentsList, commentsEmpty);
  commentsPanel.append(commentsToggle, commentsBody);
  function setCommentsOpen(open) {
    commentsPanel.dataset.open = String(open);
    commentsToggle.setAttribute("aria-expanded", String(open));
  }
  function crowded() {
    return box().width < ROOM;
  }
  const FILTERS = { open: "Open", resolved: "Resolved", all: "All" };
  for (const [name, label] of Object.entries(FILTERS)) {
    const el = control("board-comments__filter ub-text-label-s", label, () => {
      review.filter = name;
      render();
    });
    el.dataset.filter = name;
    commentsFilters.append(el);
  }

  const when = (at) => {
    const d = new Date(at);
    return Number.isNaN(d.getTime()) ? at : d.toLocaleString(undefined, { dateStyle: "medium", timeStyle: "short" });
  };
  const openForm = (c, kind, text = "") => {
    review.form = { id: c.id, kind, text };
    renderList();
    commentsList.querySelector(".board-form__text, .board-form__confirm .board-form__save")?.focus();
  };

  async function copyText(value) {
    if (navigator.clipboard?.writeText) {
      await navigator.clipboard.writeText(value);
      return;
    }
    const field = document.createElement("textarea");
    field.value = value;
    field.readOnly = true;
    field.style.position = "fixed";
    field.style.top = "0";
    field.style.left = "0";
    field.style.opacity = "0";
    document.body.append(field);
    let ok = false;
    try {
      field.focus({ preventScroll: true });
      field.select();
      ok = document.execCommand("copy");
    } finally {
      field.remove();
    }
    if (!ok) throw new Error("copy failed");
  }

  // One entry. A closed entry is its number, where it is and the first lines of the text. The open one has all of it, the replies and the actions.
  function entry(c) {
    const spot = review.spots.get(c.id);
    const open = review.selected === c.id;
    const item = make("li", "board-comment");
    item.dataset.status = c.status;
    if (spot.lost) item.dataset.lost = "true";
    if (open) item.setAttribute("aria-current", "true");

    const head = control("board-comment__head", "", () => select(open ? 0 : c.id, !open));
    head.setAttribute("aria-expanded", String(open));
    const spotText = spot.lost ? "Lost its place" : c.screen ? `${c.screen}, ${c.width}, ${c.theme}` : `On the board at ${c.x}, ${c.y}`;
    head.append(
      make("span", "board-comment__num ub-text-mono-s", String(c.id)),
      make("span", "board-comment__where ub-text-label-m", spot.flow?.title ?? c.flow),
      make("span", "board-comment__meta ub-text-mono-s", `${spotText}${c.status === "resolved" ? ", resolved" : ""}`),
      make("span", "board-comment__text ub-text-body-s", c.text),
    );
    item.append(head);
    if (!open) return item;

    const body = make("div", "board-comment__body");
    if (spot.lost) body.append(make("p", "board-comment__lost ub-text-body-s", spot.lost));
    if (c.target) body.append(make("p", "board-comment__target ub-text-mono-s", c.target_text ? `${c.target} "${c.target_text}"` : c.target));
    body.append(make("p", "board-comment__time ub-text-label-s", `reviewer, ${when(c.at)}`));
    if (c.replies.length) {
      const replies = make("ol", "board-comment__replies");
      for (const r of c.replies) {
        const li = make("li", "board-reply");
        li.dataset.by = r.by;
        li.append(make("p", "board-reply__by ub-text-label-s", `${r.by}, ${when(r.at)}`), make("p", "board-reply__text ub-text-body-s", r.text));
        replies.append(li);
      }
      body.append(replies);
    }
    const actions = make("div", "board-comment__actions");
    const act = (label, kind) => actions.append(control("board-comment__action ub-text-label-s", label, () => openForm(c, kind, kind === "edit" ? c.text : "")));
    if (review.save) {
      act("Reply", "reply");
      act(c.status === "open" ? "Resolve" : "Reopen", c.status === "open" ? "resolve" : "reopen");
      act("Edit", "edit");
      act("Delete", "delete");
    }
    const copy = control("board-comment__action ub-text-label-s", "Copy link", async () => {
      try {
        await copyText(`${location.origin}${location.pathname}#comment-${c.id}`);
        copy.textContent = "Copied";
      } catch {
        copy.textContent = "Not copied";
      }
      setTimeout(() => (copy.textContent = "Copy link"), 1500);
    });
    actions.append(copy);
    body.append(actions);
    if (review.form?.id === c.id && review.save) body.append(entryForm(c, review.form));
    item.append(body);
    return item;
  }

  // The form under an open entry. Each kind sends one operation.
  function entryForm(c, form) {
    const done = () => {
      review.form = null;
      render();
    };
    const keep = (value) => (form.text = value);
    const cancel = () => {
      review.form = null;
      renderList();
    };
    if (form.kind === "delete") {
      const confirm = make("form", "board-form board-form__confirm");
      const say = make("p", "board-form__error ub-text-label-s");
      say.setAttribute("role", "alert");
      say.hidden = true;
      const sure = make("button", "board-form__save ub-text-label-m", "Delete");
      sure.type = "submit";
      confirm.append(
        make("p", "ub-text-body-s", `Delete comment ${c.id}${c.replies.length ? ` and its ${c.replies.length} ${c.replies.length === 1 ? "reply" : "replies"}` : ""}? It cannot be undone.`),
        say,
      );
      const row = make("div", "board-form__row");
      row.append(sure, control("board-form__cancel ub-text-label-m", "Keep it", cancel));
      confirm.append(row);
      confirm.addEventListener("submit", async (e) => {
        e.preventDefault();
        if (review.busy) return;
        review.busy = true;
        sure.disabled = true;
        try {
          await send({ op: "delete", id: c.id });
          select(0);
        } catch (err) {
          say.textContent = err.message;
          say.hidden = false;
          sure.disabled = false;
        } finally {
          review.busy = false;
        }
      });
      return confirm;
    }
    const kinds = {
      reply: { hint: "Reply", label: "Reply", send: (t) => send({ op: "reply", id: c.id, text: t }) },
      resolve: { hint: "A note, if you want to leave one", label: "Resolve", optional: true, send: (t) => send({ op: "resolve", id: c.id, ...(t ? { text: t } : {}) }) },
      reopen: { hint: "A note, if you want to leave one", label: "Reopen", optional: true, send: (t) => send({ op: "reopen", id: c.id, ...(t ? { text: t } : {}) }) },
      edit: { hint: "The comment", label: "Save", send: (t) => send({ op: "edit", id: c.id, text: t }) },
    }[form.kind];
    return textForm({
      value: form.text, hint: kinds.hint,
      label: kinds.label,
      optional: kinds.optional, run: async (t) => {
        await kinds.send(t);
        done();
      },
      cancel,
      keep,
    }).form;
  }

  const shown = (c) => review.filter === "all" || c.status === review.filter || c.id === review.selected;
  function renderList() {
    commentsList.replaceChildren(...review.list.filter(shown).map(entry));
    for (const el of commentsFilters.children) el.setAttribute("aria-pressed", String(el.dataset.filter === review.filter));
    const none = review.list.length === 0 ? "No comments yet." : `No ${review.filter === "all" ? "" : `${review.filter} `}comments.`;
    commentsEmpty.textContent = commentsList.children.length ? "" : none;
    commentsEmpty.hidden = commentsList.children.length > 0;
    catchUp();
  }
  function render() {
    if (!review.list.some((c) => c.id === review.selected)) review.selected = 0; // the entry was deleted somewhere else
    review.spots = new Map(review.list.map((c) => [c.id, whereIs(c)]));
    for (const p of drawn) p.el.remove();
    drawn = review.list
      .filter((c) => !review.spots.get(c.id).lost)
      .map((c) => {
        const el = pin(String(c.id), `board-pin--${c.status}`, () => select(c.id));
        el.setAttribute("aria-label", `Comment ${c.id}, ${c.status}: ${c.text.slice(0, 60)}`);
        if (c.id === review.selected) el.dataset.selected = "true";
        return { id: c.id, el, spot: review.spots.get(c.id) };
      });
    if (composer) pinLayer.append(composer.pin.el); // the draft stays above the pins
    const open = review.list.filter((c) => c.status === "open").length;
    commentsCount.textContent = String(open);
    commentsToggle.setAttribute("aria-label", `Comments, ${open} open`);
    commentButton.disabled = review.save !== true;
    const hint =
      review.save === true ? "Add comments: press C, then click a screen (C or Esc leaves)" : review.save === false ? "Comments cannot be added on this server" : "Asking whether comments can be saved";
    commentButton.title = hint;
    commentButton.setAttribute("aria-label", hint);
    commentsNote.hidden = review.save !== false;
    commentsNote.textContent = review.save === false ? "These comments are read-only here. Run `unbuilt serve` on this folder to add or change them." : "";
    renderList();
    schedule();
  }

  // A comment's entry opens, and the pin is marked. A click on an entry also flies to its pin, and the number is in the address.
  function select(id, go = false) {
    if (!id && !review.selected) return;
    if (id && uiHidden()) setUiHidden(false);
    review.selected = id;
    review.form = null;
    try {
      history.replaceState(null, "", id ? `#comment-${id}` : `${location.pathname}${location.search}`);
    } catch {
      // an address that cannot change is no loss
    }
    if (id) {
      setCommentsOpen(true);
      if (crowded()) setOpen(false);
    }
    render();
    const spot = review.spots.get(id);
    if (go && spot && !spot.lost) {
      aim = flows.indexOf(spot.flow);
      fly(fitting(spot.fit()));
      // the pin is on the frame of one theme, and the frame of the other theme is what shows: show the one the pin is on
      if (!spot.shown()) document.getElementById(`theme-${spot.shows.theme}`)?.click();
    }
    commentsList.querySelector('[aria-current="true"]')?.scrollIntoView({ block: "nearest" });
  }
  const fromAddress = () => {
    const found = /^#comment-(\d+)$/.exec(location.hash);
    return found ? review.list.find((c) => c.id === Number(found[1])) : undefined;
  };

  // The theme in force decides which frame of a pair shows, and a pin shows with its frame. No view moved, so the board is asked to draw.
  // The theme a person picked goes with them to the next board. board.js keeps no store, so the address carries it: the links of the
  // picker name the theme, as in day.html#theme-dark, and a board that opens at such an address checks that theme and drops the name.
  const themeRadios = [...document.querySelectorAll('input[name="theme"]')];
  const askedTheme = themeRadios.find((radio) => `#${radio.id}` === location.hash);
  if (askedTheme) {
    askedTheme.checked = true;
    history.replaceState(null, "", `${location.pathname}${location.search}`);
  }
  const carryTheme = () => {
    const picked = themeRadios.find((radio) => radio.checked && radio.id !== "theme-system");
    for (const link of boardLinks) link.hash = picked ? picked.id : "";
  };
  carryTheme();
  for (const radio of themeRadios) {
    radio.addEventListener("change", () => {
      carryTheme();
      schedule();
      reveal();
    });
  }
  matchMedia("(prefers-color-scheme: dark)").addEventListener("change", () => {
    schedule();
    reveal();
  });
  addEventListener("resize", schedule);
  addEventListener("load", schedule);
  // The list is read again when its file changes, as when an agent answers, and when the reviewer comes back to the window. A form that is
  // open is not touched: its text, its entry and its pin stay as they are, and the list catches up when the form closes or is saved.
  async function reread() {
    if (!commentable) return;
    if (review.busy || review.form || composer) {
      behind = true;
      return;
    }
    behind = false;
    const found = await readFile();
    if (!found) return;
    if (review.busy || review.form || composer) {
      behind = true;
      return;
    }
    if (JSON.stringify(found) === JSON.stringify(review.list)) return;
    review.list = found;
    render();
  }
  function catchUp() {
    if (behind && !review.busy && !review.form && !composer) reread();
  }
  addEventListener("focus", () => {
    if (review.list.length) reread();
  });

  // A change to a file of the folder, as `unbuilt serve` announces it. The page script dispatches it on the window, and reloads the page
  // unless this listener cancels it. It cancels it when it has done the work of every path itself, so that a change to a screen draws that
  // screen's frames again and leaves the view where it is. The board's own page and script, and a change that is not known, reload it.
  const NOTES = /\.(jsonl?|md|toml|txt)$/i; // files that no page draws
  const PAGE = /\.html?$/i;
  const COPY = 8000; // milliseconds that the copy of a frame has to load before it is given up
  const root = location.pathname.replace(/[^/]*\/[^/]*$/, ""); // the product's folder, as an address that has a slash at each end
  const here = plain(location.pathname);
  const screens = flows.flatMap((flow) => flow.frames.flatMap((frame) => frame.screens));
  let epoch = 0;

  // The height of a frame. The height that an author writes is the height of the window that the frame stands for, and the frame is never
  // shorter. A screen whose page is taller than that window would scroll inside its frame, so the frame grows to its page. The script reads
  // the iframe's document to know the page, which it can for a page of the server that serves the board and for no other. A page of another
  // origin, or a file of the disk, is left at the height that was written.
  const marks = flows.flatMap((flow) => [flow.head, ...flow.frames.map((frame) => frame.figure)]);

  // The page in an iframe that has loaded and has a layout, or null: it is still loading, its theme is not in force, or it cannot be read.
  function pageOf(iframe) {
    try {
      const doc = iframe.contentDocument;
      return doc && doc.readyState === "complete" && doc.location.href !== "about:blank" && iframe.offsetParent !== null ? doc : null;
    } catch {
      return null;
    }
  }
  const sized = (screen) => screen.sized !== null && screen.sized === screen.iframe.contentDocument;

  // The page is measured with the iframe at the height that was written, so that a page that fills its window, with a body of 100vh, answers
  // with the window and does not chase the frame. A scrollbar that the page needs takes width from its window and may make lines wrap that
  // do not wrap once the frame is tall enough, so the first pass turns the scrollbar off and measures the page as the frame will show it. A
  // browser that ignores that measures the page with its scrollbar, and the frame is then taller than its page, and never shorter. A frame
  // that has grown is looked at once more at its new height, and grows again if its page is still taller. That is the last pass for a load.
  function fit(screen) {
    const { iframe } = screen;
    const doc = pageOf(iframe);
    const least = Number(iframe.getAttribute("height"));
    if (!doc || screen.sized === doc) return;
    screen.sized = doc;
    if (!(least > 0)) return; // a height that is not a number of pixels is not a window to grow from
    const page = () => doc.scrollingElement?.scrollHeight ?? 0;
    const scrolling = iframe.getAttribute("scrolling");
    iframe.style.removeProperty("height");
    iframe.setAttribute("scrolling", "no");
    const first = page();
    if (scrolling === null) iframe.removeAttribute("scrolling");
    else iframe.setAttribute("scrolling", scrolling);
    if (first <= least) return;
    iframe.style.height = `${first}px`;
    const second = page();
    if (second > first) iframe.style.height = `${second}px`;
  }

  // The two iframes of a frame are one window in two themes. The one that cannot be measured yet, because its theme is not in force, stands
  // at the height of the other until it can, so that a switch of theme does not move the board.
  function lend(frame) {
    const from = frame.screens.find(sized);
    if (!from) return;
    for (const to of frame.screens) if (!sized(to)) to.iframe.style.height = from.iframe.style.height;
  }

  // A change to the layout under the view, as a frame that grows is, must not move what a person looks at. The place under the middle of
  // the free window is held to the nearest head or frame, and whatever shifts that element pans the view the other way. It does not matter
  // whether the frame that grew is in a line above that element, or in its own line, where it makes the line taller and moves the lines
  // below it, as the element is read in both directions. A view that rests at a fit is fitted again to what it fitted, so that a state stays
  // whole in the window while its frames load. Only the heads and the frames are read, and only when a frame has changed.
  function steady(change) {
    const a = free();
    const m = toWorld({ x: a.left + a.width / 2, y: a.height / 2 });
    const gap = (el) => Math.hypot(Math.max(el.offsetLeft - m.x, 0, m.x - el.offsetLeft - el.offsetWidth), Math.max(el.offsetTop - m.y, 0, m.y - el.offsetTop - el.offsetHeight));
    let held = null;
    let least = Infinity;
    if (!view.fit) {
      for (const el of marks) {
        const d = gap(el);
        if (d < least) [held, least] = [el, d];
      }
    }
    const [left, top] = held ? [held.offsetLeft, held.offsetTop] : [0, 0];
    change();
    if (view.fit) {
      const to = fitting(bounds(view.fit.els));
      const now = flight ? flight.to : view;
      if (Math.abs(to.x - now.x) + Math.abs(to.y - now.y) + Math.abs(to.zoom - now.zoom) > 0.01) fly(to);
    } else if (held && (held.offsetLeft !== left || held.offsetTop !== top)) {
      const [dx, dy] = [(held.offsetLeft - left) * view.zoom, (held.offsetTop - top) * view.zoom];
      view.x -= dx;
      view.y -= dy;
      if (press) [press.vx, press.vy] = [press.vx - dx, press.vy - dy]; // a drag goes on from where the view was when it began
      schedule();
    }
  }

  // The size that a person reads is the one the frame has now, in its caption and in the list of screens. The markup keeps what the author
  // wrote, and the frame shows that again while it stands at the height that was written.
  function label(frame) {
    const screen = frame.screens.find((s) => s.iframe.offsetParent !== null) ?? frame.screens[0];
    if (!screen) return;
    const height = screen.iframe.offsetHeight;
    const words = height === Number(screen.iframe.getAttribute("height")) || !screen.width ? frame.size : `${screen.width} x ${height}`;
    for (const el of [frame.sizeEl, frame.listed]) if (el && el.textContent !== words) el.textContent = words;
  }

  // The screens in the list that can be measured and have not been, measured in one change to the layout.
  function settle(list) {
    const todo = list.filter((screen) => {
      const doc = pageOf(screen.iframe);
      return doc && screen.sized !== doc;
    });
    if (!todo.length) return;
    const frames = [...new Set(todo.map((screen) => screen.frame))];
    steady(() => {
      todo.forEach(fit);
      frames.forEach(lend);
    });
    frames.forEach(label);
  }
  // A frame whose theme was not in force has no layout to measure, so it is measured when it first shows. The theme that shows may have
  // another size, so each frame says its size again.
  function reveal() {
    settle(screens);
    flows.forEach((flow) => flow.frames.forEach(label));
  }
  const watch = (screen, iframe) =>
    iframe.addEventListener("load", () => {
      if (screen.iframe === iframe) settle([screen]);
    });
  screens.forEach((screen) => watch(screen, screen.iframe));

  // A frame is drawn again by a copy of its iframe that loads out of sight, beside the old one. The copy shows and the old one goes when it
  // has loaded, so the old drawing stays until the new one is ready and the frame does not flash. The copy has the old one's attributes,
  // and with them its pin.
  function redraw(screen) {
    const old = screen.iframe;
    screen.copy?.remove();
    screen.copy = null;
    if (!old.isConnected) return;
    let started = true;
    try {
      started = old.contentWindow.location.href !== "about:blank";
    } catch {
      // a screen of another origin has started
    }
    if (!started) {
      old.src = old.getAttribute("src"); // not yet near the view, or still on its way: it starts again from the file as it is now
      return;
    }
    const [style, loading] = [old.getAttribute("style"), old.getAttribute("loading")];
    const copy = old.cloneNode(false);
    copy.loading = "eager"; // it is not near the view, or its theme is not in force, and it must load anyway
    Object.assign(copy.style, { position: "absolute", visibility: "hidden" });
    watch(screen, copy);
    copy.addEventListener(
      "load",
      () => {
        if (screen.copy !== copy) return;
        screen.copy = null;
        // the page of the copy may be taller or shorter than the old one was, and the frame takes the height of the new page in this one change
        steady(() => {
          for (const [name, value] of [["style", style], ["loading", loading]]) {
            if (value === null) copy.removeAttribute(name);
            else copy.setAttribute(name, value);
          }
          const focused = document.activeElement === old;
          old.remove(); // the copy is not moved: an iframe that moves in the page loads again
          screen.iframe = copy;
          if (focused) copy.focus();
          fit(screen);
          lend(screen.frame);
        });
        label(screen.frame);
        schedule();
      },
      { once: true },
    );
    screen.copy = copy;
    old.after(copy);
    setTimeout(() => {
      if (screen.copy !== copy) return;
      copy.remove();
      screen.copy = null;
    }, COPY);
  }

  // The board's own stylesheets are asked for again by new links to the same files, and a new link replaces the old when it has loaded.
  function restyle() {
    epoch += 1;
    document.querySelectorAll('link[data-fresh="loading"]').forEach((link) => link.remove());
    for (const old of document.querySelectorAll('link[rel~="stylesheet"][href]')) {
      const address = new URL(old.href);
      address.searchParams.set("r", String(epoch));
      const fresh = old.cloneNode(false);
      fresh.href = address.href;
      fresh.dataset.fresh = "loading";
      fresh.addEventListener("load", () => {
        old.remove();
        delete fresh.dataset.fresh;
        schedule();
      }, { once: true });
      fresh.addEventListener("error", () => fresh.remove(), { once: true });
      old.after(fresh);
    }
  }

  addEventListener("unbuilt:change", (e) => {
    const paths = e.detail?.paths;
    if (e.detail?.stale || !Array.isArray(paths)) return;
    const changed = new Set();
    let everything = false;
    let comments = false;
    for (const path of paths) {
      const address = `/${path}`;
      if (address === here || address === `${root}board.js`) return;
      const drawn = screens.filter((screen) => screen.path === address);
      drawn.forEach((screen) => changed.add(screen));
      if (drawn.length || PAGE.test(address)) continue; // a page that this board does not draw is no concern of it
      if (commentable && address === `${root}comments/${boardName}.jsonl`) comments = true;
      else if (address.startsWith(root) && !NOTES.test(address)) everything = true; // a stylesheet, or a file that one draws from
    }
    if (everything) screens.forEach(redraw);
    else changed.forEach(redraw);
    if (everything) restyle();
    if (comments) reread();
    e.preventDefault();
  });

  async function startComments() {
    setCommentsOpen(false);
    board.append(pinLayer, commentsPanel);
    render();
    if (!commentable) {
      review.save = false;
      return render();
    }
    const [answer, read] = await Promise.all([probe(), readFile()]);
    const found = read ?? [];
    review.save = answer !== null;
    for (const key of Object.keys(review.limits)) {
      if (Number.isInteger(answer?.limits?.[key])) review.limits[key] = answer.limits[key];
    }
    review.list = found;
    const wanted = fromAddress();
    if (wanted) return select(wanted.id, true);
    render();
    if (found.some((c) => c.status === "open") && box().width >= ROOM) setCommentsOpen(true);
  }

  // Start with the flow that the address names, fitted. With none, start at the top of the board as wide as the window
  // shows it, and no smaller than 50%, which keeps the first flow readable.
  board.prepend(panel); // before the canvas, so that Tab reaches the picker and the lists before the many stops inside the frames
  board.append(bar, restoreButton);
  board.dataset.canvas = "";
  setOpen(box().width >= 720);
  const first = place();
  if (first) Object.assign(view, fitting(first.rect()));
  else {
    const a = free();
    const zoom = clamp(a.width / canvas.offsetWidth, 0.5, 1);
    Object.assign(view, { x: a.left + Math.max(0, (a.width - canvas.offsetWidth * zoom) / 2), y: 0, zoom });
  }
  apply();
  settle(screens);
  startComments();
}
