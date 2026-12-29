import { constants } from "node:fs";
import { lstat, open, realpath } from "node:fs/promises";
import { basename, dirname, join, resolve } from "node:path";

function refused(): never { throw new Error("Path outside allowed roots"); }

// The generic document editors must never bypass a reviewed settings edit,
// open the token or read raw recovery copies through an alias.
function checkName(path: string) {
  const name = resolve(path).replaceAll("\\", "/").toLowerCase();
  if (/(^|\/)\.(skillhub|agentbase)(\/|$)/.test(name) ||
      /\/(\.claude\/settings(\.local)?\.json|\.codex\/config\.toml)$/.test(name)) {
    refused();
  }
}

async function documentFile(path: string, write: boolean) {
  checkName(path);
  const parent = await realpath(dirname(path));
  const canonical = join(parent, basename(path));
  checkName(canonical);
  const metadata = await lstat(canonical).catch((err: NodeJS.ErrnoException) => {
    if (err.code !== "ENOENT" || !write) throw err;
    return null;
  });
  if (metadata && (!metadata.isFile() || metadata.nlink !== 1)) refused();
  const flags = write ? constants.O_WRONLY : constants.O_RDONLY;
  const handle = await open(canonical, flags | constants.O_NOFOLLOW | constants.O_NONBLOCK |
    (metadata ? 0 : constants.O_CREAT | constants.O_EXCL), 0o600);
  try {
    const live = await handle.stat();
    if (!live.isFile() || live.nlink !== 1 || (metadata &&
      (metadata.dev !== live.dev || metadata.ino !== live.ino))) refused();
    if (process.platform === "linux") checkName(await realpath("/proc/self/fd/" + handle.fd));
    return handle;
  } catch (error) {
    await handle.close();
    throw error;
  }
}

export async function readDocument(path: string) {
  const handle = await documentFile(path, false);
  try { return await handle.readFile("utf8"); } finally { await handle.close(); }
}

export async function writeDocument(path: string, body: string) {
  const handle = await documentFile(path, true);
  try {
    await handle.truncate();
    await handle.writeFile(body, "utf8");
  } finally { await handle.close(); }
}
