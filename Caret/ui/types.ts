export type Theme = "dark" | "light" | "system";
export const encodings = ["UTF-8", "UTF-8 BOM", "UTF-16 LE", "UTF-16 BE", "ANSI"] as const;
export type Encoding = typeof encodings[number];
export const endings = ["CRLF", "LF", "CR"] as const;
export type Ending = typeof endings[number];

export interface DocumentInfo {
  FileName: string;
  FilePath: string | null;
  EncodingName: Encoding;
  LineEnding: Ending;
  FileSize: number;
}

export interface TabState extends DocumentInfo {
  Content?: string;
  IsModified: boolean;
  Language: string;
  AutoDetectLanguage: boolean;
  FontSize: number;
  CaretOffset: number;
  ScrollOffsetX: number;
  ScrollOffsetY: number;
}

export interface Session {
  Tabs: TabState[];
  ActiveTabIndex: number;
  Theme: Theme;
  WordWrap: boolean;
  ShowWhiteSpace: boolean;
  ShowEndOfLine: boolean;
  ShowLineNumbers: boolean;
  ShowIndentGuide: boolean;
  ShowMinimap: boolean;
  ShowSidebar: boolean;
  AlwaysOnTop: boolean;
  Recent: string[];
}

export interface Startup {
  version: string;
  session: Session;
  warnings: string[];
}

export const fileName = (path: string) => path.split(/[\\/]/).pop() || path;
export const fileSize = (size: number) => size < 1024 ? size + " B"
  : size < 1048576 ? (size / 1024).toFixed(1) + " KB" : (size / 1048576).toFixed(1) + " MB";
