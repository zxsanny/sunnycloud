/// <reference types="svelte" />
/// <reference types="vite/client" />

declare const __APP_VERSION__: string;
/** Whether this build has the vault page (WEB_VAULT_PAGE=1). */
declare const __VAULT_PAGE__: boolean;

/** The page of the /vault route, chosen at build time by WEB_VAULT_PAGE (vite.config.ts, E-26/c18). */
declare module '$vault-page' {
  const page: import('svelte').Component;
  export default page;
}
