import { useState } from "react";
import { Panel } from "../components/Panel";
import { useDevelopaa } from "../state/DevelopaaProvider";
import type { HttpResponseSnapshot } from "../lib/types";

const field = "min-w-0 rounded border border-line bg-raised px-2.5 py-2 text-[11px] text-foreground outline-none focus:border-primary";

export function ApiView() {
  const { api } = useDevelopaa();
  const [method, setMethod] = useState("GET");
  const [url, setUrl] = useState("http://localhost:3000/");
  const [headersText, setHeadersText] = useState("");
  const [body, setBody] = useState("");
  const [response, setResponse] = useState<HttpResponseSnapshot | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  const send = async () => {
    if (!api) return;
    setBusy(true); setError(null);
    try {
      const headers = headersText.split("\n").filter((line) => line.trim()).map((line) => {
        const index = line.indexOf(":");
        if (index < 1) throw new Error("Headers must use Name: value format.");
        return [line.slice(0, index).trim(), line.slice(index + 1).trim()] as [string, string];
      });
      setResponse(await api.sendHttpRequest({ method, url, headers, body: body || undefined }));
    } catch (caught) { setError(caught instanceof Error ? caught.message : String(caught)); }
    finally { setBusy(false); }
  };

  return <div className="page mx-auto flex w-full max-w-[1400px] flex-col gap-3 px-[18px] pt-[14px] pb-[22px]">
    <Panel title="Request" meta="HTTP / HTTPS">
      <div className="grid grid-cols-[110px_minmax(0,1fr)_90px] gap-2 p-3">
        <select className={field} value={method} onChange={(event) => setMethod(event.target.value)}>{["GET", "POST", "PUT", "PATCH", "DELETE", "HEAD"].map((item) => <option key={item}>{item}</option>)}</select>
        <input aria-label="Request URL" className={field} value={url} onChange={(event) => setUrl(event.target.value)} placeholder="https://api.example.com" />
        <button className="rounded bg-primary px-3 text-[11px] font-medium text-primary-foreground disabled:opacity-50" onClick={() => void send()} disabled={busy || !api?.live}>{busy ? "Sending…" : "Send"}</button>
      </div>
      <div className="grid gap-3 px-3 pb-3 md:grid-cols-2">
        <label className="grid gap-1 text-[10px] text-muted-foreground">Headers <span>One per line: Authorization: Bearer …</span><textarea className={`${field} min-h-24 font-mono`} value={headersText} onChange={(event) => setHeadersText(event.target.value)} placeholder="Accept: application/json" /></label>
        <label className="grid gap-1 text-[10px] text-muted-foreground">Request body<textarea className={`${field} min-h-24 font-mono`} value={body} onChange={(event) => setBody(event.target.value)} placeholder="JSON or plain text" /></label>
      </div>
    </Panel>
    {error ? <div role="alert" className="rounded border border-destructive/30 bg-destructive/5 p-3 text-[11px] text-destructive">{error}</div> : null}
    {response ? <Panel title="Response" meta={`${response.status} ${response.statusText} · ${response.durationMs} ms`} flush>
      <details className="border-b border-line px-3 py-2 text-[10px]"><summary className="cursor-pointer text-muted-foreground">{response.headers.length} response headers</summary><pre className="mt-2 overflow-auto whitespace-pre-wrap font-mono">{response.headers.map(([name, value]) => `${name}: ${value}`).join("\n")}</pre></details>
      <pre className="max-h-[60vh] overflow-auto p-3 font-mono text-[11px] leading-relaxed">{formatBody(response.body)}</pre>
    </Panel> : <Panel title="Response" meta="Ready"><p className="p-4 text-[11px] text-muted-foreground">Send a request to inspect its status, headers, response body, and elapsed time.</p></Panel>}
  </div>;
}

function formatBody(body: string): string {
  try { return JSON.stringify(JSON.parse(body), null, 2); } catch { return body; }
}
