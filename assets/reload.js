// Added by `unbuilt serve` to every HTML page it sends, so a page that is open shows a change to the design folder. The file on disk never
// holds it, and `unbuilt check` never sees it. It is only the transport. It listens to the server's stream of changes and announces each
// one on the window as a cancelable unbuilt:change event, whose detail is { paths, stale }: the changed paths, from the design folder with
// a slash between the names, and whether the page missed changes it was not told of. A script of the page that can show a change without
// a reload, as board.js does for a board, calls preventDefault(). If none does, the page reloads when a changed file is its own or could
// style it, and always when it is stale.
(() => {
  "use strict";
  const STREAM = "/__changes";
  const RETRY = 30000; // milliseconds before a stream that the server refused is asked for again
  const NOTES = /\.(jsonl?|md|toml|txt)$/i; // files that no page draws
  // The id of the last change that this page knows of: the last one before the server sent the page, and then the last one it was told
  // of. The page listens some time after it was sent, so it names this id when it asks for the stream, and the stream starts with what
  // changed after it.
  let known = document.currentScript?.dataset.since ?? "";

  // A screen that a board frames is the board's to refresh, so it listens to nothing.
  try {
    if (window.parent !== window && window.parent.document.querySelector(".board")) return;
  } catch {
    // a page framed by another site is not framed by a board
  }

  let own = "";
  try {
    own = decodeURIComponent(location.pathname).slice(1);
  } catch {
    own = location.pathname.slice(1);
  }
  if (own === "" || own.endsWith("/")) own += "index.html";
  const matters = (paths) => paths.some((path) => path === own || (!/\.html?$/i.test(path) && !NOTES.test(path)));

  const channel = typeof BroadcastChannel === "function" ? new BroadcastChannel("unbuilt:change") : null;
  function announce(detail) {
    const event = new CustomEvent("unbuilt:change", { cancelable: true, detail });
    if (dispatchEvent(event) && (detail.stale || matters(detail.paths))) location.reload();
  }
  if (channel) {
    channel.onmessage = (message) => {
      const { paths, stale, id } = message.data ?? {};
      if (typeof id === "string") known = id;
      if (Array.isArray(paths)) announce({ paths, stale: stale === true });
    };
  }
  const tell = (detail) => {
    channel?.postMessage({ ...detail, id: known });
    announce(detail);
  };

  // The stream. A browser keeps few connections to one server, six for HTTP/1.1, and a stream holds one for as long as it is open, so
  // pages would use them all and then nothing else would load. One page of the browser holds the stream and tells the others over a
  // channel, and the others wait on a lock that the page releases when it goes away, as when it is closed or reloaded. A stream that
  // breaks is asked for again by the browser, which names the last event it had, and the server tells what came since or that it cannot.
  function listen() {
    const connect = () => {
      const source = new EventSource(known ? `${STREAM}?since=${encodeURIComponent(known)}` : STREAM);
      source.onmessage = (message) => {
        try {
          const { paths, stale } = JSON.parse(message.data);
          if (!Array.isArray(paths)) return;
          known = message.lastEventId || known;
          tell({ paths, stale: stale === true });
        } catch {
          // an event that is not one of ours says nothing
        }
      };
      source.onerror = () => {
        if (source.readyState === EventSource.CLOSED) setTimeout(connect, RETRY);
      };
    };
    connect();
  }
  if (navigator.locks) {
    navigator.locks.request("unbuilt:stream", () => {
      listen();
      return new Promise(() => {});
    });
  } else {
    listen();
  }
})();
