/**
 * `@tauri-apps/api/core` in the demo build (see vite-plugin-demo.ts): the
 * same module, whose `invoke` answers from the in-browser backend the
 * commands it knows. Every other command goes to the real `invoke`, which in
 * a browser rejects, as it does in the plain web build.
 */
import { invoke as tauriInvoke, type InvokeArgs, type InvokeOptions } from "@tauri-apps/api/core";

export * from "@tauri-apps/api/core";

// eslint-disable-next-line @typescript-eslint/no-explicit-any -- each command has its own arguments
export type DemoHandler = (args: any, headers?: any) => unknown;

let backend: Record<string, DemoHandler> = {};

export function setDemoBackend(handlers: Record<string, DemoHandler>): void {
  backend = handlers;
}

export async function invoke<T>(cmd: string, args?: InvokeArgs, options?: InvokeOptions): Promise<T> {
  const handler = backend[cmd];
  if (handler) return (await handler(args ?? {}, Object.fromEntries(new Headers(options?.headers)))) as T;
  return tauriInvoke<T>(cmd, args, options);
}

/**
 * A channel the backend calls directly: the real one registers a callback
 * with Tauri when it is created, and there is no Tauri here.
 */
export class Channel<T = unknown> {
  onmessage: (response: T) => void;

  constructor(onmessage?: (response: T) => void) {
    this.onmessage = onmessage ?? (() => {});
  }
}
