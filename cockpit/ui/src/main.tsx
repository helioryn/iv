import React from "react";
import ReactDOM from "react-dom/client";
import { App } from "./App";

declare global {
  interface Window {
    __IV_TOKEN__?: string;
  }
}

ReactDOM.createRoot(document.getElementById("root")!).render(
  <React.StrictMode>
    <App />
  </React.StrictMode>
);