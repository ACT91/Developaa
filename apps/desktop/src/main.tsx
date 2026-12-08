import { StrictMode } from "react";
import { createRoot } from "react-dom/client";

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
