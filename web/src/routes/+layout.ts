/** Pages are built as static shells, since only the KMS server runs in production. */
export const prerender = true;

/** The data exists only once the KMS server is running, so the browser loads it. */
export const ssr = false;
