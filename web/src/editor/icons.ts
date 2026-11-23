// Toolbar icons verbatim from design/build/sheets_a.py (icons.test.ts), kept out of the entry chunk.
export const TOOL_ICONS = {
  heading: {
    d: "M3 3.5 L3 12.5 M9 3.5 L9 12.5 M3 8 L9 8 M11.5 8.5 L13 7.5 L13 12.5",
    filled: false,
  },
  bold: {
    d: "M4.5 3 L8.8 3 A2.5 2.5 0 0 1 8.8 8 L4.5 8 Z M4.5 8 L9.6 8 A2.5 2.5 0 0 1 9.6 13 L4.5 13 Z",
    filled: false,
  },
  italic: { d: "M7 3 L12 3 M4 13 L9 13 M9.5 3 L6.5 13", filled: false },
  code: { d: "M5.5 4.5 L2 8 L5.5 11.5 M10.5 4.5 L14 8 L10.5 11.5", filled: false },
  list: {
    d: "M6 4 L13.5 4 M6 8 L13.5 8 M6 12 L13.5 12 M2.5 4 L3 4 M2.5 8 L3 8 M2.5 12 L3 12",
    filled: false,
  },
  task: {
    d: "M2.5 3 L6.5 3 L6.5 7 L2.5 7 Z M3.5 5 L4.3 5.8 L5.7 4.2 M9 5 L13.5 5 M2.5 9.5 L6.5 9.5 L6.5 13.5 L2.5 13.5 Z M9 11.5 L13.5 11.5",
    filled: false,
  },
  image: {
    d: "M2.5 3.5 L13.5 3.5 L13.5 12.5 L2.5 12.5 Z M2.5 10.5 L6 7.5 L9 10 L11 8.5 L13.5 10.5 M10.3 6 L10.31 6",
    filled: false,
  },
} as const;

export type ToolIcon = keyof typeof TOOL_ICONS;
