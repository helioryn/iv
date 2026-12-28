const KEY = "iv-token";

/** Move the per-launch token from the URL fragment into `window.__IV_TOKEN__`. */
export function takeLaunchToken(win: Window = window): void {
  const params = new URLSearchParams(win.location.hash.slice(1));
  const fromHash = params.get("token");
  if (fromHash) {
    const { pathname, search } = win.location;
    win.history.replaceState(win.history.state, "", pathname + search);
  }
  try {
    if (fromHash) win.sessionStorage.setItem(KEY, fromHash);
    const stored = fromHash || win.sessionStorage.getItem(KEY);
    if (stored && !win.__IV_TOKEN__) win.__IV_TOKEN__ = stored;
  } catch {
    if (fromHash && !win.__IV_TOKEN__) win.__IV_TOKEN__ = fromHash;
  }
}
