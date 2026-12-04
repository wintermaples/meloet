/** The path of a test file from its `import.meta.url`, with "/" on every OS (on Windows "C:/…", not "/C:/…"). */
export function filePath(url: string): string {
  return decodeURIComponent(new URL(url).pathname).replace(/^\/([A-Za-z]:\/)/, "$1");
}
