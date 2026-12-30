import { constants, type Stats } from "node:fs";
import { mkdir, lstat, open } from "node:fs/promises";
import { join } from "node:path";
import { homedir } from "node:os";
import { randomBytes, timingSafeEqual } from "node:crypto";

const tokenPattern = /^[a-f0-9]{64}$/;
const freshToken = () => randomBytes(32).toString("hex");
const invalid = () => new Error("Check ownership, permissions and format of the local credential.");

function checkOwner(info: Stats, mask: number) {
  if (process.getuid && (info.uid !== process.getuid() || (info.mode & mask) !== 0)) throw invalid();
}

async function ownerToken(home: string) {
  const dir = join(home, ".skillhub");
  const path = join(dir, "token");
  await mkdir(dir, { recursive: true, mode: 0o700 });
  const parent = await lstat(dir);
  if (!parent.isDirectory()) throw invalid();
  checkOwner(parent, 0o022);

  // Only create a missing file. Never replace an unreadable, shared or
  // malformed credential, including a symlink into another user's data.
  const create = await open(path, "wx", 0o600).catch((e: NodeJS.ErrnoException) => {
    if (e.code !== "EEXIST") throw invalid();
    return null;
  });
  if (create) {
    try {
      const value = freshToken();
      await create.writeFile(value, "utf8");
      return value;
    } finally {
      await create.close();
    }
  }
  const file = await open(path, constants.O_RDONLY | constants.O_NOFOLLOW | constants.O_NONBLOCK)
    .catch(() => { throw invalid(); });
  try {
    const info = await file.stat();
    if (!info.isFile() || info.nlink !== 1 || info.size < 64 || info.size > 66) throw invalid();
    checkOwner(info, 0o077);
    const bytes = Buffer.alloc(67);
    const { bytesRead } = await file.read(bytes, 0, bytes.length, 0);
    const value = bytes.toString("utf8", 0, bytesRead).replace(/\r?\n$/, "");
    if (bytesRead !== info.size || !tokenPattern.test(value)) throw invalid();
    return value;
  } finally {
    await file.close();
  }
}

export async function localCredentials(home = homedir()) {
  const owner = Buffer.from(await ownerToken(home));
  const browser = freshToken();
  const temporary = Buffer.from(browser);
  return {
    browser,
    accepts(value: unknown) {
      if (typeof value !== "string" || !tokenPattern.test(value)) return false;
      const bytes = Buffer.from(value);
      return timingSafeEqual(temporary, bytes) || timingSafeEqual(owner, bytes);
    },
  };
}
