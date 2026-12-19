/** 消息区 iframe 控制器：等待 ready 后按序调用 window.verba.*，并把 bridge 事件回传。 */
export type BridgeEvent = { type: string; [k: string]: unknown };

export class Transcript {
  iframe: HTMLIFrameElement | undefined;
  ready = false;
  private queue: Array<() => void> = [];
  onEvent: (e: BridgeEvent) => void = () => {};

  attach(el: HTMLIFrameElement) {
    this.iframe = el;
    window.addEventListener("message", this.handle);
  }

  detach() {
    window.removeEventListener("message", this.handle);
    this.iframe = undefined;
    this.ready = false;
  }

  private handle = (ev: MessageEvent) => {
    const d = ev.data as { __verba?: boolean; type?: string };
    if (!d || !d.__verba) return;
    if (d.type === "ready") {
      this.ready = true;
      const pending = this.queue;
      this.queue = [];
      pending.forEach((f) => f());
    }
    this.onEvent(d as BridgeEvent);
  };

  call(fn: string, ...args: unknown[]) {
    const run = () => {
      const win = this.iframe?.contentWindow as unknown as {
        verba?: Record<string, (...a: unknown[]) => void>;
      };
      win?.verba?.[fn]?.(...args);
    };
    if (this.ready) run();
    else this.queue.push(run);
  }

  setAll(html: string) {
    this.call("setAll", html);
  }
  upsert(id: string, html: string) {
    this.call("upsert", id, html);
  }
  streamBegin(id: string, head: string, placeholder: string) {
    this.call("streamBegin", id, head, placeholder);
  }
  streamTail(id: string, text: string) {
    this.call("streamTail", id, text);
  }
  streamRender(id: string, html: string) {
    this.call("streamRender", id, html);
  }
  streamReasoning(id: string, text: string) {
    this.call("streamReasoning", id, text);
  }
  streamFinalize(id: string, html: string) {
    this.call("streamFinalize", id, html);
  }
  streamStatus(id: string, text: string | null) {
    this.call("streamStatus", id, text ?? "");
  }
  setStrings(s: { toBottom: string; copied: string }) {
    this.call("setStrings", s);
  }
  setVars(css: string) {
    this.call("setVars", css);
  }
}
