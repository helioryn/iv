const KEY = "iv-token";

function storedToken(): string | null {
  try {
    return window.sessionStorage.getItem(KEY);
  } catch {
    return null;
  }
}

function setToken(token: string) {
  window.__IV_TOKEN__ = token;
  try {
    window.sessionStorage.setItem(KEY, token);
  } catch {
    /* the token lasts for this page only */
  }
}

/**
 * Exchange a one-time `#launch=` code for the per-launch token. The fragment is removed from
 * the address bar right away. Returns false when a code was present but could not be used.
 */
export async function takeLaunchCode(): Promise<boolean> {
  const match = /^#launch=([\w-]+)$/.exec(window.location.hash);
  if (!match) return true;
  window.history.replaceState(null, "", window.location.pathname + window.location.search);
  try {
    const res = await fetch("/api/launch", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ code: match[1] }),
    });
    if (!res.ok) return false;
    const data = await res.json();
    if (typeof data.token !== "string" || !data.token) return false;
    setToken(data.token);
    return true;
  } catch {
    return false;
  }
}

/** Restore the token for this tab, keeping a token the host already injected. */
export async function initLaunch(): Promise<boolean> {
  const saved = storedToken();
  if (!window.__IV_TOKEN__ && saved) window.__IV_TOKEN__ = saved;
  return takeLaunchCode();
}

/** Handle a launch link pasted into a tab that is already open. */
export function watchLaunch(onChange: (ok: boolean) => void): () => void {
  const handler = () => {
    if (!window.location.hash.startsWith("#launch=")) return;
    void takeLaunchCode().then(onChange);
  };
  window.addEventListener("hashchange", handler);
  return () => window.removeEventListener("hashchange", handler);
}
