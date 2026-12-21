import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
export async function call<T>(name: string, args?: Record<string, unknown>): Promise<T> {
  return invoke<T>(name, args);
}
export async function subscribe<T>(name: string, handler: (item: T) => void): Promise<UnlistenFn> {
  return listen<T>(name, event => handler(event.payload));
}
export function errorText(e: unknown): string {return e instanceof Error ? e.message : String(e)}
