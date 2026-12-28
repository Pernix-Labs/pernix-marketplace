export const ICONS = {
  board: { d: "M2.5 3 L6 3 L6 13 L2.5 13 Z M10 3 L13.5 3 L13.5 9.5 L10 9.5 Z", filled: false },
  inbox: {
    d: "M2.5 9 L5.5 9 L6.5 11 L9.5 11 L10.5 9 L13.5 9 M2.5 9 L4 3.5 L12 3.5 L13.5 9 L13.5 13 L2.5 13 Z",
    filled: false,
  },
  folder: { d: "M2.5 4 L6.5 4 L8 5.5 L13.5 5.5 L13.5 12.5 L2.5 12.5 Z", filled: false },
  pulse: { d: "M1.5 8 L4.5 8 L6.5 3.5 L9.5 12.5 L11.5 8 L14.5 8", filled: false },
  sliders: {
    d: "M2.5 4 L13.5 4 M2.5 8 L13.5 8 M2.5 12 L13.5 12 M5 2.5 L5 5.5 M10.5 6.5 L10.5 9.5 M7 10.5 L7 13.5",
    filled: false,
  },
  plus: { d: "M8 3 L8 13 M3 8 L13 8", filled: false },
  "chevron-left": { d: "M10 4 L6 8 L10 12", filled: false },
  more: {
    d:
      "M2.5 8 A1.25 1.25 0 1 1 5 8 A1.25 1.25 0 1 1 2.5 8 Z M6.75 8 A1.25 1.25 0 1 1 9.25 8 A1.25 1.25 0 1 1 6.75 8 Z " +
      "M11 8 A1.25 1.25 0 1 1 13.5 8 A1.25 1.25 0 1 1 11 8 Z",
    filled: true,
  },
  close: { d: "M4.5 4.5 L11.5 11.5 M11.5 4.5 L4.5 11.5", filled: false },
  alert: { d: "M8 2.5 L14 13 L2 13 Z M8 6.5 L8 9.3 M8 11.3 L8 11.4", filled: false },
  info: { d: "M14 8 A6 6 0 1 1 2 8 A6 6 0 1 1 14 8 Z M8 7.5 L8 11 M8 5.2 L8 5.3", filled: false },
  link: {
    d: "M6.5 9.5 L9.5 6.5 M7.2 4.3 L8.6 2.9 A2.6 2.6 0 0 1 13.1 7.4 L11.7 8.8 M8.8 11.7 L7.4 13.1 A2.6 2.6 0 0 1 2.9 8.6 L4.3 7.2",
    filled: false,
  },
  copy: { d: "M5.5 5.5 L13 5.5 L13 13 L5.5 13 Z M3 10.5 L3 3 L10.5 3", filled: false },
  check: { d: "M3.5 8.5 L6.5 11.5 L12.5 4.5", filled: false },
  "chevron-down": { d: "M4 6 L8 10 L12 6", filled: false },
  "chevron-right": { d: "M6 4 L10 8 L6 12", filled: false },
  search: {
    d: "M11.5 7 A4.5 4.5 0 1 1 2.5 7 A4.5 4.5 0 1 1 11.5 7 Z M10.3 10.3 L13.5 13.5",
    filled: false,
  },
  filter: { d: "M2.5 4 L13.5 4 M4.5 8 L11.5 8 M6.5 12 L9.5 12", filled: false },
  lock: {
    d: "M4 7.5 L12 7.5 L12 13.5 L4 13.5 Z M5.5 7.5 L5.5 5.5 A2.5 2.5 0 0 1 10.5 5.5 L10.5 7.5",
    filled: false,
  },
  seal: {
    d: "M8 1.8 L13 4 L13 8 C13 11 10.8 13.2 8 14.2 C5.2 13.2 3 11 3 8 L3 4 Z M5.8 8 L7.4 9.6 L10.4 6.4",
    filled: false,
  },
  history: {
    d: "M2.5 8 A5.5 5.5 0 1 0 4.1 4.1 M2.5 2.5 L2.5 5 L5 5 M8 5 L8 8 L10 9.5",
    filled: false,
  },
  "arrow-right": { d: "M3 8 L13 8 M9 4 L13 8 L9 12", filled: false },
  "arrow-down": { d: "M8 3 L8 13 M4 9 L8 13 L12 9", filled: false },
  "arrow-up": { d: "M8 13 L8 3 M4 7 L8 3 L12 7", filled: false },
  thread: { d: "M2.5 3.5 L13.5 3.5 L13.5 10.5 L7 10.5 L4 13 L4 10.5 L2.5 10.5 Z", filled: false },
  edit: { d: "M10.5 2.5 L13.5 5.5 L6 13 L3 13 L3 10 Z M9 4 L12 7", filled: false },
  trash: {
    d: "M3 4.5 L13 4.5 M6.5 4.5 L6.5 2.5 L9.5 2.5 L9.5 4.5 M4.5 4.5 L5 13.5 L11 13.5 L11.5 4.5",
    filled: false,
  },
  send: { d: "M14 2 L7 9 M14 2 L9.5 14 L7 9 L2 6.5 Z", filled: false },
  pause: { d: "M5.5 3.5 L5.5 12.5 M10.5 3.5 L10.5 12.5", filled: false },
  play: { d: "M5 3.5 L12 8 L5 12.5 Z", filled: false },
} as const;

export type IconName = keyof typeof ICONS;
