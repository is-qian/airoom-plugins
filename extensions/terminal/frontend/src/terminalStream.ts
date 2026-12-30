// The host sends a rolling window, so only feed new bytes to the stateful parser.
export function outputDelta(previous: string, current: string): string | null {
  if (current.startsWith(previous)) return current.slice(previous.length);
  if (current.length < 65536) return null;

  // KMP keeps suffix/prefix matching linear even for repeated progress lines.
  const prefix = new Uint32Array(current.length);
  let matched = 0;
  for (let i = 1; i < current.length; i++) {
    while (matched && current[matched] !== current[i]) matched = prefix[matched - 1];
    if (current[matched] === current[i]) matched++;
    prefix[i] = matched;
  }

  matched = 0;
  for (let i = 0; i < previous.length; i++) {
    while (matched && current[matched] !== previous[i]) matched = prefix[matched - 1];
    if (current[matched] === previous[i]) matched++;
  }
  return matched ? current.slice(matched) : null;
}

// Serialize writes across IPC and combine keystrokes while a request is in flight.
export function inputQueue(write: (data: string) => Promise<void>, fail: (err: unknown) => void) {
  let pending = '';
  let writing = false;
  let closed = false;

  async function send(data: string) {
    if (closed) return;
    pending += data;
    if (writing) return;
    writing = true;
    try {
      while (pending && !closed) {
        const next = pending;
        pending = '';
        await write(next);
      }
    } catch (err) {
      pending = '';
      if (!closed) fail(err);
    } finally {
      writing = false;
    }
  }

  return {
    send,
    dispose() {
      closed = true;
      pending = '';
    },
  };
}
