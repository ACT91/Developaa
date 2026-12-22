import Editor from "@monaco-editor/react";
import { useEffect, useState } from "react";

import "../lib/monaco";
import { monacoLanguage } from "../lib/source";

function currentTheme(): "vs" | "vs-dark" {
  return document.documentElement.dataset.scheme === "dark" ? "vs-dark" : "vs";
}

export function MonacoSource({
  path,
  content,
}: {
  path: string;
  content: string;
}) {
  const [theme, setTheme] = useState<"vs" | "vs-dark">(currentTheme);

  useEffect(() => {
    const observer = new MutationObserver(() => setTheme(currentTheme()));
    observer.observe(document.documentElement, {
      attributes: true,
      attributeFilter: ["data-scheme"],
    });
    return () => observer.disconnect();
  }, []);

  return (
    <Editor
      height="100%"
      path={path}
      language={monacoLanguage(path)}
      value={content}
      theme={theme}
      loading={null}
      options={{
        readOnly: true,
        domReadOnly: true,
        automaticLayout: true,
        contextmenu: false,
        folding: false,
        glyphMargin: false,
        lineDecorationsWidth: 8,
        lineNumbersMinChars: 3,
        minimap: { enabled: false },
        overviewRulerLanes: 0,
        renderLineHighlight: "none",
        scrollBeyondLastLine: false,
        smoothScrolling: true,
        wordWrap: "off",
        fontSize: 12,
        fontFamily: '"JetBrains Mono", "Cascadia Code", Consolas, monospace',
      }}
    />
  );
}
