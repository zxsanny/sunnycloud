/// <reference types="svelte" />
/// <reference types="vite/client" />

declare const __APP_VERSION__: string;

/** The page of the /vault route, chosen at build time by SUNNYCLOUD_WEB_VAULT (vite.config.ts, E-26/c18). */
declare module '$vault-page' {
  const page: import('svelte').Component;
  export default page;
}
