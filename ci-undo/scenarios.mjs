const page = (name) => new URL(`./pages/${name}.html`, import.meta.url).href;
const wait = (ms, capture) => ({ type: "wait", ms, label: capture ?? "rest", ...(capture ? { capture } : {}) });
const press = (label, key, window) => ({ type: "rpc", method: "input", params: { ...(window ? { window } : {}), actions: [{ type: "key", key }] }, label });
const open = (name, saveAs, window) => ({ type: "rpc", method: "new_tab", params: { url: page(name), ...(window ? { window } : {}) }, saveAs, label: `open-${name}` });
const move = (tab, before) => ({ type: "rpc", method: "apply", params: { ops: [{ op: "tab.move", tabs: [tab], before }] }, label: "move-to-top" });
const seed = { sidebarOpen: true, settings: { tabLayout: "sidebar", addressBar: "toolbar", undoReopensClosedTab: true, warnBeforeClosingWindow: false, warnBeforeClosingTabGroup: false, warnBeforeClosingLastTab: false }, env: {} };
const scenario = (name, description, actions, keyframes) => ({ [name]: { name, description, route: "ardia://newtab", fps: 60, window: "main", seed, actions, keyframes } });
export const extra = {
  ...scenario("undo-after-reopened-tab", "Move the third tab to the top, close it, reopen it with Ctrl+Shift+T, then press Ctrl+Z: the move is undone", [
    open("trip-plan", "trip"), wait(700), open("recipe", "recipe"), wait(700), open("team-notes", "notes"), wait(2500, "start"),
    move("$notes.tab", "$trip.tab"), wait(1800, "moved"),
    press("close-tab", "ctrl-w"), wait(1800, "closed"),
    press("reopen-tab", "ctrl-shift-t"), wait(2200, "reopened"),
    press("undo", "ctrl-z"), wait(2500, "undone"),
  ], [{ label: "moved", atSec: 5 }, { label: "undone", atSec: 13 }]),
  ...scenario("undo-after-reopened-window", "In a second window, move the third tab to the top, close the window, press Ctrl+Z to bring it back, then Ctrl+Z again: the move is undone", [
    { type: "rpc", method: "windows.create", params: { url: page("trip-plan") }, saveAs: "other", label: "open-window" }, wait(2500),
    { type: "rpc", method: "windows", params: {}, saveAs: "listed", label: "list-windows" },
    open("recipe", "recipe", "$other.id"), wait(700), open("team-notes", "notes", "$other.id"), wait(2500, "start"),
    move("$notes.tab", "$recipe.tab"), wait(1800, "moved"),
    press("close-window", "ctrl-shift-w", "$other.id"), wait(2200, "closed"),
    press("undo-close", "ctrl-z"), wait(3000, "window-back"),
    press("undo-move", "ctrl-z"), wait(2500, "undone"),
  ], [{ label: "moved", atSec: 8 }, { label: "undone", atSec: 18 }]),
};
