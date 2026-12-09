import { useState } from "react";
import { Panel } from "../components/Panel";
import { useDevelopaa } from "../state/DevelopaaProvider";
import type { DatabaseResultSnapshot } from "../lib/types";

const field = "w-full rounded border border-line bg-raised px-2.5 py-2 font-mono text-[11px] text-foreground outline-none focus:border-primary";

export function DatabaseView() {
  const { api } = useDevelopaa();
  const [url, setUrl] = useState("");
  const [query, setQuery] = useState("SELECT table_schema, table_name FROM information_schema.tables WHERE table_schema NOT IN ('pg_catalog', 'information_schema') ORDER BY table_schema, table_name;");
  const [result, setResult] = useState<DatabaseResultSnapshot | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const run = async (statement?: string) => {
    if (!api || !url.trim()) { setError("Enter a PostgreSQL connection URL."); return; }
    setBusy(true); setError(null);
    try { setResult(await api.inspectPostgres(url.trim(), statement)); }
    catch (caught) { setError(caught instanceof Error ? caught.message : String(caught)); }
    finally { setBusy(false); }
  };
  return <div className="page mx-auto flex w-full max-w-[1600px] flex-col gap-3 px-[18px] pt-[14px] pb-[22px]">
    <Panel title="PostgreSQL connection" meta="Credentials stay in memory for this session">
      <div className="flex gap-2 p-3"><input type="password" autoComplete="off" aria-label="PostgreSQL connection URL" className={field} value={url} onChange={(event) => setUrl(event.target.value)} placeholder="postgresql://user:password@localhost:5432/database" /><button className="shrink-0 rounded bg-primary px-3 text-[11px] text-primary-foreground disabled:opacity-50" disabled={busy || !api?.live} onClick={() => void run()}>{busy ? "Connecting…" : "Inspect schema"}</button></div>
    </Panel>
    <Panel title="Read only SQL" meta="SELECT · WITH · EXPLAIN · 15 second timeout" flush>
      <textarea className={`${field} min-h-32 rounded-none border-0`} spellCheck={false} value={query} onChange={(event) => setQuery(event.target.value)} />
      <div className="flex justify-end border-t border-line p-2"><button className="rounded bg-primary px-3 py-1.5 text-[11px] text-primary-foreground disabled:opacity-50" disabled={busy || !api?.live} onClick={() => void run(query)}>{busy ? "Running…" : "Run query"}</button></div>
    </Panel>
    {error ? <p role="alert" className="rounded border border-destructive/30 bg-destructive/5 p-3 text-[11px] text-destructive">{error}</p> : null}
    <Panel title="Query results" meta={result ? `${result.rows.length} rows · ${result.durationMs} ms` : "No results"} flush>
      {result ? <div className="max-h-[55vh] overflow-auto"><table className="w-full border-collapse text-left text-[10px]"><thead className="sticky top-0 bg-raised"><tr>{result.columns.map((column, index) => <th key={`${column}-${index}`} className="border-b border-line px-2.5 py-2 font-semibold">{column}</th>)}</tr></thead><tbody>{result.rows.map((row, rowIndex) => <tr key={rowIndex} className="border-b border-line/70">{row.map((cell, index) => <td key={index} className="max-w-72 truncate px-2.5 py-1.5 font-mono" title={cell}>{cell}</td>)}</tr>)}</tbody></table></div> : <p className="p-4 text-[11px] text-muted-foreground">Connect to a PostgreSQL database to inspect tables and run read only queries.</p>}
    </Panel>
  </div>;
}
