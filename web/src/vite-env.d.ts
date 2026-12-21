/// <reference types="vite/client" />

interface ImportMetaEnv {
  /** API 根地址；留空 = 同源 */
  readonly VITE_API_BASE?: string
}

interface ImportMeta {
  readonly env: ImportMetaEnv
}
