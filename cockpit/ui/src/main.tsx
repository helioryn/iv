import React from "react";
import ReactDOM from "react-dom/client";
import { App } from "./App";
import { takeLaunchToken } from "./launch";

declare global {
  interface Window {
    __IV_TOKEN__?: string;
  }
}

takeLaunchToken();

ReactDOM.createRoot(document.getElementById("root")!).render(
  <React.StrictMode>
    <App />
  </React.StrictMode>
);