// A clock outside the page: browsers hold back the timers of a page in the
// background, Chrome to once a minute, but not those of a worker.

// @req FR-075, FR-210
self.onmessage = (event: MessageEvent<number>) => {
  setInterval(() => self.postMessage(null), event.data);
};

export {};
