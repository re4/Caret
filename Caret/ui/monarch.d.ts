// Monaco ships the grammar objects as JavaScript and types only their public API.
declare module "monaco-editor/languages/definitions/*" {
  import type { languages } from "monaco-editor";
  export const language: languages.IMonarchLanguage;
  export const conf: languages.LanguageConfiguration;
}
