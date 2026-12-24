// What the app answers to `debug-state` (`debug_state` in app/src/app.rs), so
// that a misspelled name in a scenario is an error and not just `undefined`.

/** x, y, width, height in the window. */
type Rect = [number, number, number, number];

interface List {
    texts: string[];
    rows: Rect[];
    selected: number;
}

interface Settings {
    title: string;
    active: boolean;
    page: string;
    /** By title; the value of those that have one. */
    rows: Record<string, unknown>;
}

export interface State {
    visible: boolean;
    focused: boolean;
    hovered: boolean;
    size: [number, number];
    offset: [number, number];
    pinned: boolean;
    tab: string;
    active: number;
    levels: (List & {more: number; owner: number | null})[];
    menu: boolean;
    menuItems: {action: string; rect: Rect; sensitive: boolean}[];
    editor: {
        name: string;
        visible: boolean;
        fields: Record<string, {text: string; rect: Rect; focus: boolean}>;
        save: Rect;
        browse: Rect | null;
        valid: boolean;
    } | null;
    tabs: Rect;
    drag: boolean;
    drop: {list: number | string; line?: number; into?: number} | null;
    clipboard: List;
    snippets: List;
    query: string;
    searchShown: boolean;
    message: string | null;
    tabTips: string[];
    scrollbar: string;
    dark: boolean;
    settings: Settings | null;
    palette: (List & {visible: boolean; category: number; tabs: Rect[]; close: Rect}) | null;
    focus: string;
}
