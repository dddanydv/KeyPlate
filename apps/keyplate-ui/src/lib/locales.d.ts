declare module "virtual:keyplate-locales" {
  export interface LocaleMeta {
    code: string;
    name: string;
    native_name: string;
  }

  export type LocaleNode = string | { [key: string]: LocaleNode };

  export interface LocaleBundle {
    _meta: LocaleMeta;
    [key: string]: LocaleNode | LocaleMeta;
  }

  export const LOCALES: Record<string, LocaleBundle>;
}