// Read-only mirror of the Rust authority. Preferences are never grants.
// Fail closed on unreadable, malformed, replaced or linked directories.
import { constants } from "node:fs";
import { lstat, open, realpath } from "node:fs/promises";
import { isAbsolute, join, parse, resolve } from "node:path";
import { homedir } from "node:os";

const LIMIT = 512 * 1024;
type Grant = { path: string; identity: string | null; tag: string };
const validPath = (p: unknown): p is string => typeof p === "string" && isAbsolute(p)
  && resolve(p) === p && parse(p).root !== p && Buffer.byteLength(p) <= 4096 && !/\p{Cc}/u.test(p);
const validPaths = (a: unknown): a is string[] => Array.isArray(a) && a.length <= 64
  && a.every(validPath) && new Set(a).size === a.length;
function records(doc: unknown): Grant[] {
  if (process.platform !== "linux" && validPaths(doc)) return doc.map(path => ({ path, identity: null, tag: "legacy" }));
  if (!doc || typeof doc !== "object" || process.platform !== "linux") return [];
  const { version, grants, previous } = doc as { version: number; grants: Grant[]; previous: string[] | null };
  if (version !== 1 || Object.keys(doc).some(k => !["version", "grants", "previous"].includes(k)) ||
      !(previous == null || validPaths(previous)) || !Array.isArray(grants) || grants.length > 64 ||
      !grants.every(g => g && Object.keys(g).every(k => ["path", "identity", "tag"].includes(k)) &&
        (typeof g.tag === "string" && /^[a-f0-9]{64}$/.test(g.tag) &&
          typeof g.identity === "string" && /^\d+:\d+$/.test(g.identity))) ||
      !validPaths(grants.map(g => g.path))) return [];
  return grants;
}

async function current({ path, identity }: Grant) {
  try {
    if (await realpath(path) !== path) return false;
    const meta = await lstat(path, { bigint: true });
    return meta.isDirectory() && (identity === null || identity === String(meta.dev) + ":" + String(meta.ino));
  } catch { return false; }
}

export async function getTrustedDirs(): Promise<string[]> {
  const dir = join(homedir(), ".skillhub");
  try {
    const owner = process.getuid?.();
    const parent = await lstat(dir);
    if (!parent.isDirectory() || (owner != null && (parent.uid !== owner || (parent.mode & 0o022)))) return [];
    if (process.platform === "linux" && await realpath(dir) !== dir) return [];
    const file = await open(join(dir, process.platform === "linux" ? "agentbase-directories.json" : "trusted-dirs.json"), constants.O_RDONLY | constants.O_NOFOLLOW | constants.O_NONBLOCK);
    try {
      const stat = await file.stat();
      if (!stat.isFile() || stat.nlink !== 1 || stat.size > LIMIT ||
          (owner != null && (stat.uid !== owner || (stat.mode & 0o7133) || !(stat.mode & 0o200)))) return [];
      const buffer = Buffer.alloc(stat.size + 1);
      const { bytesRead } = await file.read(buffer, 0, buffer.length, 0);
      if (bytesRead !== stat.size) return [];
      const data = new TextDecoder("utf-8", { fatal: true }).decode(buffer.subarray(0, bytesRead));
      const grants = records(JSON.parse(data));
      const available = await Promise.all(grants.map(current));
      return grants.filter((_, i) => available[i]).map(g => g.path);
    } finally {
      await file.close();
    }
  } catch { return []; }
}
