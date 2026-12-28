import React, { useEffect, useState } from "react";
import ReactDOM from "react-dom/client";
import { App } from "./App";
import { initLaunch, watchLaunch } from "./launch";

declare global {
  interface Window {
    __IV_TOKEN__?: string;
  }
}

function Root({ launched }: { launched: boolean }) {
  const [ok, setOk] = useState(launched);
  const [generation, setGeneration] = useState(0);
  useEffect(
    () =>
      watchLaunch((next) => {
        setOk(next);
        if (next) setGeneration((g) => g + 1);
      }),
    []
  );
  return (
    <>
      {!ok && (
        <div role="alert" style={{ padding: 12, color: "#b91c1c", fontFamily: "sans-serif" }}>
          This launch link is invalid or expired. Request a new one from iv-cockpitd.
        </div>
      )}
      <App key={generation} />
    </>
  );
}

void initLaunch()
  .catch(() => false)
  .then((launched) => {
  ReactDOM.createRoot(document.getElementById("root")!).render(
    <React.StrictMode>
      <Root launched={launched} />
    </React.StrictMode>
  );
});
