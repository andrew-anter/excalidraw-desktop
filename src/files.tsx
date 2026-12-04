// Drawings live as .excalidraw files in a folder chosen in the Settings tab
// (default ~/Documents/Excalidraw, served by shell/src/files.rs). The open drawing
// saves itself 1 s after the last edit; the Files tab lists, opens, creates,
// renames and deletes them.
import { useRef, useState, useSyncExternalStore } from "react";
import {
  CaptureUpdateAction,
  DefaultSidebar,
  Sidebar,
  hashElementsVersion,
  loadFromBlob,
  serializeAsJSON,
} from "@excalidraw/excalidraw";
import type { ExcalidrawElement } from "@excalidraw/excalidraw/element/types";
import type { ExcalidrawImperativeAPI } from "@excalidraw/excalidraw/types";
import "./files.css";

type Entry = { name: string; mtime: number };

const EXT = ".excalidraw";
const SAVE_DELAY_MS = 1000;

let api: ExcalidrawImperativeAPI | undefined;
let state = { entries: [] as Entry[], current: "", folder: "" };
let savedKey = "";
let timer = 0;
let queue = Promise.resolve();
const listeners = new Set<() => void>();

const set = (next: Partial<typeof state>) => {
  state = { ...state, ...next };
  listeners.forEach((l) => l());
};
const title = (name: string) => name.slice(0, -EXT.length);
// Bodies are strings only: WebKitGTK 2.54 crashes reading a Blob body in a custom-scheme handler.
async function call(name: string, method = "GET", body?: string) {
  const res = await fetch(`files/${encodeURIComponent(name)}`, { cache: "no-store", method, body });
  if (!res.ok) throw new Error(res.statusText);
  return res;
}

// Run file operations one at a time; a failure shows a toast and keeps the queue going.
function enqueue(what: string, op: () => Promise<void>) {
  queue = queue.then(op).catch((e) =>
    api!.setToast({ message: `${what} failed: ${e?.message ?? e}`, closable: true, duration: Infinity }),
  );
  return queue;
}

const sceneKey = () =>
  `${hashElementsVersion(api!.getSceneElementsIncludingDeleted())}:${api!.getAppState().viewBackgroundColor}`;
const dirty = () => sceneKey() !== savedKey;

async function refresh() {
  const lines = (await (await call("")).text()).split("\n").filter(Boolean);
  const entries = lines.map((l) => {
    const tab = l.indexOf("\t");
    return { mtime: Number(l.slice(0, tab)), name: l.slice(tab + 1) };
  });
  set({ entries: entries.sort((a, b) => b.mtime - a.mtime) });
}

async function writeCurrent() {
  if (!state.current || !dirty()) return;
  const key = sceneKey();
  const elements = api!.getSceneElementsIncludingDeleted();
  const body = serializeAsJSON(elements, api!.getAppState(), api!.getFiles(), "local");
  await call(state.current, "PUT", body);
  savedKey = key;
  const rest = state.entries.filter((e) => e.name !== state.current);
  set({ entries: [{ name: state.current, mtime: Date.now() }, ...rest] });
}

function show(elements: readonly ExcalidrawElement[], name: string) {
  api!.updateScene({
    elements,
    appState: { name: title(name), selectedElementIds: {} },
    captureUpdate: CaptureUpdateAction.NEVER,
  });
  api!.history.clear();
  savedKey = sceneKey();
  set({ current: name });
}

async function load(name: string) {
  const blob = await (await call(name)).blob();
  // Merging with the live app state keeps pen mode, theme, tool and zoom.
  const data = await loadFromBlob(blob, api!.getAppState(), null);
  api!.addFiles(Object.values(data.files));
  api!.updateScene({
    appState: {
      viewBackgroundColor: data.appState.viewBackgroundColor,
      gridSize: data.appState.gridSize,
      gridStep: data.appState.gridStep,
      gridModeEnabled: data.appState.gridModeEnabled,
    },
    captureUpdate: CaptureUpdateAction.NEVER,
  });
  show(data.elements, name);
  if (data.elements.length) api!.scrollToContent(undefined, { fitToContent: true });
}

function blank() {
  const stamp = new Date().toLocaleString("sv-SE").slice(0, 16).replace(":", ".");
  let name = `Drawing ${stamp}${EXT}`;
  for (let i = 2; state.entries.some((e) => e.name === name); i++) name = `Drawing ${stamp} ${i}${EXT}`;
  show([], name);
}

// Saves before switching away; refuses to switch if that save failed.
async function leave() {
  clearTimeout(timer);
  await writeCurrent();
}

export function init(excalidrawAPI: ExcalidrawImperativeAPI) {
  const first = !api;
  api = excalidrawAPI;
  if (!first) return;
  window.flushSave = async () => {
    clearTimeout(timer);
    await enqueue("Saving", writeCurrent);
    if (dirty()) throw new Error("unsaved changes");
  };
  enqueue("Loading drawings", openFolder);
}

async function openFolder() {
  set({ folder: await (await fetch("settings/folder", { cache: "no-store" })).text() });
  await refresh();
  if (state.entries.length) await load(state.entries[0].name);
  else blank();
}

// The current drawing is saved to the old folder first, then the newest drawing in the new one opens.
const changeFolder = () =>
  enqueue("Changing folder", async () => {
    await leave();
    const res = await fetch("settings/folder", { method: "POST" });
    if (!res.ok) throw new Error(res.statusText);
    if ((await res.text()) !== state.folder) await openFolder();
  });

export function onChange() {
  if (!api || !state.current || !dirty()) return;
  clearTimeout(timer);
  timer = window.setTimeout(() => enqueue("Saving", writeCurrent), SAVE_DELAY_MS);
}

const open = (name: string) =>
  enqueue("Opening", async () => {
    await leave();
    await load(name);
  });

const create = () =>
  enqueue("New drawing", async () => {
    await leave();
    blank();
  });

// Native prompt()/confirm() dialogs are GTK widgets the pen bridge can't reach
// (shell/src/pen.rs swallows stylus input), so renaming and deleting happen in the row.
/** Returns why the name can't be used, or "" once the rename is queued. */
function rename(from: string, input: string) {
  const to = input.trim().replace(/[/\\\n\0]/g, "-").replace(/^\.+/, "") + EXT;
  if (to === EXT) return "Type a name.";
  if (to === from) return "";
  if (to === state.current || state.entries.some((e) => e.name === to)) return `"${title(to)}" already exists.`;
  enqueue("Renaming", async () => {
    if (from === state.current) await leave();
    if (state.entries.some((e) => e.name === from)) {
      await call(to, "PUT", await (await call(from)).text());
      await call(from, "DELETE");
    }
    if (from === state.current) {
      set({ current: to });
      api!.updateScene({ appState: { name: title(to) }, captureUpdate: CaptureUpdateAction.NEVER });
    }
    await refresh();
  });
  return "";
}

function remove(name: string) {
  enqueue("Deleting", async () => {
    if (name === state.current) clearTimeout(timer);
    if (state.entries.some((e) => e.name === name)) await call(name, "DELETE");
    await refresh();
    if (name !== state.current) return;
    if (state.entries.length) await load(state.entries[0].name);
    else blank();
  });
}

const folderIcon = (
  <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.75" strokeLinejoin="round">
    <path d="M3 6.5A1.5 1.5 0 0 1 4.5 5h4.6l2 2.2h8.4A1.5 1.5 0 0 1 21 8.7v9.8a1.5 1.5 0 0 1-1.5 1.5h-15A1.5 1.5 0 0 1 3 18.5z" />
  </svg>
);

const pencilIcon = (
  <svg viewBox="0 0 24 24" width="20" height="20" fill="none" stroke="currentColor" strokeWidth="1.75" strokeLinejoin="round">
    <path d="M4 20h4L19 9l-4-4L4 16zM13.5 6.5l4 4" />
  </svg>
);

const trashIcon = (
  <svg viewBox="0 0 24 24" width="20" height="20" fill="none" stroke="currentColor" strokeWidth="1.75" strokeLinecap="round" strokeLinejoin="round">
    <path d="M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13M10 11v6M14 11v6" />
  </svg>
);

const gearIcon = (
  <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.75" strokeLinecap="round">
    <circle cx="12" cy="12" r="3" />
    <path d="M12 2v3M12 19v3M2 12h3M19 12h3M4.9 4.9l2.1 2.1M17 17l2.1 2.1M4.9 19.1 7 17M17 7l2.1-2.1" />
  </svg>
);

/** Replaces the "Library" button; the library stays one tab away in the sidebar. */
export const FilesTrigger = () => (
  <DefaultSidebar.Trigger tab="files" icon={folderIcon} title="Files">
    Files
  </DefaultSidebar.Trigger>
);

type RowEdit = { name: string; mode: "rename" | "delete"; error?: string };

export function FilesSidebar() {
  const { entries, current, folder } = useSyncExternalStore(
    (l) => (listeners.add(l), () => listeners.delete(l)),
    () => state,
  );
  const [edit, setEdit] = useState<RowEdit | null>(null);
  const input = useRef<HTMLInputElement>(null);
  const submitRename = (from: string) => {
    const error = rename(from, input.current!.value);
    setEdit(error ? { name: from, mode: "rename", error } : null);
  };
  // A new drawing shows up before its first save creates the file.
  const rows = !current || entries.some((e) => e.name === current) ? entries : [{ name: current, mtime: 0 }, ...entries];
  return (
    <DefaultSidebar>
      <DefaultSidebar.TabTriggers>
        <Sidebar.TabTrigger tab="files" title="Files">
          {folderIcon}
        </Sidebar.TabTrigger>
        <Sidebar.TabTrigger tab="settings" title="Settings">
          {gearIcon}
        </Sidebar.TabTrigger>
      </DefaultSidebar.TabTriggers>
      <Sidebar.Tab tab="files" className="files-tab">
        <button className="files-new" onClick={create}>
          + New drawing
        </button>
        <ul className="files-list">
          {rows.map((e) => (
            <li key={e.name} className={e.name === current ? "current" : undefined}>
              {edit?.name !== e.name ? (
                <>
                  <button className="files-open" onClick={() => e.name !== current && open(e.name)}>
                    <span className="files-name">{title(e.name)}</span>
                    <span className="files-time">
                      {e.mtime ? new Date(e.mtime).toLocaleString(undefined, { dateStyle: "medium", timeStyle: "short" }) : "not saved yet"}
                    </span>
                  </button>
                  <button className="files-action" title="Rename" onClick={() => setEdit({ name: e.name, mode: "rename" })}>
                    {pencilIcon}
                  </button>
                  <button className="files-action" title="Delete" onClick={() => setEdit({ name: e.name, mode: "delete" })}>
                    {trashIcon}
                  </button>
                </>
              ) : edit.mode === "delete" ? (
                <div className="files-edit">
                  <span>Delete "{title(e.name)}"? This can't be undone.</span>
                  <div className="files-buttons">
                    <button className="files-danger" onClick={() => (setEdit(null), remove(e.name))}>
                      Delete
                    </button>
                    <button onClick={() => setEdit(null)}>Cancel</button>
                  </div>
                </div>
              ) : (
                <div className="files-edit">
                  <input
                    ref={input}
                    autoFocus
                    defaultValue={title(e.name)}
                    onKeyDown={(k) => {
                      if (k.key === "Enter") submitRename(e.name);
                      if (k.key === "Escape") setEdit(null);
                    }}
                  />
                  {edit.error && <span className="files-error">{edit.error}</span>}
                  <div className="files-buttons">
                    <button className="files-primary" onClick={() => submitRename(e.name)}>
                      Rename
                    </button>
                    <button onClick={() => setEdit(null)}>Cancel</button>
                  </div>
                </div>
              )}
            </li>
          ))}
        </ul>
      </Sidebar.Tab>
      <Sidebar.Tab tab="settings" className="files-tab">
        <h3 className="files-heading">Save drawings to</h3>
        <code className="files-folder">{folder}</code>
        <button className="files-new" onClick={changeFolder}>
          Change folder…
        </button>
        <p className="files-note">
          Drawings save automatically one second after each change, and when the window closes.
        </p>
      </Sidebar.Tab>
    </DefaultSidebar>
  );
}

declare global {
  interface Window {
    /** Called by the shell before the window closes (shell/src/main.rs). */
    flushSave?: () => Promise<void>;
  }
}
