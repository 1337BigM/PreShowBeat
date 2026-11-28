// Connexion WebSocket au serveur local, avec reconnexion progressive.

import type { ServerMsg } from "./protocol.ts";

export interface Handlers {
  onMessage(msg: ServerMsg): void;
  onOpen(): void;
  onClose(): void;
}

/** Rôle annoncé au serveur : `?preview=1` est un aperçu, pas un client OBS. */
export function roleFromSearch(search: string): "overlay" | "preview" {
  return new URLSearchParams(search).get("preview") === "1" ? "preview" : "overlay";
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
      // Après l'arrêt, un message tardif de l'ancien socket est ignoré.
      if (stopped) return;
      try {
        handlers.onMessage(JSON.parse(String(ev.data)) as ServerMsg);
      } catch {
        // Message illisible : ignoré.
      }
    };
    socket.onclose = () => {
      // Fermeture voulue par l'appelant : il a déjà pris l'arrêt en compte, et une
      // fermeture tardive ne doit pas toucher à une connexion plus récente.
      if (stopped) return;
      handlers.onClose();
      timer = setTimeout(open, nextDelayMs(attempt++));
    };
  };
  open();

  return () => {
    stopped = true;
    clearTimeout(timer);
    socket?.close();
  };
}
