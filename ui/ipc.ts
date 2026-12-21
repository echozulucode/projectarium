import { invoke as tauriInvoke, type InvokeArgs } from "@tauri-apps/api/core";

type Next = (cmd: string, args?: InvokeArgs) => Promise<unknown>;
type Hook = (cmd: string, args: InvokeArgs | undefined, next: Next) => Promise<unknown>;

// Every backend call goes through here. Verification walks may install
// `window.__paInvokeHook` in their disposable WebView to count or delay
// calls; the app never sets it.
export function invoke<T>(cmd: string, args?: InvokeArgs): Promise<T> {
  const hook = (window as { __paInvokeHook?: Hook }).__paInvokeHook;
  return (hook ? hook(cmd, args, tauriInvoke) : tauriInvoke(cmd, args)) as Promise<T>;
}
