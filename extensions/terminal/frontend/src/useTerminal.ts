import { useLayoutEffect, useRef } from 'react';
import { FitAddon } from '@xterm/addon-fit';
import { Terminal } from '@xterm/xterm';
import '@xterm/xterm/css/xterm.css';
import type { PluginSession } from '@airoom/sdk/workspace';
import { letterSpacing, type Spacing } from './terminalSpacing';
import { inputQueue, outputDelta } from './terminalStream';

export function useTerminal(
  session: PluginSession,
  workspaceId: string,
  running: boolean,
  output: string,
  spacing: Spacing,
  setError: (message: string | null) => void,
) {
  const screenRef = useRef<HTMLDivElement>(null);
  const terminalRef = useRef<Terminal | null>(null);
  const resizeRef = useRef<(() => void) | null>(null);
  const spacingRef = useRef(spacing);
  const previous = useRef('');
  const replaying = useRef(false);

  useLayoutEffect(() => {
    const screen = screenRef.current!;
    const terminal = new Terminal({
      disableStdin: true,
      cursorBlink: true,
      cursorInactiveStyle: 'outline',
      fontFamily: '"Ubuntu Sans Mono", "DejaVu Sans Mono", Menlo, Consolas, monospace',
      fontSize: 13,
      lineHeight: 1.25,
      scrollback: 3000,
      theme: {
        background: '#020617',
        foreground: '#e2e8f0',
        cursor: '#7dd3fc',
        cursorAccent: '#020617',
        selectionBackground: '#334155',
      },
    });
    const fit = new FitAddon();
    terminal.loadAddon(fit);
    terminal.open(screen);
    terminal.attachCustomKeyEventHandler((event) => {
      if (!event.ctrlKey || event.altKey || event.metaKey) return true;
      const key = event.key.toLowerCase();
      return key !== 'v' && !(key === 'c' && terminal.hasSelection());
    });
    const grid = screen.querySelector<HTMLElement>('.xterm-screen');
    const resize = () => {
      if (!screen.clientWidth || !screen.clientHeight) return;
      if (grid) {
        const current = terminal.options.letterSpacing ?? 0;
        const width = grid.getBoundingClientRect().width / terminal.cols;
        const next = letterSpacing(spacingRef.current, width, current, window.devicePixelRatio);
        if (next !== current) terminal.options.letterSpacing = next;
      }
      fit.fit();
    };
    resizeRef.current = resize;
    resize();
    const observer = new ResizeObserver(resize);
    observer.observe(screen);
    window.addEventListener('resize', resize);
    terminalRef.current = terminal;
    previous.current = output;
    replaying.current = !!output;
    // Replaying a saved cursor query must not send a reply into the live shell.
    if (output) terminal.write(output, () => {
      if (terminalRef.current === terminal) replaying.current = false;
    });
    setError(null);
    return () => {
      observer.disconnect();
      window.removeEventListener('resize', resize);
      resizeRef.current = null;
      terminalRef.current = null;
      terminal.dispose();
    };
  }, [workspaceId]);

  useLayoutEffect(() => {
    spacingRef.current = spacing;
    resizeRef.current?.();
  }, [spacing]);

  useLayoutEffect(() => {
    const terminal = terminalRef.current!;
    const delta = outputDelta(previous.current, output);
    previous.current = output;
    if (delta === null) {
      if (!output) {
        terminal.clear();
        return;
      }
      terminal.reset();
    }
    if (delta !== '') terminal.write(delta ?? output);
  }, [workspaceId, output]);

  useLayoutEffect(() => {
    const terminal = terminalRef.current!;
    if (!running) return;
    const queue = inputQueue(
      (data) => session.request<void>('write', data),
      (err) => setError(String(err)),
    );
    const input = terminal.onData((data) => {
      if (replaying.current) return;
      setError(null);
      void queue.send(data);
    });
    terminal.options.disableStdin = false;
    terminal.focus();

    let timer: ReturnType<typeof setTimeout>;
    const resize = () => {
      clearTimeout(timer);
      timer = setTimeout(() => {
        void session.request<void>('resize', terminal.cols, terminal.rows).catch(() => {});
      }, 100);
    };
    const listener = terminal.onResize(resize);
    resize();
    return () => {
      clearTimeout(timer);
      listener.dispose();
      input.dispose();
      queue.dispose();
      terminal.options.disableStdin = true;
    };
  }, [session, workspaceId, running]);

  return { screenRef, terminalRef };
}
