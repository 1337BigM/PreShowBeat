import { test } from "node:test";
import assert from "node:assert/strict";
import { connect, nextDelayMs, roleFromSearch } from "./connection.ts";

test("roleFromSearch : ?preview=1 s'annonce comme aperçu", () => {
  assert.equal(roleFromSearch("?preview=1"), "preview");
  assert.equal(roleFromSearch("?a=b&preview=1"), "preview");
  assert.equal(roleFromSearch(""), "overlay");
  assert.equal(roleFromSearch("?preview=0"), "overlay");
  assert.equal(roleFromSearch("?preview"), "overlay");
});

test("backoff 1 s, 2 s, 4 s puis plafond 5 s", () => {
  assert.deepEqual([0, 1, 2, 3, 9].map(nextDelayMs), [1000, 2000, 4000, 5000, 5000]);
});

/** WebSocket factice : les événements sont déclenchés à la main. */
class FakeSocket {
  static all: FakeSocket[] = [];
  onopen: (() => void) | null = null;
  onclose: (() => void) | null = null;
  onmessage: ((ev: { data: string }) => void) | null = null;
  readonly url: string;
  constructor(url: string) {
    this.url = url;
    FakeSocket.all.push(this);
  }
  send(): void {}
  close(): void {}
}

test("après l'arrêt, l'ancien socket n'a plus d'effet", () => {
  (globalThis as unknown as { WebSocket: unknown }).WebSocket = FakeSocket;
  let closes = 0;
  let messages = 0;
  const stop = connect(
    "ws://127.0.0.1:1/ws",
    { onMessage: () => messages++, onOpen: () => {}, onClose: () => closes++ },
    "preview",
  );
  const old = FakeSocket.all[0]!;
  old.onopen?.();
  stop();
  // Fermeture et message tardifs de l'ancien socket (pause puis reprise de l'aperçu).
  old.onmessage?.({ data: '{"type":"drop","t":0,"intensity":1}' });
  old.onclose?.();
  assert.equal(messages, 0);
  assert.equal(closes, 0);
  assert.equal(FakeSocket.all.length, 1, "aucune reconnexion");
});
