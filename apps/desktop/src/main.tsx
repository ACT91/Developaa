import { StrictMode } from "react";
import { createRoot } from "react-dom/client";

import "@fontsource/inter/latin-400.css";
import "@fontsource/inter/latin-500.css";
import "@fontsource/inter/latin-600.css";
import "@fontsource/jetbrains-mono/latin-400.css";
import "@fontsource/jetbrains-mono/latin-500.css";

import App from "./App";
import "./styles.css";
import { applyTheme, getInitialTheme } from "./lib/theme";
import { DevelopaaProvider } from "./state/DevelopaaProvider";

applyTheme(getInitialTheme(), false);

const root = document.getElementById("root");
if (!root) {
  throw new Error("Root element not found");
}

createRoot(root).render(
  <StrictMode>
    <DevelopaaProvider>
      <App />
    </DevelopaaProvider>
  </StrictMode>
);
