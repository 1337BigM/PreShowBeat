// Connexion WebSocket au serveur local, avec reconnexion progressive.

import type { ServerMsg } from "./protocol.ts";

export interface Handlers {
  onMessage(msg: ServerMsg): void;
  onOpen(): void;
  onClose(): void;
}

/** 1 s, 2 s, 4 s, puis 5 s au maximum. */
export function nextDelayMs(attempt: number): number {
  return Math.min(1000 * 2 ** attempt, 5000);
}

/** Se connecte et se reconnecte jusqu'à l'arrêt ; renvoie la fonction d'arrêt. */
export function connect(url: string, handlers: Handlers, role: "overlay" | "preview"): () => void {
  let attempt = 0;
  let stopped = false;
  let socket: WebSocket | null = null;
  let timer: ReturnType<typeof setTimeout> | undefined;

  const open = () => {
    socket = new WebSocket(url);
    socket.onopen = () => {
      attempt = 0;
      socket?.send(JSON.stringify({ type: "hello", role }));
      handlers.onOpen();
    };
    socket.onmessage = (ev) => {
      try {
        handlers.onMessage(JSON.parse(String(ev.data)) as ServerMsg);
      } catch {
        // Message illisible : ignoré.
      }
    };
    socket.onclose = () => {
      handlers.onClose();
      if (!stopped) timer = setTimeout(open, nextDelayMs(attempt++));
    };
  };
  open();

  return () => {
    stopped = true;
    clearTimeout(timer);
    socket?.close();
  };
}
